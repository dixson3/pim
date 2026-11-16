//! PIM EDN syntax layer (contracts.md C1.1–C1.5, C1.8b, C1.10, C2): an own,
//! iterative lexer plus a lossless concrete syntax tree.
//!
//! * The reader never recurses over input depth. It keeps an explicit frame
//!   stack, and nodes live in a compact flat arena allocated in pre-order, so
//!   every subtree is the contiguous id range `id..node.subtree_end`. Walkers in
//!   this crate iterate that range instead of recursing.
//! * Every node has a [`Span`] (byte range plus 1-based line and column,
//!   columns in Unicode scalar values). Positions are stored inline in the
//!   arena; [`Cst::node`] returns a cheap [`CstNode`] view.
//! * Whitespace, commas, comments and `#_` discards are [`Trivia`], attached
//!   to the following node or to the closing delimiter. [`Cst::print`] walks
//!   the tree and reproduces the input byte for byte.
//! * Sets, characters, tags and `N`/`M` numbers are read into the tree so the
//!   profile layer can refuse them precisely (C2.4).
//! * Numbers are read with `str::parse` straight from the token text (C1.8b);
//!   nothing is ever re-parsed through `serde_json` text.
//! * Duplicate map keys / set elements are detected with structural hashes
//!   computed while parsing, only for map keys, set elements and their
//!   contents; no per-node key is stored.
//! * [`scan`] runs the same reader without building a tree. The document
//!   pipeline uses it first, so input whose top level is not a single
//!   `(pim ...)` form is refused without materializing a tree.
//!
//! The syntax layer stops at its first error (§D).

use std::collections::HashSet;

use sha2::{Digest, Sha256};

use crate::diag::{Code, Diagnostic, Pos, Span};

/// Maximum input size in bytes (16 MiB, C1.10).
pub const MAX_SIZE: usize = 16 * 1024 * 1024;
/// Maximum collection nesting depth (C1.10). Only open collections count.
pub const MAX_DEPTH: usize = 128;
/// Maximum number of simultaneously pending `#_` discard / tag prefixes
/// (a separate bound, so prefix chains cannot grow without limit).
pub const MAX_PREFIXES: usize = 128;

/// Index of a node in the arena.
pub type CstId = usize;

/// What a CST node is.
#[derive(Clone, Debug, PartialEq)]
pub enum NodeKind {
    /// `( ... )`
    List,
    /// `[ ... ]`
    Vector,
    /// `{ ... }`
    Map,
    /// `#{ ... }` (refused by the profile).
    Set,
    /// `#tag value` (refused by the profile). The single child is the value.
    Tagged,
    /// `nil`
    Nil,
    /// `true` / `false`
    Bool(bool),
    /// An integer that fits i64.
    Integer(i64),
    /// A finite float, correctly rounded.
    Float(f64),
    /// A string, escapes decoded.
    String(String),
    /// A symbol (full text, including any `ns/`).
    Symbol(String),
    /// A keyword, without the leading `:`.
    Keyword(String),
    /// An `N`-suffixed integer (refused by the profile).
    BigInt,
    /// An `M`-suffixed decimal (refused by the profile).
    BigDec,
    /// A character literal (refused by the profile).
    Char(char),
}

impl PartialEq<NodeKind> for &NodeKind {
    fn eq(&self, other: &NodeKind) -> bool {
        **self == *other
    }
}

impl NodeKind {
    /// True for lists, vectors, maps and sets.
    pub fn is_collection(&self) -> bool {
        matches!(
            self,
            NodeKind::List | NodeKind::Vector | NodeKind::Map | NodeKind::Set
        )
    }

    /// Short English name, used in messages.
    pub fn describe(&self) -> &'static str {
        match self {
            NodeKind::List => "list",
            NodeKind::Vector => "vector",
            NodeKind::Map => "map",
            NodeKind::Set => "set",
            NodeKind::Tagged => "tagged literal",
            NodeKind::Nil => "nil",
            NodeKind::Bool(_) => "boolean",
            NodeKind::Integer(_) => "integer",
            NodeKind::Float(_) => "float",
            NodeKind::String(_) => "string",
            NodeKind::Symbol(_) => "symbol",
            NodeKind::Keyword(_) => "keyword",
            NodeKind::BigInt => "bigint",
            NodeKind::BigDec => "bigdec",
            NodeKind::Char(_) => "character",
        }
    }
}

/// Non-semantic source text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trivia {
    /// A run of spaces, tabs, `\n` and `\r`.
    Whitespace(Span),
    /// A run of commas.
    Comma(Span),
    /// A `;` comment up to (not including) the line break.
    Comment(Span),
    /// `#_` plus the discarded form (`node` is flagged
    /// [`CstNode::discarded`]; its own leading trivia holds the text between
    /// the marker and the form).
    Discard {
        /// The `#_` marker.
        marker: Span,
        /// The discarded node.
        node: CstId,
    },
}

/// A view of one CST node (cheap to build; borrowed from the [`Cst`]).
#[derive(Clone, Copy, Debug)]
pub struct CstNode<'a> {
    /// What it is.
    pub kind: &'a NodeKind,
    /// Full extent, from the first byte of the opener (or token) to the end
    /// of the closer. Leading trivia is not included.
    pub span: Span,
    /// The opening token: the delimiter of a collection, the `#tag` token of a
    /// tagged literal, or the whole token of an atom.
    pub open: Span,
    /// The closing delimiter of a collection.
    pub close: Option<Span>,
    /// Children: collection elements in order, or the value of a tag.
    pub children: &'a [CstId],
    /// Parent node, if this node is a child of a collection or tag.
    pub parent: Option<CstId>,
    /// Position in the parent's `children`.
    pub index: usize,
    /// True if this node is (inside) a `#_` discard.
    pub discarded: bool,
    /// One past the last node id of this subtree.
    pub subtree_end: CstId,
}

/// Compact position (16 MiB input limit, so u32 suffices).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct P {
    byte: u32,
    line: u32,
    col: u32,
}

impl From<Pos> for P {
    fn from(p: Pos) -> P {
        P {
            byte: p.byte as u32,
            line: p.line as u32,
            col: p.column as u32,
        }
    }
}

impl P {
    fn pos(self) -> Pos {
        Pos {
            byte: self.byte as usize,
            line: self.line as usize,
            column: self.col as usize,
        }
    }
}

fn sp(a: P, b: P) -> Span {
    Span::new(a.pos(), b.pos())
}

const NONE: u32 = u32::MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TriviaKind {
    Ws,
    Comma,
    Comment,
    Discard,
}

#[derive(Clone, Copy, Debug)]
struct TriviaRec {
    kind: TriviaKind,
    start: P,
    end: P,
    node: u32,
}

#[derive(Clone, Copy, Debug, Default)]
struct Range32 {
    start: u32,
    len: u32,
}

impl Range32 {
    fn get<T>(self, v: &[T]) -> &[T] {
        &v[self.start as usize..(self.start + self.len) as usize]
    }
}

#[derive(Clone, Debug)]
struct NodeRec {
    kind: NodeKind,
    start: P,
    end: P,
    /// Byte length of the opening token (`(`, `#{`, `#tag`; whole atom).
    open_len: u32,
    has_close: bool,
    discarded: bool,
    lead: Range32,
    inner: Range32,
    kids: Range32,
    parent: u32,
    index: u32,
    subtree_end: u32,
}

/// A lossless concrete syntax tree of one input.
#[derive(Clone, Debug)]
pub struct Cst {
    text: String,
    nodes: Vec<NodeRec>,
    kids: Vec<CstId>,
    trivia: Vec<TriviaRec>,
    roots: Vec<CstId>,
    trailing: Range32,
}

/// Generic EDN value of a CST subtree (discards removed). Used by tests and
/// the differential oracle; the profile mapping to JSON lives in
/// [`crate::profile`].
#[derive(Clone, Debug, PartialEq)]
pub enum EdnValue {
    /// `nil`
    Nil,
    /// boolean
    Bool(bool),
    /// i64 integer
    Integer(i64),
    /// f64 float
    Float(f64),
    /// string
    String(String),
    /// character
    Char(char),
    /// symbol (full text)
    Symbol(String),
    /// keyword (without `:`)
    Keyword(String),
    /// `N` integer (token text)
    BigInt(String),
    /// `M` decimal (token text)
    BigDec(String),
    /// list
    List(Vec<EdnValue>),
    /// vector
    Vector(Vec<EdnValue>),
    /// map, in source order
    Map(Vec<(EdnValue, EdnValue)>),
    /// set, in source order
    Set(Vec<EdnValue>),
    /// tagged literal (tag without `#`)
    Tagged(String, Box<EdnValue>),
}

/// Result of [`scan`]: top-level shape of a syntactically valid input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scan {
    /// Number of top-level forms (discards excluded).
    pub roots: usize,
    /// Span of the first top-level form.
    pub first: Option<Span>,
    /// Span of the second top-level form.
    pub second: Option<Span>,
    /// True if the first form is a list whose first element is the symbol
    /// `pim`.
    pub first_is_pim: bool,
}

fn prelude(bytes: &[u8]) -> Result<&str, Diagnostic> {
    if bytes.len() > MAX_SIZE {
        return Err(Diagnostic::error(
            Code::SizeLimitExceeded,
            None,
            format!(
                "input is {} bytes; the limit is {MAX_SIZE} bytes (16 MiB)",
                bytes.len()
            ),
        ));
    }
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        let end = Pos {
            byte: 3,
            line: 1,
            column: 2,
        };
        return Err(Diagnostic::at(
            Code::InvalidEncoding,
            Span::new(Pos::START, end),
            "byte-order mark is not allowed",
        ));
    }
    match std::str::from_utf8(bytes) {
        Ok(t) => Ok(t),
        Err(e) => {
            let off = e.valid_up_to();
            // The prefix is valid UTF-8 by construction.
            let prefix = std::str::from_utf8(&bytes[..off]).unwrap_or("");
            let start = Pos::of(prefix, off);
            let len = e.error_len().unwrap_or(bytes.len() - off).max(1);
            let end = Pos {
                byte: off + len,
                line: start.line,
                column: start.column + 1,
            };
            Err(Diagnostic::at(
                Code::InvalidEncoding,
                Span::new(start, end),
                format!("invalid UTF-8 at byte {off}"),
            ))
        }
    }
}

/// Parse bytes into a CST. Checks size, encoding (UTF-8, no BOM), then lexes
/// and builds the tree. Stops at the first error. Lossless for every input it
/// accepts, whatever its top-level shape.
pub fn parse(bytes: &[u8]) -> Result<Cst, Diagnostic> {
    let text = prelude(bytes)?;
    let mut p = Parser::new(text, true);
    p.run()?;
    Ok(p.into_cst())
}

/// Parse a string (no encoding check needed beyond size and BOM).
pub fn parse_str(text: &str) -> Result<Cst, Diagnostic> {
    parse(text.as_bytes())
}

/// Run every syntax check of [`parse`] (same first error) without building a
/// tree, and report the top-level shape.
pub fn scan(bytes: &[u8]) -> Result<Scan, Diagnostic> {
    let text = prelude(bytes)?;
    let mut p = Parser::new(text, false);
    p.run()?;
    Ok(p.scan)
}

// ---------------------------------------------------------------------------
// Lexer

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Coll {
    List,
    Vector,
    Map,
    Set,
}

impl Coll {
    fn closer(self) -> char {
        match self {
            Coll::List => ')',
            Coll::Vector => ']',
            Coll::Map | Coll::Set => '}',
        }
    }

    fn opener(self) -> &'static str {
        match self {
            Coll::List => "(",
            Coll::Vector => "[",
            Coll::Map => "{",
            Coll::Set => "#{",
        }
    }

    fn kind(self) -> NodeKind {
        match self {
            Coll::List => NodeKind::List,
            Coll::Vector => NodeKind::Vector,
            Coll::Map => NodeKind::Map,
            Coll::Set => NodeKind::Set,
        }
    }
}

#[derive(Debug)]
enum Tok {
    Ws,
    Comma,
    Comment,
    Open(Coll),
    Close(char),
    Discard,
    Tag,
    Atom(NodeKind),
}

#[derive(Clone)]
struct Lexer<'a> {
    text: &'a str,
    pos: Pos,
}

fn is_ws(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r')
}

/// Characters that end a symbol, keyword or number token. `\` starts a
/// character literal and therefore also ends the previous token (`.\a` is
/// the symbol `.` followed by the character `\a`), as in EDN readers.
fn is_terminator(c: char) -> bool {
    is_ws(c)
        || matches!(
            c,
            ',' | '(' | ')' | '[' | ']' | '{' | '}' | '"' | ';' | '\\'
        )
}

fn invalid_token(span: Span, msg: impl Into<String>) -> Diagnostic {
    Diagnostic::at(Code::InvalidToken, span, msg)
}

impl<'a> Lexer<'a> {
    fn peek(&self) -> Option<char> {
        self.text[self.pos.byte..].chars().next()
    }

    fn peek2(&self) -> Option<char> {
        let mut it = self.text[self.pos.byte..].chars();
        it.next();
        it.next()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos.byte += c.len_utf8();
        if c == '\n' {
            self.pos.line += 1;
            self.pos.column = 1;
        } else {
            self.pos.column += 1;
        }
        Some(c)
    }

    /// Span of the next `n` chars from the current position (no consume).
    fn span_ahead(&self, n: usize) -> Span {
        let mut l = self.clone();
        for _ in 0..n {
            l.bump();
        }
        Span::new(self.pos, l.pos)
    }

    fn take_run(&mut self) -> (&'a str, Span) {
        let start = self.pos;
        while let Some(c) = self.peek() {
            if is_terminator(c) {
                break;
            }
            self.bump();
        }
        (
            &self.text[start.byte..self.pos.byte],
            Span::new(start, self.pos),
        )
    }

    fn next_token(&mut self) -> Result<Option<(Tok, Span)>, Diagnostic> {
        let start = self.pos;
        let Some(c) = self.peek() else {
            return Ok(None);
        };
        let tok = match c {
            ' ' | '\t' | '\n' | '\r' => {
                while self.peek().is_some_and(is_ws) {
                    self.bump();
                }
                Tok::Ws
            }
            ',' => {
                while self.peek() == Some(',') {
                    self.bump();
                }
                Tok::Comma
            }
            ';' => {
                while let Some(c) = self.peek() {
                    if c == '\n' {
                        break;
                    }
                    self.bump();
                }
                Tok::Comment
            }
            '(' | '[' | '{' => {
                self.bump();
                Tok::Open(match c {
                    '(' => Coll::List,
                    '[' => Coll::Vector,
                    _ => Coll::Map,
                })
            }
            ')' | ']' | '}' => {
                self.bump();
                Tok::Close(c)
            }
            '"' => return self.string(start).map(Some),
            '#' => return self.dispatch(start).map(Some),
            '\\' => return self.character(start).map(Some),
            '\'' | '@' | '`' | '^' | '~' => {
                return Err(invalid_token(
                    self.span_ahead(1),
                    format!("invalid token `{c}`: Clojure reader macros are not EDN"),
                ));
            }
            _ => {
                let number = c.is_ascii_digit()
                    || (matches!(c, '+' | '-') && self.peek2().is_some_and(|d| d.is_ascii_digit()));
                let (run, span) = self.take_run();
                let kind = if number {
                    classify_number(run, span)?
                } else {
                    classify_symbol(run).map_err(|detail| {
                        invalid_token(span, format!("invalid token `{run}`: {detail}"))
                    })?
                };
                return Ok(Some((Tok::Atom(kind), span)));
            }
        };
        Ok(Some((tok, Span::new(start, self.pos))))
    }

    fn dispatch(&mut self, start: Pos) -> Result<(Tok, Span), Diagnostic> {
        match self.peek2() {
            Some('{') => {
                self.bump();
                self.bump();
                Ok((Tok::Open(Coll::Set), Span::new(start, self.pos)))
            }
            Some('_') => {
                self.bump();
                self.bump();
                Ok((Tok::Discard, Span::new(start, self.pos)))
            }
            Some(c) if c.is_alphabetic() => {
                let (run, span) = self.take_run();
                match classify_symbol(&run[1..]) {
                    Ok(NodeKind::Symbol(_)) => Ok((Tok::Tag, span)),
                    _ => Err(invalid_token(span, format!("invalid tag `{run}`"))),
                }
            }
            next => {
                let detail = match next {
                    Some(':') => "`#:` namespaced maps are not PIM EDN",
                    Some('"') => "`#\"` regular expressions are not EDN",
                    Some('(') => "`#(` anonymous functions are not EDN",
                    Some('#') => "`##` symbolic values are not PIM EDN",
                    _ => "`#` must be followed by `{`, `_` or a tag symbol",
                };
                let n = if next.is_some() { 2 } else { 1 };
                let span = self.span_ahead(n);
                let text = &self.text[span.byte_start..span.byte_end];
                Err(invalid_token(
                    span,
                    format!("invalid token `{text}`: {detail}"),
                ))
            }
        }
    }

    fn hex4(&mut self, esc_start: Pos) -> Result<u32, Diagnostic> {
        let mut v = 0u32;
        for _ in 0..4 {
            match self.peek().and_then(|c| c.to_digit(16)) {
                Some(d) => {
                    self.bump();
                    v = v * 16 + d;
                }
                None => {
                    return Err(Diagnostic::at(
                        Code::InvalidEscape,
                        Span::new(esc_start, self.pos),
                        "`\\u` must be followed by four hex digits",
                    ));
                }
            }
        }
        Ok(v)
    }

    fn string(&mut self, start: Pos) -> Result<(Tok, Span), Diagnostic> {
        self.bump(); // opening quote
        let quote = Span::new(start, self.pos);
        let unterminated =
            || Diagnostic::at(Code::UnbalancedDelimiter, quote, "unterminated string");
        let mut out = String::new();
        loop {
            let here = self.pos;
            match self.bump() {
                None => return Err(unterminated()),
                Some('"') => break,
                Some('\\') => match self.bump() {
                    None => return Err(unterminated()),
                    Some('t') => out.push('\t'),
                    Some('r') => out.push('\r'),
                    Some('n') => out.push('\n'),
                    Some('\\') => out.push('\\'),
                    Some('"') => out.push('"'),
                    Some('u') => {
                        let cu = self.hex4(here)?;
                        let lone = |p: Pos| {
                            Diagnostic::at(
                                Code::InvalidEscape,
                                Span::new(here, p),
                                "lone surrogate in `\\u` escape",
                            )
                        };
                        if (0xD800..0xDC00).contains(&cu) {
                            if self.peek() == Some('\\') && self.peek2() == Some('u') {
                                self.bump();
                                self.bump();
                                let lo = self.hex4(here)?;
                                if !(0xDC00..0xE000).contains(&lo) {
                                    return Err(lone(self.pos));
                                }
                                let c = 0x10000 + ((cu - 0xD800) << 10) + (lo - 0xDC00);
                                // Valid by construction (U+10000..=U+10FFFF).
                                out.push(char::from_u32(c).ok_or_else(|| lone(self.pos))?);
                            } else {
                                return Err(lone(self.pos));
                            }
                        } else if (0xDC00..0xE000).contains(&cu) {
                            return Err(lone(self.pos));
                        } else {
                            out.push(char::from_u32(cu).ok_or_else(|| lone(self.pos))?);
                        }
                    }
                    Some(c) => {
                        return Err(Diagnostic::at(
                            Code::InvalidEscape,
                            Span::new(here, self.pos),
                            format!("invalid escape `\\{c}`"),
                        ));
                    }
                },
                Some(c) => out.push(c),
            }
        }
        Ok((Tok::Atom(NodeKind::String(out)), Span::new(start, self.pos)))
    }

    fn character(&mut self, start: Pos) -> Result<(Tok, Span), Diagnostic> {
        self.bump(); // backslash
        let c1 = match self.peek() {
            Some(c) if !is_ws(c) && c != ',' => c,
            _ => {
                return Err(invalid_token(
                    Span::new(start, self.pos),
                    "invalid token `\\`: a character literal needs a character",
                ));
            }
        };
        self.bump();
        let mut name = String::from(c1);
        if c1.is_alphanumeric() {
            while let Some(c) = self.peek() {
                if !c.is_alphanumeric() {
                    break;
                }
                self.bump();
                name.push(c);
            }
        }
        let span = Span::new(start, self.pos);
        let bad = || invalid_token(span, format!("invalid character literal `\\{name}`"));
        let ch = if name.chars().count() == 1 {
            c1
        } else {
            match name.as_str() {
                "newline" => '\n',
                "space" => ' ',
                "tab" => '\t',
                "return" => '\r',
                "formfeed" => '\u{0C}',
                "backspace" => '\u{08}',
                n if n.len() == 5 && n.starts_with('u') => u32::from_str_radix(&n[1..], 16)
                    .ok()
                    .and_then(char::from_u32)
                    .ok_or_else(bad)?,
                _ => return Err(bad()),
            }
        };
        if self.peek().is_some_and(|c| !is_terminator(c)) {
            return Err(bad());
        }
        Ok((Tok::Atom(NodeKind::Char(ch)), span))
    }
}

/// Classify a symbol-like token (`nil`, `true`, `false`, keyword, symbol).
/// The error is the detail of an `invalid_token` message.
pub(crate) fn classify_symbol(run: &str) -> Result<NodeKind, String> {
    match run {
        "nil" => return Ok(NodeKind::Nil),
        "true" => return Ok(NodeKind::Bool(true)),
        "false" => return Ok(NodeKind::Bool(false)),
        _ => {}
    }
    if let Some(rest) = run.strip_prefix(':') {
        if rest.is_empty() {
            return Err("empty keyword".into());
        }
        if rest.starts_with(':') {
            return Err("`::` auto-resolved keywords are not EDN".into());
        }
        validate_ident(rest, "keyword")?;
        return Ok(NodeKind::Keyword(rest.to_string()));
    }
    validate_ident(run, "symbol")?;
    Ok(NodeKind::Symbol(run.to_string()))
}

fn validate_ident(s: &str, what: &str) -> Result<(), String> {
    for c in s.chars() {
        if c == ':' {
            return Err(format!("{what} contains `:`"));
        }
        if c == '#' {
            return Err(format!("{what} contains `#`"));
        }
        if !(c.is_alphanumeric() || ".*+!-_?$%&=<>/".contains(c)) {
            return Err(format!("invalid character {c:?} in {what}"));
        }
    }
    if s == "/" {
        return if what == "symbol" {
            Ok(())
        } else {
            Err("invalid keyword `:/`".into())
        };
    }
    let parts: Vec<&str> = s.split('/').collect();
    if parts.len() > 2 {
        return Err(format!("{what} has more than one `/`"));
    }
    for p in parts {
        let mut it = p.chars();
        let Some(first) = it.next() else {
            return Err(format!("{what} has an empty namespace or name"));
        };
        if first.is_ascii_digit() {
            return Err(format!("{what} cannot start with a digit"));
        }
        if matches!(first, '+' | '-' | '.') && it.next().is_some_and(|c| c.is_ascii_digit()) {
            return Err(format!("{what} cannot start like a number"));
        }
    }
    Ok(())
}

fn classify_number(run: &str, span: Span) -> Result<NodeKind, Diagnostic> {
    let b = run.as_bytes();
    let n = b.len();
    let mut i = usize::from(matches!(b[0], b'+' | b'-'));
    let ds = i;
    while i < n && b[i].is_ascii_digit() {
        i += 1;
    }
    let int_part = &run[ds..i];
    let tok = |detail: &str| invalid_token(span, format!("invalid token `{run}`: {detail}"));
    let bad = || Diagnostic::at(Code::InvalidNumber, span, format!("invalid number `{run}`"));
    if int_part == "0" && i < n && matches!(b[i], b'x' | b'X') {
        return Err(tok("hexadecimal integers are not EDN"));
    }
    if run.contains('/') {
        return Err(tok("ratios are not PIM EDN"));
    }
    let mut float = false;
    if i < n && b[i] == b'.' {
        i += 1;
        let s = i;
        while i < n && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == s {
            return Err(bad());
        }
        float = true;
    }
    if i < n && matches!(b[i], b'e' | b'E') {
        i += 1;
        if i < n && matches!(b[i], b'+' | b'-') {
            i += 1;
        }
        let s = i;
        while i < n && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == s {
            return Err(bad());
        }
        float = true;
    }
    if int_part.len() > 1 && int_part.starts_with('0') {
        return Err(tok("leading zeros are not allowed"));
    }
    match &run[i..] {
        "" if float => {
            let f: f64 = run.parse().map_err(|_| bad())?;
            if !f.is_finite() {
                return Err(Diagnostic::at(
                    Code::FloatOutOfRange,
                    span,
                    format!("float `{run}` is out of range for f64"),
                ));
            }
            Ok(NodeKind::Float(f))
        }
        "" => run.parse::<i64>().map(NodeKind::Integer).map_err(|_| {
            Diagnostic::at(
                Code::IntegerOutOfRange,
                span,
                format!("integer `{run}` does not fit in i64"),
            )
        }),
        "N" if !float => Ok(NodeKind::BigInt),
        "M" => Ok(NodeKind::BigDec),
        _ => Err(bad()),
    }
}

// ---------------------------------------------------------------------------
// Tree builder

#[derive(Clone, Copy, PartialEq, Eq)]
enum FrameKind {
    Coll(Coll),
    Discard,
    Tag,
}

struct Frame {
    kind: FrameKind,
    /// Arena id (build mode only).
    node: CstId,
    /// Opener, `#_` marker or `#tag` token.
    open: Span,
    /// Children (build mode, collections only).
    children: Vec<CstId>,
    count: usize,
    /// This node's own structural key is needed (it is, or is inside, a map
    /// key or set element).
    need_key: bool,
    hasher: Option<Sha256>,
    keys: Vec<[u8; 32]>,
    seen: HashSet<[u8; 32]>,
    pending_key: [u8; 32],
    first_dup: Option<Span>,
    /// Discard: trivia pending before the marker.
    saved: Vec<TriviaRec>,
    /// This is the first top-level form and a list: track its head.
    root_head: bool,
}

impl Frame {
    fn new(kind: FrameKind, node: CstId, open: Span, need_key: bool) -> Frame {
        let hashing = need_key
            && matches!(
                kind,
                FrameKind::Coll(Coll::List) | FrameKind::Coll(Coll::Vector)
            );
        Frame {
            kind,
            node,
            open,
            children: Vec::new(),
            count: 0,
            need_key,
            hasher: hashing.then(Sha256::new),
            keys: Vec::new(),
            seen: HashSet::new(),
            pending_key: [0; 32],
            first_dup: None,
            saved: Vec::new(),
            root_head: false,
        }
    }

    /// Does the next child need a structural key?
    fn child_needs_key(&self) -> bool {
        match self.kind {
            FrameKind::Coll(Coll::Set) => true,
            FrameKind::Coll(Coll::Map) => self.need_key || self.count.is_multiple_of(2),
            FrameKind::Coll(_) | FrameKind::Tag => self.need_key,
            FrameKind::Discard => false,
        }
    }
}

/// A node that just completed.
struct Done {
    id: CstId,
    start: P,
    end: P,
    key: Option<[u8; 32]>,
    is_pim: bool,
}

struct Parser<'a> {
    lexer: Lexer<'a>,
    build: bool,
    nodes: Vec<NodeRec>,
    kids: Vec<CstId>,
    trivia: Vec<TriviaRec>,
    roots: Vec<CstId>,
    stack: Vec<Frame>,
    pending: Vec<TriviaRec>,
    discards: usize,
    colls: usize,
    prefixes: usize,
    scan: Scan,
}

fn atom_key(kind: &NodeKind, src: &str) -> [u8; 32] {
    let mut h = Sha256::new();
    match kind {
        NodeKind::Nil => h.update(b"n"),
        NodeKind::Bool(b) => h.update(if *b { b"b1" } else { b"b0" }),
        NodeKind::Integer(i) => {
            h.update(b"i");
            h.update(i.to_le_bytes());
        }
        NodeKind::Float(f) => {
            h.update(b"f");
            let f = if *f == 0.0 { 0.0f64 } else { *f };
            h.update(f.to_bits().to_le_bytes());
        }
        NodeKind::String(s) => {
            h.update(b"s");
            h.update(s.as_bytes());
        }
        NodeKind::Symbol(s) => {
            h.update(b"y");
            h.update(s.as_bytes());
        }
        NodeKind::Keyword(s) => {
            h.update(b"k");
            h.update(s.as_bytes());
        }
        NodeKind::BigInt => {
            h.update(b"N");
            h.update(src.as_bytes());
        }
        NodeKind::BigDec => {
            h.update(b"D");
            h.update(src.as_bytes());
        }
        NodeKind::Char(c) => {
            h.update(b"c");
            h.update((*c as u32).to_le_bytes());
        }
        // Collections and tags are keyed by their frames.
        _ => {}
    }
    h.finalize().into()
}

impl<'a> Parser<'a> {
    fn new(text: &'a str, build: bool) -> Self {
        Parser {
            lexer: Lexer {
                text,
                pos: Pos::START,
            },
            build,
            nodes: Vec::new(),
            kids: Vec::new(),
            trivia: Vec::new(),
            roots: Vec::new(),
            stack: Vec::new(),
            pending: Vec::new(),
            discards: 0,
            colls: 0,
            prefixes: 0,
            scan: Scan {
                roots: 0,
                first: None,
                second: None,
                first_is_pim: false,
            },
        }
    }

    fn src(&self, a: P, b: P) -> &'a str {
        &self.lexer.text[a.byte as usize..b.byte as usize]
    }

    fn flush_pending(&mut self) -> Range32 {
        let r = Range32 {
            start: self.trivia.len() as u32,
            len: self.pending.len() as u32,
        };
        self.trivia.append(&mut self.pending);
        r
    }

    /// Allocate a node (build mode); returns `usize::MAX` otherwise.
    fn alloc(&mut self, kind: NodeKind, open: Span) -> CstId {
        if !self.build {
            return usize::MAX;
        }
        let id = self.nodes.len();
        let lead = self.flush_pending();
        let start = P::from(open.start());
        let end = P::from(open.end());
        self.nodes.push(NodeRec {
            kind,
            start,
            end,
            open_len: end.byte - start.byte,
            has_close: false,
            discarded: self.discards > 0,
            lead,
            inner: Range32::default(),
            kids: Range32::default(),
            parent: NONE,
            index: 0,
            subtree_end: (id + 1) as u32,
        });
        id
    }

    fn need_key(&self) -> bool {
        self.stack.last().is_some_and(Frame::child_needs_key)
    }

    fn check_prefix(&self, span: Span) -> Result<(), Diagnostic> {
        if self.prefixes >= MAX_PREFIXES {
            return Err(Diagnostic::at(
                Code::DepthLimitExceeded,
                span,
                format!("more than {MAX_PREFIXES} pending `#_` / tag prefixes"),
            ));
        }
        Ok(())
    }

    /// A node is complete: attach it to its context.
    fn done(&mut self, mut d: Done) {
        loop {
            let build = self.build;
            match self.stack.last_mut() {
                None => {
                    let span = sp(d.start, d.end);
                    match self.scan.roots {
                        0 => self.scan.first = Some(span),
                        1 => self.scan.second = Some(span),
                        _ => {}
                    }
                    self.scan.roots += 1;
                    if build {
                        self.roots.push(d.id);
                    }
                    return;
                }
                Some(f) => match f.kind {
                    FrameKind::Coll(coll) => {
                        if f.root_head && f.count == 0 {
                            self.scan.first_is_pim = d.is_pim;
                        }
                        match coll {
                            Coll::Map => {
                                if f.count.is_multiple_of(2) {
                                    let k = d.key.unwrap_or_default();
                                    if !f.seen.insert(k) && f.first_dup.is_none() {
                                        f.first_dup = Some(sp(d.start, d.end));
                                    }
                                    f.pending_key = k;
                                } else if f.need_key {
                                    let mut ph = Sha256::new();
                                    ph.update(f.pending_key);
                                    ph.update(d.key.unwrap_or_default());
                                    f.keys.push(ph.finalize().into());
                                }
                            }
                            Coll::Set => {
                                let k = d.key.unwrap_or_default();
                                if !f.seen.insert(k) && f.first_dup.is_none() {
                                    f.first_dup = Some(sp(d.start, d.end));
                                }
                                if f.need_key {
                                    f.keys.push(k);
                                }
                            }
                            Coll::List | Coll::Vector => {
                                if let (Some(h), Some(k)) = (f.hasher.as_mut(), d.key) {
                                    h.update(k);
                                }
                            }
                        }
                        let index = f.count;
                        f.count += 1;
                        if build {
                            f.children.push(d.id);
                            let p = f.node;
                            let n = &mut self.nodes[d.id];
                            n.parent = p as u32;
                            n.index = index as u32;
                        }
                        return;
                    }
                    FrameKind::Discard => {
                        let Some(f) = self.stack.pop() else {
                            unreachable!("top frame exists")
                        };
                        self.discards -= 1;
                        self.prefixes -= 1;
                        if build {
                            self.pending = f.saved;
                            self.pending.push(TriviaRec {
                                kind: TriviaKind::Discard,
                                start: P::from(f.open.start()),
                                end: P::from(f.open.end()),
                                node: d.id as u32,
                            });
                        }
                        return;
                    }
                    FrameKind::Tag => {
                        let Some(f) = self.stack.pop() else {
                            unreachable!("top frame exists")
                        };
                        self.prefixes -= 1;
                        let start = P::from(f.open.start());
                        let key = f.need_key.then(|| {
                            let tag = &self.lexer.text[f.open.byte_start..f.open.byte_end];
                            let mut h = Sha256::new();
                            h.update(b"T");
                            h.update((tag.len() as u64).to_le_bytes());
                            h.update(tag.as_bytes());
                            h.update(d.key.unwrap_or_default());
                            h.finalize().into()
                        });
                        if build {
                            let t = f.node;
                            let r = Range32 {
                                start: self.kids.len() as u32,
                                len: 1,
                            };
                            self.kids.push(d.id);
                            let c = &mut self.nodes[d.id];
                            c.parent = t as u32;
                            c.index = 0;
                            let len = self.nodes.len() as u32;
                            let n = &mut self.nodes[t];
                            n.kids = r;
                            n.end = d.end;
                            n.subtree_end = len;
                        }
                        d = Done {
                            id: f.node,
                            start,
                            end: d.end,
                            key,
                            is_pim: false,
                        };
                    }
                },
            }
        }
    }

    fn close(&mut self, c: char, span: Span) -> Result<(), Diagnostic> {
        let text = self.lexer.text;
        match self.stack.last() {
            None => Err(Diagnostic::at(
                Code::UnbalancedDelimiter,
                span,
                format!("unexpected `{c}`"),
            )),
            Some(f) => match f.kind {
                FrameKind::Coll(coll) => {
                    if coll.closer() != c {
                        return Err(Diagnostic::at(
                            Code::UnbalancedDelimiter,
                            f.open,
                            format!("`{}` is closed by `{c}`", coll.opener()),
                        ));
                    }
                    let Some(mut f) = self.stack.pop() else {
                        unreachable!("top frame exists")
                    };
                    self.colls -= 1;
                    if coll == Coll::Map && !f.count.is_multiple_of(2) {
                        return Err(Diagnostic::at(
                            Code::OddMapEntries,
                            f.open,
                            "map has an odd number of forms",
                        ));
                    }
                    if let Some(dup) = f.first_dup {
                        let src = &text[dup.byte_start..dup.byte_end];
                        let (code, what) = if coll == Coll::Map {
                            (Code::DuplicateMapKey, "map key")
                        } else {
                            (Code::DuplicateSetElement, "set element")
                        };
                        return Err(Diagnostic::at(
                            code,
                            dup,
                            format!("duplicate {what} `{src}`"),
                        ));
                    }
                    let key = f.need_key.then(|| {
                        let mut h = Sha256::new();
                        match coll {
                            Coll::List | Coll::Vector => {
                                let inner: [u8; 32] = f
                                    .hasher
                                    .take()
                                    .map(|x| x.finalize().into())
                                    .unwrap_or_default();
                                h.update(if coll == Coll::List { b"L" } else { b"V" });
                                h.update(inner);
                            }
                            Coll::Map | Coll::Set => {
                                h.update(if coll == Coll::Map { b"M" } else { b"S" });
                                f.keys.sort_unstable();
                                for k in &f.keys {
                                    h.update(k);
                                }
                            }
                        }
                        h.finalize().into()
                    });
                    let start = P::from(f.open.start());
                    let end = P::from(span.end());
                    if self.build {
                        let inner = self.flush_pending();
                        let kids = Range32 {
                            start: self.kids.len() as u32,
                            len: f.children.len() as u32,
                        };
                        self.kids.append(&mut f.children);
                        let len = self.nodes.len() as u32;
                        let n = &mut self.nodes[f.node];
                        n.inner = inner;
                        n.kids = kids;
                        n.has_close = true;
                        n.end = end;
                        n.subtree_end = len;
                    }
                    self.done(Done {
                        id: f.node,
                        start,
                        end,
                        key,
                        is_pim: false,
                    });
                    Ok(())
                }
                FrameKind::Discard => Err(invalid_token(
                    f.open,
                    format!("invalid token `#_`: no form to discard before `{c}`"),
                )),
                FrameKind::Tag => {
                    let tag = &text[f.open.byte_start..f.open.byte_end];
                    Err(invalid_token(
                        f.open,
                        format!("invalid token `{tag}`: no tagged value before `{c}`"),
                    ))
                }
            },
        }
    }

    fn push_trivia(&mut self, kind: TriviaKind, span: Span) {
        if self.build {
            self.pending.push(TriviaRec {
                kind,
                start: P::from(span.start()),
                end: P::from(span.end()),
                node: NONE,
            });
        }
    }

    fn run(&mut self) -> Result<(), Diagnostic> {
        while let Some((tok, span)) = self.lexer.next_token()? {
            match tok {
                Tok::Ws => self.push_trivia(TriviaKind::Ws, span),
                Tok::Comma => self.push_trivia(TriviaKind::Comma, span),
                Tok::Comment => self.push_trivia(TriviaKind::Comment, span),
                Tok::Open(coll) => {
                    if self.colls >= MAX_DEPTH {
                        return Err(Diagnostic::at(
                            Code::DepthLimitExceeded,
                            span,
                            format!("nesting deeper than {MAX_DEPTH}"),
                        ));
                    }
                    let need = self.need_key();
                    let first_root = self.stack.is_empty() && self.scan.roots == 0;
                    let id = self.alloc(coll.kind(), span);
                    let mut f = Frame::new(FrameKind::Coll(coll), id, span, need);
                    f.root_head = first_root && coll == Coll::List;
                    self.stack.push(f);
                    self.colls += 1;
                }
                Tok::Close(c) => self.close(c, span)?,
                Tok::Discard => {
                    self.check_prefix(span)?;
                    let mut f = Frame::new(FrameKind::Discard, usize::MAX, span, false);
                    f.saved = std::mem::take(&mut self.pending);
                    self.stack.push(f);
                    self.discards += 1;
                    self.prefixes += 1;
                }
                Tok::Tag => {
                    self.check_prefix(span)?;
                    let need = self.need_key();
                    let id = self.alloc(NodeKind::Tagged, span);
                    self.stack.push(Frame::new(FrameKind::Tag, id, span, need));
                    self.prefixes += 1;
                }
                Tok::Atom(kind) => {
                    let need = self.need_key();
                    let start = P::from(span.start());
                    let end = P::from(span.end());
                    let key = need.then(|| atom_key(&kind, self.src(start, end)));
                    let is_pim = matches!(&kind, NodeKind::Symbol(s) if s == "pim");
                    let id = self.alloc(kind, span);
                    self.done(Done {
                        id,
                        start,
                        end,
                        key,
                        is_pim,
                    });
                }
            }
        }
        // End of input.
        for f in self.stack.iter().rev() {
            if let FrameKind::Coll(coll) = f.kind {
                return Err(Diagnostic::at(
                    Code::UnbalancedDelimiter,
                    f.open,
                    format!("unclosed `{}`", coll.opener()),
                ));
            }
        }
        match self.stack.last().map(|f| (f.kind, f.open)) {
            Some((FrameKind::Discard, open)) => Err(invalid_token(
                open,
                "invalid token `#_`: no form to discard before end of input",
            )),
            Some((_, open)) => Err(invalid_token(
                open,
                "invalid token: tag without a value before end of input",
            )),
            None => Ok(()),
        }
    }

    fn into_cst(mut self) -> Cst {
        let trailing = self.flush_pending();
        Cst {
            text: self.lexer.text.to_string(),
            nodes: self.nodes,
            kids: self.kids,
            trivia: self.trivia,
            roots: self.roots,
            trailing,
        }
    }
}

// ---------------------------------------------------------------------------
// CST access, printing and editing

enum Work {
    Text(u32, u32),
    Node(CstId),
}

impl Cst {
    /// The source text.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Number of nodes in the arena.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// True if the input holds no node.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// A view of one node.
    pub fn node(&self, id: CstId) -> CstNode<'_> {
        let n = &self.nodes[id];
        CstNode {
            kind: &n.kind,
            span: sp(n.start, n.end),
            open: sp(n.start, self.open_end(n)),
            close: n.has_close.then(|| sp(Self::close_start(n), n.end)),
            children: n.kids.get(&self.kids),
            parent: (n.parent != NONE).then_some(n.parent as usize),
            index: n.index as usize,
            discarded: n.discarded,
            subtree_end: n.subtree_end as usize,
        }
    }

    /// End of the opening token. Openers and tags never contain a line
    /// break, so the column advances by the token's scalar count.
    fn open_end(&self, n: &NodeRec) -> P {
        if n.open_len == n.end.byte - n.start.byte {
            return n.end;
        }
        let a = n.start.byte as usize;
        let tok = &self.text[a..a + n.open_len as usize];
        P {
            byte: n.start.byte + n.open_len,
            line: n.start.line,
            col: n.start.col + tok.chars().count() as u32,
        }
    }

    /// Start of a collection's closing delimiter (one ASCII byte, on the same
    /// line as the end).
    fn close_start(n: &NodeRec) -> P {
        P {
            byte: n.end.byte - 1,
            line: n.end.line,
            col: n.end.col - 1,
        }
    }

    /// Top-level forms, in order (discards excluded).
    pub fn roots(&self) -> &[CstId] {
        &self.roots
    }

    fn trivia_of(&self, r: Range32) -> Vec<Trivia> {
        r.get(&self.trivia)
            .iter()
            .map(|t| {
                let s = sp(t.start, t.end);
                match t.kind {
                    TriviaKind::Ws => Trivia::Whitespace(s),
                    TriviaKind::Comma => Trivia::Comma(s),
                    TriviaKind::Comment => Trivia::Comment(s),
                    TriviaKind::Discard => Trivia::Discard {
                        marker: s,
                        node: t.node as usize,
                    },
                }
            })
            .collect()
    }

    /// Trivia before a node.
    pub fn leading(&self, id: CstId) -> Vec<Trivia> {
        self.trivia_of(self.nodes[id].lead)
    }

    /// Trivia between a collection's last child and its closing delimiter.
    pub fn inner_trailing(&self, id: CstId) -> Vec<Trivia> {
        self.trivia_of(self.nodes[id].inner)
    }

    /// Trivia after the last top-level form.
    pub fn trailing(&self) -> Vec<Trivia> {
        self.trivia_of(self.trailing)
    }

    /// Source text of a span.
    pub fn slice(&self, span: Span) -> &str {
        &self.text[span.byte_start..span.byte_end]
    }

    /// Source text of a node (without its leading trivia).
    pub fn source(&self, id: CstId) -> &str {
        let n = &self.nodes[id];
        &self.text[n.start.byte as usize..n.end.byte as usize]
    }

    /// Children of a node.
    pub fn children(&self, id: CstId) -> &[CstId] {
        self.nodes[id].kids.get(&self.kids)
    }

    /// The kind of a node.
    pub fn kind(&self, id: CstId) -> &NodeKind {
        &self.nodes[id].kind
    }

    /// The symbol text of a node, if it is a symbol.
    pub fn symbol(&self, id: CstId) -> Option<&str> {
        match &self.nodes[id].kind {
            NodeKind::Symbol(s) => Some(s),
            _ => None,
        }
    }

    /// The keyword name of a node (without `:`), if it is a keyword.
    pub fn keyword(&self, id: CstId) -> Option<&str> {
        match &self.nodes[id].kind {
            NodeKind::Keyword(s) => Some(s),
            _ => None,
        }
    }

    /// The decoded string of a node, if it is a string.
    pub fn string(&self, id: CstId) -> Option<&str> {
        match &self.nodes[id].kind {
            NodeKind::String(s) => Some(s),
            _ => None,
        }
    }

    /// The head symbol of a list, if the list starts with a symbol.
    pub fn head_symbol(&self, id: CstId) -> Option<&str> {
        if self.nodes[id].kind != NodeKind::List {
            return None;
        }
        self.children(id).first().and_then(|c| self.symbol(*c))
    }

    /// `(key, value)` pairs of a map node, in source order.
    pub fn map_entries(&self, id: CstId) -> Vec<(CstId, CstId)> {
        self.children(id)
            .chunks(2)
            .filter(|p| p.len() == 2)
            .map(|p| (p[0], p[1]))
            .collect()
    }

    /// Tag name (without `#`) of a tagged node.
    pub fn tag_name(&self, id: CstId) -> Option<&str> {
        let n = &self.nodes[id];
        (n.kind == NodeKind::Tagged)
            .then(|| &self.text[n.start.byte as usize + 1..(n.start.byte + n.open_len) as usize])
    }

    fn push_trivia(&self, work: &mut Vec<Work>, r: Range32) {
        for t in r.get(&self.trivia).iter().rev() {
            if t.kind == TriviaKind::Discard {
                work.push(Work::Node(t.node as usize));
            }
            work.push(Work::Text(t.start.byte, t.end.byte));
        }
    }

    /// Reproduce the source by walking the tree (C2.2). For every accepted
    /// input, `print(parse(x)) == x`.
    pub fn print(&self) -> String {
        let mut out = String::with_capacity(self.text.len());
        let mut work: Vec<Work> = Vec::new();
        self.push_trivia(&mut work, self.trailing);
        for r in self.roots.iter().rev() {
            work.push(Work::Node(*r));
        }
        while let Some(w) = work.pop() {
            match w {
                Work::Text(a, b) => out.push_str(&self.text[a as usize..b as usize]),
                Work::Node(id) => {
                    let n = &self.nodes[id];
                    if n.has_close {
                        work.push(Work::Text(n.end.byte - 1, n.end.byte));
                    }
                    self.push_trivia(&mut work, n.inner);
                    for c in n.kids.get(&self.kids).iter().rev() {
                        work.push(Work::Node(*c));
                    }
                    work.push(Work::Text(n.start.byte, n.start.byte + n.open_len));
                    self.push_trivia(&mut work, n.lead);
                }
            }
        }
        out
    }

    /// Generic EDN value of a subtree, discards removed. Iterative.
    pub fn to_edn(&self, id: CstId) -> EdnValue {
        let end = self.nodes[id].subtree_end as usize;
        let root_discarded = self.nodes[id].discarded;
        let mut vals: Vec<Option<EdnValue>> = vec![None; end - id];
        for i in (id..end).rev() {
            let n = &self.nodes[i];
            if n.discarded && !root_discarded {
                continue;
            }
            let kids = n.kids.get(&self.kids);
            let mut take = |c: &CstId| vals[c - id].take().unwrap_or(EdnValue::Nil);
            let v = match &n.kind {
                NodeKind::List => EdnValue::List(kids.iter().map(&mut take).collect()),
                NodeKind::Vector => EdnValue::Vector(kids.iter().map(&mut take).collect()),
                NodeKind::Set => EdnValue::Set(kids.iter().map(&mut take).collect()),
                NodeKind::Map => {
                    let items: Vec<EdnValue> = kids.iter().map(&mut take).collect();
                    let mut pairs = Vec::new();
                    let mut it = items.into_iter();
                    while let (Some(k), Some(v)) = (it.next(), it.next()) {
                        pairs.push((k, v));
                    }
                    EdnValue::Map(pairs)
                }
                NodeKind::Tagged => {
                    let inner = kids.first().map(&mut take).unwrap_or(EdnValue::Nil);
                    let tag =
                        &self.text[n.start.byte as usize + 1..(n.start.byte + n.open_len) as usize];
                    EdnValue::Tagged(tag.to_string(), Box::new(inner))
                }
                NodeKind::Nil => EdnValue::Nil,
                NodeKind::Bool(b) => EdnValue::Bool(*b),
                NodeKind::Integer(v) => EdnValue::Integer(*v),
                NodeKind::Float(f) => EdnValue::Float(*f),
                NodeKind::String(s) => EdnValue::String(s.clone()),
                NodeKind::Symbol(s) => EdnValue::Symbol(s.clone()),
                NodeKind::Keyword(s) => EdnValue::Keyword(s.clone()),
                NodeKind::Char(c) => EdnValue::Char(*c),
                NodeKind::BigInt => EdnValue::BigInt(self.source(i).to_string()),
                NodeKind::BigDec => EdnValue::BigDec(self.source(i).to_string()),
            };
            vals[i - id] = Some(v);
        }
        vals[0].take().unwrap_or(EdnValue::Nil)
    }

    /// Source-preserving edit primitive (C8.5, P1 scope): replace the source
    /// text of one node's span with `new_text` and reparse. Every byte outside
    /// that span, including comments and layout, is unchanged.
    ///
    /// The replacement must read as exactly one node in the same place: every
    /// node before and after the edited subtree keeps its kind and (shifted)
    /// position, so a replacement that glues onto a neighbouring token (for
    /// example `"x"` → `1` in `{:n"x"}`) is refused with `bad_argument`. The
    /// caller checks the semantic diff; the full `edit` operation (stale-source
    /// checks, writing) is P3.
    pub fn replace_node_text(&self, id: CstId, new_text: &str) -> Result<Cst, Diagnostic> {
        let old = &self.nodes[id];
        let (a, b) = (old.start.byte as usize, old.end.byte as usize);
        let mut s = String::with_capacity(self.text.len() + new_text.len());
        s.push_str(&self.text[..a]);
        s.push_str(new_text);
        s.push_str(&self.text[b..]);
        let new = parse_str(&s)?;
        let refuse = || {
            Diagnostic::at(
                Code::BadArgument,
                self.node(id).span,
                format!("replacement text `{new_text}` changes the surrounding token structure"),
            )
        };
        let shift = new_text.len() as i64 - (b - a) as i64;
        let old_end = old.subtree_end as usize;
        let same_place = new.nodes.get(id).is_some_and(|n| {
            n.start.byte as usize == a && n.end.byte as usize == a + new_text.len()
        });
        if !same_place || new.roots.len() != self.roots.len() {
            return Err(refuse());
        }
        let new_end = new.nodes[id].subtree_end as usize;
        if new.nodes.len() + old_end != self.nodes.len() + new_end {
            return Err(refuse());
        }
        for j in 0..id {
            let (o, n) = (&self.nodes[j], &new.nodes[j]);
            if o.kind != n.kind || o.start.byte != n.start.byte {
                return Err(refuse());
            }
        }
        for j in old_end..self.nodes.len() {
            let (o, n) = (&self.nodes[j], &new.nodes[j + new_end - old_end]);
            if o.kind != n.kind || o.start.byte as i64 + shift != n.start.byte as i64 {
                return Err(refuse());
            }
        }
        Ok(new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn err(s: &str) -> Diagnostic {
        parse_str(s).expect_err(s)
    }

    #[test]
    fn roundtrip_trivia_and_discards() {
        let s = " ; c\n(a , #_ #_ [x] {:k 1} b #{1 2} #inst \"x\" \\a 1N 1.5M)\n; end";
        let cst = parse_str(s).unwrap();
        assert_eq!(cst.print(), s);
        assert_eq!(cst.roots().len(), 1);
        let root = cst.roots()[0];
        assert_eq!(cst.children(root).len(), 7);
        assert_eq!(cst.leading(root).len(), 3);
        let b = cst.children(root)[1];
        assert!(matches!(cst.leading(b)[3], Trivia::Discard { .. }));
    }

    #[test]
    fn numbers() {
        let v = |s: &str| parse_str(s).unwrap().node(0).kind.clone();
        assert_eq!(v("-9223372036854775808"), NodeKind::Integer(i64::MIN));
        assert_eq!(v("1.0"), NodeKind::Float(1.0));
        assert_eq!(v("1e+300"), NodeKind::Float(1e300));
        assert_eq!(v("+5"), NodeKind::Integer(5));
        assert_eq!(err("9223372036854775808").code, Code::IntegerOutOfRange);
        assert_eq!(err("1e999").code, Code::FloatOutOfRange);
        assert_eq!(err("007").code, Code::InvalidToken);
        assert_eq!(err("0x10").code, Code::InvalidToken);
        assert_eq!(err("1/2").code, Code::InvalidToken);
        assert_eq!(err("1.").code, Code::InvalidNumber);
        assert_eq!(err("1e").code, Code::InvalidNumber);
        assert_eq!(err("12abc").code, Code::InvalidNumber);
    }

    #[test]
    fn stricter_than_edn_tokens() {
        for s in [
            "'a",
            "@a",
            "`a",
            "^a",
            "~a",
            "::a",
            "#:a{:b 1}",
            "a:b",
            ":a:b",
            "a#b",
            "#\"re\"",
            "#(x)",
            "a/b/c",
            ":",
            "##Inf",
        ] {
            assert_eq!(err(s).code, Code::InvalidToken, "{s}");
        }
        assert_eq!(err("\"\\b\"").code, Code::InvalidEscape);
        assert_eq!(err("\"\\ud800\"").code, Code::InvalidEscape);
        assert_eq!(err("\"\\udc00\"").code, Code::InvalidEscape);
        let ok = parse_str("\"\\ud83d\\ude00\"").unwrap();
        assert_eq!(ok.string(0), Some("\u{1F600}"));
    }

    #[test]
    fn structure_errors() {
        assert_eq!(err("(a").code, Code::UnbalancedDelimiter);
        assert_eq!(err("(a]").code, Code::UnbalancedDelimiter);
        assert_eq!(err(")").code, Code::UnbalancedDelimiter);
        assert_eq!(err("{:a}").code, Code::OddMapEntries);
        assert_eq!(err("{:a 1 :a 2}").code, Code::DuplicateMapKey);
        assert_eq!(err("#{1 1}").code, Code::DuplicateSetElement);
        assert_eq!(
            err("{{:a 1 :b 2} 1 {:b 2 :a 1} 2}").code,
            Code::DuplicateMapKey
        );
        assert_eq!(
            err("#{[1 #{2 3}] [1 #{3 2}]}").code,
            Code::DuplicateSetElement
        );
        assert_eq!(
            err("{#inst \"a\" 1 #inst \"a\" 2}").code,
            Code::DuplicateMapKey
        );
        assert!(parse_str("{[1 2] 1 [2 1] 2 (1 2) 3}").is_ok());
        assert!(parse_str("#_{:a 1 :b 2} {:a 1}").is_ok());
        assert_eq!(err("#_{:a 1 :a 2}").code, Code::DuplicateMapKey);
        assert_eq!(err("(#_)").code, Code::InvalidToken);
        assert_eq!(err("\"abc").code, Code::UnbalancedDelimiter);
    }

    #[test]
    fn scan_matches_parse_and_reports_shape() {
        for s in [
            "(pim {})",
            "(x)",
            "[1] (pim)",
            "",
            "; c",
            "#_(a) (pim) (pim)",
            "(\"pim\")",
            "()",
        ] {
            let sc = scan(s.as_bytes()).unwrap();
            let c = parse_str(s).unwrap();
            assert_eq!(sc.roots, c.roots().len(), "{s}");
            assert_eq!(sc.first, c.roots().first().map(|r| c.node(*r).span), "{s}");
            assert_eq!(sc.second, c.roots().get(1).map(|r| c.node(*r).span), "{s}");
            assert_eq!(
                sc.first_is_pim,
                c.roots()
                    .first()
                    .is_some_and(|r| c.head_symbol(*r) == Some("pim")),
                "{s}"
            );
        }
        for s in ["{:a 1 :a 2}", "(a", "[#_]", "\"\\q\""] {
            assert_eq!(
                scan(s.as_bytes()).unwrap_err(),
                parse_str(s).unwrap_err(),
                "{s}"
            );
        }
    }

    #[test]
    fn positions_count_scalars() {
        let cst = parse_str("\"é€\" x").unwrap();
        let x = cst.roots()[1];
        assert_eq!(cst.node(x).span.line_col(), (1, 6));
        assert_eq!(cst.node(x).span.byte_start, 8);
    }

    #[test]
    fn non_ascii_tag_open_span() {
        let c = parse_str("[#é \"x\" #{1}]").unwrap();
        let t = c.children(0)[0];
        assert_eq!(c.node(t).open.end_column, 4);
        assert_eq!(c.slice(c.node(t).open), "#é");
        assert_eq!(c.tag_name(t), Some("é"));
        let s = c.children(0)[1];
        assert_eq!(c.slice(c.node(s).open), "#{");
        assert_eq!(c.slice(c.node(s).close.unwrap()), "}");
        assert_eq!(c.print(), "[#é \"x\" #{1}]");
    }

    #[test]
    fn replace_refuses_token_gluing() {
        let c = parse_str("{:n\"x\"}").unwrap();
        let v = c.children(0)[1];
        assert!(c.replace_node_text(v, "1").is_err());
        let c = parse_str("[a\"x\"]").unwrap();
        let v = c.children(0)[1];
        let e = c.replace_node_text(v, "b").unwrap_err();
        assert_eq!(e.code, Code::BadArgument);
        assert!(c.replace_node_text(v, "\"y\"").is_ok());
        assert!(c.replace_node_text(v, "[1 [2]]").is_ok());
    }
}
