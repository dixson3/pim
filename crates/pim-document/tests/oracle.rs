//! G-09: differential test against `edn-format =3.3.0` (dev-only oracle,
//! parser-selection.md). Depth is checked (<= 128) before calling it, and its
//! error positions are ignored (they are transposed).

mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::*;
use edn_format::{Keyword, Symbol, Value as Ef};
use pim_core::model::canonical_json;
use pim_document::syntax::{EdnValue, MAX_DEPTH};
use pim_document::{Code, parse_str};
use serde_json::Value;

fn ident(text: &str) -> (Option<&str>, &str) {
    match text.split_once('/') {
        Some((ns, name)) if text != "/" => (Some(ns), name),
        _ => (None, text),
    }
}

fn to_ef(v: &EdnValue) -> Ef {
    match v {
        EdnValue::Nil => Ef::Nil,
        EdnValue::Bool(b) => Ef::Boolean(*b),
        EdnValue::Integer(i) => Ef::Integer(*i),
        EdnValue::Float(f) => Ef::from(*f),
        EdnValue::String(s) => Ef::String(s.clone()),
        EdnValue::Char(c) => Ef::Character(*c),
        EdnValue::Symbol(s) => match ident(s) {
            (Some(ns), n) => Ef::Symbol(Symbol::from_namespace_and_name(ns, n)),
            (None, n) => Ef::Symbol(Symbol::from_name(n)),
        },
        EdnValue::Keyword(s) => match ident(s) {
            (Some(ns), n) => Ef::Keyword(Keyword::from_namespace_and_name(ns, n)),
            (None, n) => Ef::Keyword(Keyword::from_name(n)),
        },
        EdnValue::BigInt(t) | EdnValue::BigDec(t) => edn_format::parse_str(t).unwrap(),
        EdnValue::List(xs) => Ef::List(xs.iter().map(to_ef).collect()),
        EdnValue::Vector(xs) => Ef::Vector(xs.iter().map(to_ef).collect()),
        EdnValue::Set(xs) => Ef::Set(xs.iter().map(to_ef).collect::<BTreeSet<_>>()),
        EdnValue::Map(kv) => Ef::Map(
            kv.iter()
                .map(|(k, v)| (to_ef(k), to_ef(v)))
                .collect::<BTreeMap<_, _>>(),
        ),
        EdnValue::Tagged(t, v) => Ef::TaggedElement(Symbol::from_name(t), Box::new(to_ef(v))),
    }
}

/// Max bracket depth of a text (cheap guard before calling edn-format).
fn depth(s: &str) -> usize {
    let (mut d, mut m) = (0usize, 0usize);
    for c in s.chars() {
        match c {
            '(' | '[' | '{' => {
                d += 1;
                m = m.max(d);
            }
            ')' | ']' | '}' => d = d.saturating_sub(1),
            _ => {}
        }
    }
    m
}

/// PIM-accepted text must be accepted by edn-format with the same value.
fn agree(text: &str) {
    let cst = parse_str(text).unwrap_or_else(|d| panic!("PIM rejects {text:?}: {d}"));
    assert!(depth(text) <= MAX_DEPTH);
    let ours = to_ef(&cst.to_edn(cst.roots()[0]));
    let theirs =
        edn_format::parse_str(text).unwrap_or_else(|e| panic!("edn-format rejects {text:?}: {e}"));
    assert_eq!(ours, theirs, "{text}");
}

#[test]
fn fixtures_agree_with_edn_format() {
    for f in [
        "valid/issue-plan.edn",
        "valid/issue-plan.generic.edn",
        "valid/issue-plan.reformatted.edn",
        "valid/research-process.edn",
        "sketch/app-definition-issue.sketch.edn",
        "sketch/instance-issue-plan.sketch.edn",
    ] {
        agree(&fixture_str(f));
    }
}

struct Gen(Rng);
impl Gen {
    fn ws(&mut self, out: &mut String) {
        match self.0.below(8) {
            0 => out.push_str(", "),
            1 => out.push_str(" ; c\n"),
            2 => out.push_str(" #_ [1 :x] "),
            3 => out.push('\n'),
            _ => out.push(' '),
        }
    }
    fn string(&mut self, out: &mut String) {
        out.push('"');
        for _ in 0..self.0.below(6) {
            match self.0.below(10) {
                0 => out.push_str("\\n"),
                1 => out.push_str("\\\""),
                2 => out.push_str("\\\\"),
                3 => out.push_str("\\t"),
                4 => out.push('é'),
                5 => out.push('\n'),
                6 => out.push_str("\\u00e9"),
                _ => out.push((b'a' + self.0.below(26) as u8) as char),
            }
        }
        out.push('"');
    }
    fn ident(&mut self) -> String {
        const C: &[&str] = &[
            "a", "b-c", "x.y", "q?", "s!", "*", "<=", "a_1", "é", "+", "-", "foo/bar", "ns.x/y-z",
        ];
        C[self.0.below(C.len() as u64) as usize].to_string()
    }
    fn value(&mut self, depth: usize, out: &mut String) {
        let n = if depth == 0 { 8 } else { 13 };
        match self.0.below(n) {
            0 => out.push_str("nil"),
            1 => out.push_str(if self.0.below(2) == 0 {
                "true"
            } else {
                "false"
            }),
            2 => out.push_str(&((self.0.next() as i64) >> self.0.below(64)).to_string()),
            3 => {
                let f = f64::from_bits(self.0.next());
                let f = if f.is_finite() { f } else { 0.5 };
                out.push_str(
                    &pim_document::profile::print_number(&serde_json::Number::from_f64(f).unwrap())
                        .unwrap(),
                );
            }
            4 => self.string(out),
            5 => {
                out.push(':');
                out.push_str(&self.ident());
            }
            6 => out.push_str(&self.ident()),
            7 => out.push_str(
                ["\\a", "\\newline", "\\space", "\\u00e9", "\\Z"][self.0.below(5) as usize],
            ),
            8 | 9 => {
                let (o, c) = if self.0.below(2) == 0 {
                    ('[', ']')
                } else {
                    ('(', ')')
                };
                out.push(o);
                for _ in 0..self.0.below(4) {
                    self.ws(out);
                    self.value(depth - 1, out);
                }
                out.push(c);
            }
            10 | 11 => {
                out.push('{');
                for i in 0..self.0.below(4) {
                    self.ws(out);
                    out.push_str(&format!(":k{i} "));
                    self.value(depth - 1, out);
                }
                out.push('}');
            }
            _ => {
                out.push_str("#{");
                for i in 0..self.0.below(4) {
                    out.push_str(&format!(" {i}"));
                }
                out.push('}');
            }
        }
    }
}

#[test]
fn generated_documents_agree_with_edn_format() {
    let mut g = Gen(Rng(42));
    for _ in 0..3000 {
        let mut s = String::from("(pim {:format :pim/document :version 1 :role :definition}");
        g.ws(&mut s);
        g.value(5, &mut s);
        s.push(')');
        agree(&s);
    }
}

/// Inputs PIM rejects at the syntax layer although edn-format accepts them.
/// Each is a place the profile is stricter than EDN (ADR 0014), named here.
const STRICTER: &[(&str, &str)] = &[
    ("[a:b]", "symbol containing `:`"),
    ("[schema_version:]", "symbol containing `:`"),
    ("[a#b]", "symbol containing `#`"),
    ("[:a#b]", "keyword containing `#`"),
    ("[#:a{:b 1}]", "`#:ns{}`"),
    (
        "[9223372036854775808]",
        "unsuffixed i64 overflow (integer_out_of_range)",
    ),
    ("[\"\\b\"]", "escape outside \\t \\r \\n \\\\ \\\" \\uXXXX"),
    ("[\"\\f\"]", "escape outside \\t \\r \\n \\\\ \\\" \\uXXXX"),
    ("[\"\\/\"]", "escape outside \\t \\r \\n \\\\ \\\" \\uXXXX"),
    ("[\"\\ud800\"]", "lone surrogate"),
    (
        "[1e999]",
        "C1.6: float overflow is float_out_of_range, never infinity",
    ),
];

/// Inputs that violate the EDN spec itself and that edn-format nevertheless
/// accepts (edn-format is laxer than EDN here; PIM follows the spec).
const EDN_SPEC_INVALID: &[(&str, &str)] = &[
    (
        "[.0]",
        "symbol starting with `.` then a digit (edn-format: symbol)",
    ),
    (
        "[1.]",
        "float `frac` needs at least one digit (edn-format: 1.0)",
    ),
];

/// Other C1.4 inputs PIM refuses (edn-format's verdict is printed).
const BOTH_REJECT: &[&str] = &[
    "['a]",
    "[@a]",
    "[`a]",
    "[^a]",
    "[~a]",
    "[::a]",
    "[007]",
    "[0x10]",
    "[1/2]",
    "[#\"re\"]",
    "[#(x)]",
    "[a/b/c]",
];

#[test]
fn stricter_than_edn_list_is_explicit() {
    for (text, why) in STRICTER {
        let d = parse_str(text).expect_err(text);
        assert!(
            matches!(
                d.code,
                Code::InvalidToken
                    | Code::InvalidEscape
                    | Code::IntegerOutOfRange
                    | Code::FloatOutOfRange
            ),
            "{text}: {d}"
        );
        let ef = edn_format::parse_str(text);
        // Every listed case is either accepted by edn-format (true divergence,
        // justified by `why`) or also rejected; record which.
        eprintln!(
            "{text:28} edn-format={:5} pim={} ({why})",
            ef.is_ok(),
            d.code
        );
    }
    for (text, why) in EDN_SPEC_INVALID {
        let d = parse_str(text).expect_err(text);
        assert!(
            matches!(d.code, Code::InvalidToken | Code::InvalidNumber),
            "{text}: {d}"
        );
        assert!(edn_format::parse_str(text).is_ok(), "{text}");
        eprintln!(
            "{text:28} edn-format=true  pim={} (EDN spec: {why})",
            d.code
        );
    }
    for text in BOTH_REJECT {
        let d = parse_str(text).expect_err(text);
        assert_eq!(d.code, Code::InvalidToken, "{text}");
        eprintln!(
            "{text:28} edn-format={:5} pim={}",
            edn_format::parse_str(text).is_ok(),
            d.code
        );
    }
}

/// Mutation fuzz: insert one character into generated valid documents. If
/// edn-format accepts and PIM rejects at the syntax layer, the offending
/// token must belong to a C1.4 category.
#[test]
fn mutation_fuzz_divergences_are_on_the_c14_list() {
    const INSERT: &[char] = &[
        ':', '#', '\'', '@', '0', '/', '\\', '"', '{', '}', '(', ')', '^', '~', '`', 'N', 'M', '.',
        'e', '-',
    ];
    let mut g = Gen(Rng(7));
    let mut divergences = 0;
    let mut oracle_defects = 0;
    let mut by_code: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut by_category: BTreeMap<&'static str, usize> = BTreeMap::new();
    for _ in 0..3000 {
        let mut s = String::from("[");
        g.value(3, &mut s);
        s.push(']');
        let chars: Vec<char> = s.chars().collect();
        let at = g.0.below(chars.len() as u64 + 1) as usize;
        let c = INSERT[g.0.below(INSERT.len() as u64) as usize];
        let mut m: String = chars[..at].iter().collect();
        m.push(c);
        m.extend(&chars[at..]);
        if depth(&m) > MAX_DEPTH {
            continue;
        }
        let ours = parse_str(&m);
        let theirs = edn_format::parse_str(&m);
        match (&ours, &theirs) {
            (Ok(cst), Ok(v)) => {
                // edn-format ignores trailing input; compare only single-form docs.
                let ours = to_ef(&cst.to_edn(cst.roots()[0]));
                if cst.roots().len() == 1 && &ours != v {
                    // Known edn-format 3.3.0 defect: a `;` comment directly
                    // after a symbol glues the next line's token onto it
                    // (`[M;c\nb]` reads as symbol `Mb`). EDN: `;` starts a
                    // comment, which ends the token; PIM reads `M` and `b`.
                    assert!(
                        glued_comment(&m),
                        "{m:?}: ours {ours:?} != edn-format {v:?}"
                    );
                    oracle_defects += 1;
                }
            }
            (Err(d), Ok(_)) => {
                divergences += 1;
                *by_code.entry(d.code.as_str()).or_default() += 1;
                let tok =
                    &m[d.span.map_or(0, |s| s.byte_start)..d.span.map_or(m.len(), |s| s.byte_end)];
                let Some(category) = classify(&m, d, tok) else {
                    panic!("{m:?}: unexplained divergence: {d} (token {tok:?})");
                };
                *by_category.entry(category).or_default() += 1;
            }
            _ => {}
        }
    }
    eprintln!(
        "divergences (edn-format accepts, PIM syntax rejects): {divergences}; edn-format comment defects: {oracle_defects}; by code: {by_code:?}; by category: {by_category:#?}"
    );
}

/// Name the specific rule behind a divergence (edn-format accepts, PIM's
/// syntax layer rejects), or `None` if it is unexplained. The rule comes from
/// the diagnostic message, and the token text must actually exhibit it, so a
/// wrong rejection (for example of a plain keyword `:a`) is never excused.
fn classify(m: &str, d: &pim_document::Diagnostic, tok: &str) -> Option<&'static str> {
    let detail = d.message.split_once("`: ").map(|x| x.1).unwrap_or("");
    let rest = tok.get(1..).unwrap_or("");
    let digit_at = |i: usize| tok.chars().nth(i).is_some_and(|c| c.is_ascii_digit());
    // Any syntax error located after a complete first form: edn-format reads
    // one form and ignores the rest (C1.1 rejects trailing input anyway).
    if first_form_end(m).is_some_and(|end| d.span.is_some_and(|s| s.byte_start >= end)) {
        return Some("C1.1: input after the first complete form (edn-format ignores it)");
    }
    // edn-format defect (see `edn_format_comment_defect_is_real`): a `;`
    // directly after a token glues the next line's token onto it.
    if d.span.is_some_and(|s| m[s.byte_end..].starts_with(';')) {
        return Some("edn-format defect: `;` comment glued to the preceding token");
    }
    let c = match d.code {
        // A character literal is one whole token: `\c`, a named character or
        // `\uNNNN` (as Clojure reads it); edn-format splits `\u00e09` into
        // `\u00e0` and `9`.
        Code::InvalidToken
            if d.message.starts_with("invalid character literal `\\")
                || d.message.ends_with("a character literal needs a character") =>
        {
            "EDN spec: malformed character literal token"
        }
        Code::InvalidToken => match detail {
            "symbol contains `:`" | "keyword contains `:`" if rest.contains(':') => {
                "C1.4: `:` after the first character"
            }
            "symbol contains `#`" | "keyword contains `#`" if rest.contains('#') => {
                "C1.4: `#` after the first character"
            }
            "`::` auto-resolved keywords are not EDN" if tok.starts_with("::") => "C1.4: `::kw`",
            "`#:` namespaced maps are not PIM EDN" if tok.starts_with("#:") => "C1.4: `#:ns{}`",
            "Clojure reader macros are not EDN" if ["'", "@", "`", "^", "~"].contains(&tok) => {
                "C1.4: reader macro"
            }
            "`#\"` regular expressions are not EDN" if tok.starts_with("#\"") => "C1.4: `#\"re\"`",
            "`#(` anonymous functions are not EDN" if tok.starts_with("#(") => "C1.4: `#(...)`",
            "leading zeros are not allowed"
                if tok.trim_start_matches(['+', '-']).starts_with('0') =>
            {
                "C1.4: leading-zero integer"
            }
            "hexadecimal integers are not EDN" if tok.contains(['x', 'X']) => "C1.4: `0x..`",
            "ratios are not PIM EDN" if tok.contains('/') => "C1.4: ratio",
            "keyword cannot start with a digit" if tok.starts_with(':') && digit_at(1) => {
                "EDN spec: keyword `:1` (name starts with a digit)"
            }
            "keyword cannot start like a number"
                if tok.starts_with([':'])
                    && tok[1..].starts_with(['+', '-', '.'])
                    && digit_at(2) =>
            {
                "EDN spec: keyword `:-1` (starts like a number)"
            }
            "symbol cannot start like a number"
                if tok.starts_with(['+', '-', '.']) && digit_at(1) =>
            {
                "EDN spec: symbol `.5` (starts like a number)"
            }
            "invalid keyword `:/`" if tok == ":/" => "EDN spec: keyword `:/`",
            "`#` must be followed by `{`, `_` or a tag symbol"
                if tok.starts_with('#') && !tok[1..].starts_with(char::is_alphabetic) =>
            {
                "EDN spec: a tag must start with an alphabetic character (`#.`)"
            }
            "`##` symbolic values are not PIM EDN" if tok.starts_with("##") => {
                "EDN spec: `##Inf`-style symbolic values are not EDN"
            }
            "symbol cannot start with a digit" | "keyword cannot start with a digit"
                if tok
                    .split('/')
                    .nth(1)
                    .is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit())) =>
            {
                "EDN spec: name segment after `/` starts with a digit"
            }
            _ => return None,
        },
        Code::InvalidNumber if tok.ends_with('.') => "EDN spec: float `1.` (empty frac)",
        Code::InvalidNumber if tok.contains(".e") || tok.contains(".E") => {
            "EDN spec: float `1.e5` (empty frac)"
        }
        Code::InvalidEscape => {
            "C1.4: escape outside \\t \\r \\n \\\\ \\\" \\uXXXX / lone surrogate"
        }
        Code::IntegerOutOfRange => "C1.4/C1.6: unsuffixed integer outside i64",
        Code::FloatOutOfRange if edn_format::parse_str(m).is_ok_and(|v| contains_inf(&v)) => {
            "C1.6: float overflow is float_out_of_range, never infinity"
        }
        _ => return None,
    };
    Some(c)
}

#[test]
fn classifier_does_not_excuse_wrong_rejections() {
    use pim_document::Diagnostic;
    let fake = |msg: &str| {
        Diagnostic::at(
            Code::InvalidToken,
            parse_str("x").unwrap().node(0).span,
            msg,
        )
    };
    // A plain keyword wrongly refused for a rule it does not exhibit.
    assert_eq!(
        classify(
            "[:a]",
            &fake("invalid token `:a`: keyword contains `:`"),
            ":a"
        ),
        None
    );
    assert_eq!(
        classify(
            "[a]",
            &fake("invalid token `a`: Clojure reader macros are not EDN"),
            "a"
        ),
        None
    );
    assert_eq!(
        classify(
            "[7]",
            &fake("invalid token `7`: leading zeros are not allowed"),
            "7"
        ),
        None
    );
    assert_eq!(
        classify("[q]", &fake("invalid token `q`: something new"), "q"),
        None
    );
    // Each named spec-defensible case is classified, by its real diagnostic.
    for (text, want) in [
        (":1", "EDN spec: keyword `:1` (name starts with a digit)"),
        (":-1", "EDN spec: keyword `:-1` (starts like a number)"),
        (":/", "EDN spec: keyword `:/`"),
        ("1.", "EDN spec: float `1.` (empty frac)"),
        ("1.e5", "EDN spec: float `1.e5` (empty frac)"),
        (".5", "EDN spec: symbol `.5` (starts like a number)"),
    ] {
        let m = format!("[{text}]");
        let d = parse_str(&m).unwrap_err();
        let tok = &m[d.span.unwrap().byte_start..d.span.unwrap().byte_end];
        assert_eq!(classify(&m, &d, tok), Some(want), "{text}: {d}");
        eprintln!(
            "{text:6} edn-format accepts: {}",
            edn_format::parse_str(&m).is_ok()
        );
    }
}

/// End offset of the first complete top-level form, if PIM can read one.
fn first_form_end(m: &str) -> Option<usize> {
    (1..=m.len()).filter(|l| m.is_char_boundary(*l)).find(|l| {
        parse_str(&m[..*l]).is_ok_and(|c| {
            let ends_token = m[*l..]
                .chars()
                .next()
                .is_none_or(|ch| ch.is_whitespace() || "()[]{}\",;\\".contains(ch));
            let root = c.roots().first().map(|r| c.node(*r));
            // Collections and strings end at their closing delimiter.
            let self_closing = root.is_some_and(|n| {
                n.close.is_some() || matches!(n.kind, pim_document::syntax::NodeKind::String(_))
            });
            c.roots().len() == 1 && (self_closing || ends_token)
        })
    })
}

/// A symbol/number character immediately followed by `;`.
fn glued_comment(s: &str) -> bool {
    let c: Vec<char> = s.chars().collect();
    c.windows(2)
        .any(|w| w[1] == ';' && !w[0].is_whitespace() && !"[](){},\";".contains(w[0]))
}

#[test]
fn edn_format_comment_defect_is_real() {
    // Documents the oracle defect excluded above; PIM reads two symbols.
    let cst = parse_str("[M;c\nb]").unwrap();
    assert_eq!(
        cst.to_edn(0),
        EdnValue::Vector(vec![
            EdnValue::Symbol("M".into()),
            EdnValue::Symbol("b".into())
        ])
    );
    assert_eq!(
        edn_format::parse_str("[M;c\nb]").unwrap(),
        Ef::Vector(vec![Ef::Symbol(Symbol::from_name("Mb"))])
    );
}

fn contains_inf(v: &Ef) -> bool {
    match v {
        Ef::Float(f) => f.0.is_infinite(),
        Ef::Vector(xs) | Ef::List(xs) => xs.iter().any(contains_inf),
        Ef::Map(m) => m.iter().any(|(k, v)| contains_inf(k) || contains_inf(v)),
        _ => false,
    }
}

fn ef_to_json(v: &Ef) -> Value {
    match v {
        Ef::Nil => Value::Null,
        Ef::Boolean(b) => Value::Bool(*b),
        Ef::Integer(i) => Value::from(*i),
        Ef::Float(f) => serde_json::Number::from_f64(f.0)
            .map(Value::Number)
            .unwrap(),
        Ef::String(s) => Value::String(s.clone()),
        Ef::Keyword(k) => Value::String(match k.namespace() {
            Some(ns) => format!("{ns}/{}", k.name()),
            None => k.name().to_string(),
        }),
        Ef::Vector(xs) => Value::Array(xs.iter().map(ef_to_json).collect()),
        Ef::Map(m) => Value::Object(
            m.iter()
                .map(|(k, v)| match ef_to_json(k) {
                    Value::String(s) => (s, ef_to_json(v)),
                    other => panic!("non-string key {other}"),
                })
                .collect(),
        ),
        other => panic!("not a profile value: {other:?}"),
    }
}

fn canon(v: &Value) -> String {
    let mut s = String::new();
    canonical_json(v, &mut s);
    s
}

#[test]
fn golden_f01_property_payloads_agree() {
    let c = compile("valid/issue-plan.edn");
    let mut n = 0;
    for node in &c.definition.nodes {
        let src = c.cst.source(node.props_node.unwrap());
        let theirs = ef_to_json(&edn_format::parse_str(src).unwrap());
        let ours = Value::Object(node.props.clone().into_iter().collect());
        assert_eq!(canon(&ours), canon(&theirs), "{}", node.alias);
        n += 1;
    }
    let src = "{:reason \"Decision must cite the research\"}";
    let e = c.definition.edge("decision-input").unwrap();
    assert_eq!(
        canon(&Value::Object(e.props.clone().into_iter().collect())),
        canon(&ef_to_json(&edn_format::parse_str(src).unwrap()))
    );
    assert_eq!(n, 4);
}
