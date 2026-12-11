//! EDN store files and sidecar logs (ADR 0021): the on-disk format of an
//! `edn:PATH` store. This is a separate format from version 1 documents
//! ([`crate::envelope`]): a store file is a sequence of top-level forms,
//! one per newline-terminated line.
//!
//! ```text
//! NAME.edn
//! (pim {:format :pim/store :version 1 :id "STORE-ID" :log :inline|:sidecar})
//! (record RECORD) ...
//! (snapshot {:head "HASH" :seq N :records COUNT :clock CLOCK :digest "HASH"})
//! (command {:seq N :parent "HASH" :digest "HASH"} (event PAYLOAD {:digest "HASH"}) ...) ...
//!
//! NAME-log.edn
//! (pim {:format :pim/store-log :version 1 :store "STORE-ID" :base "HASH" :seq N})
//! (command ...) ...
//! ```
//!
//! * `RECORD` is the serde form of one reducer record
//!   ([`pim_core::RecordForm`]) and `CLOCK` that of
//!   [`pim_core::authority::ClockState`], both as exact JSON with string
//!   keys. `event` is the instance-journal form ([`crate::instance`]) with
//!   its digest.
//! * Commands form a hash chain ([`genesis_head`], [`Command::digest`])
//!   and are numbered from 1 over the whole life of the store; a snapshot
//!   and a sidecar header carry the head and number they continue from.
//!
//! **Reading.** [`read_store_file`], [`read_sidecar`] and [`read_store`]
//! return the parsed content and a [`Tail`] classifying any bytes after the
//! last newline. Only that final unterminated line can be a torn tail. If
//! it is a complete command that is valid and chains from the head it is
//! committed ([`Tail::Unterminated`]); otherwise it was never acknowledged
//! and is left out ([`Tail::Torn`]). Every other defect is a
//! [`StoreFileError`] naming the file and the byte offset, and nothing is
//! dropped or repaired. Nothing here opens, writes or changes a file.
//!
//! **Printing.** Every printer emits its form on exactly one line ending in
//! a newline; a line is accepted by the reader only if it is byte for byte
//! what the printer emits for its content, so printing is deterministic and
//! `read(print(x)) == x`. The `*_checked` printers read their output back
//! and refuse a form the reader would not return unchanged (a value EDN
//! cannot carry, a form over the reader limits); a writer calls them before
//! it appends.
//!
//! **Limits.** Each form is subject to the reader limits of
//! [`crate::syntax`] (16 MiB, 128 levels). The file as a whole has none.
//!
//! Author: James Dixson (`dixson3`). License: MIT.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use pim_core::authority::ClockState;
use pim_core::model::canonical_json;
use pim_core::{BaseState, Iota, NodeRecord};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::diag::{Code, Diagnostic};
use crate::instance::{EVENT_FORM, print_event, print_payload, read_event_form};
use crate::profile::{print_string, value_to_json};
use crate::syntax::{Cst, CstId, MAX_SIZE, NodeKind};

/// Header `:format` of a store file.
pub const STORE_FORMAT: &str = "pim/store";
/// Header `:format` of a sidecar log.
pub const LOG_FORMAT: &str = "pim/store-log";
/// The only `:version` of both.
pub const STORE_VERSION: i64 = 1;
/// The record form.
pub const RECORD_FORM: &str = "record";
/// The snapshot form.
pub const SNAPSHOT_FORM: &str = "snapshot";
/// The command form.
pub const COMMAND_FORM: &str = "command";

const PIM_FORM: &str = "pim";
const LOG_SUFFIX: &str = "-log.edn";
const STORE_SUFFIX: &str = ".edn";

// ------------------------------------------------------------------ errors

/// Which of the two files a defect is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FileKind {
    /// `NAME.edn`.
    Store,
    /// `NAME-log.edn`.
    Sidecar,
}

impl FileKind {
    /// Wire spelling.
    pub fn as_str(self) -> &'static str {
        match self {
            FileKind::Store => "store",
            FileKind::Sidecar => "sidecar",
        }
    }
}

/// What is wrong with a store file or sidecar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Defect {
    /// The file does not start with a complete header line.
    MissingHeader,
    /// A header line after the first.
    DuplicateHeader,
    /// The header `:format` is not the one this file must have.
    UnknownFormat,
    /// The header `:version` is not 1.
    UnsupportedVersion,
    /// A newline-terminated line that is not exactly one valid form in its
    /// printed spelling.
    InvalidForm,
    /// A form over the reader limits (16 MiB, 128 levels).
    FormLimit,
    /// A top-level form that is not `pim`, `record`, `snapshot` or
    /// `command`.
    UnknownForm,
    /// A form in a place the format does not allow (a record after the
    /// snapshot, a command before it, a second snapshot, a record or
    /// snapshot in a sidecar).
    MisplacedForm,
    /// Records without the snapshot that closes them.
    MissingSnapshot,
    /// A snapshot whose record count or clock disagrees with the file.
    SnapshotMismatch,
    /// An event, command or snapshot digest that does not match its
    /// content.
    BadDigest,
    /// A command whose `:parent` is not the head it follows.
    BrokenChain,
    /// A command whose `:seq` is not one more than its predecessor's.
    SequenceGap,
    /// A sidecar that names another store.
    SidecarStore,
    /// A sidecar that does not continue from the store file's head.
    SidecarBase,
    /// A value the format cannot carry (print side only).
    Unrepresentable,
    /// A file name that cannot be a store file.
    BadName,
}

impl Defect {
    /// Wire spelling.
    pub fn as_str(self) -> &'static str {
        match self {
            Defect::MissingHeader => "missing_header",
            Defect::DuplicateHeader => "duplicate_header",
            Defect::UnknownFormat => "unknown_format",
            Defect::UnsupportedVersion => "unsupported_version",
            Defect::InvalidForm => "invalid_form",
            Defect::FormLimit => "form_limit",
            Defect::UnknownForm => "unknown_form",
            Defect::MisplacedForm => "misplaced_form",
            Defect::MissingSnapshot => "missing_snapshot",
            Defect::SnapshotMismatch => "snapshot_mismatch",
            Defect::BadDigest => "bad_digest",
            Defect::BrokenChain => "broken_chain",
            Defect::SequenceGap => "sequence_gap",
            Defect::SidecarStore => "sidecar_store",
            Defect::SidecarBase => "sidecar_base",
            Defect::Unrepresentable => "unrepresentable",
            Defect::BadName => "bad_name",
        }
    }
}

/// A refused store file, sidecar or form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoreFileError {
    /// What is wrong.
    pub defect: Defect,
    /// The file it is in.
    pub file: FileKind,
    /// Byte offset in that file: the start of the offending line, or the
    /// position inside it when the reader has one.
    pub offset: usize,
    /// Human-readable detail; deterministic for identical input.
    pub message: String,
}

impl fmt::Display for StoreFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} file, byte {}: {}: {}",
            self.file.as_str(),
            self.offset,
            self.defect.as_str(),
            self.message
        )
    }
}

impl std::error::Error for StoreFileError {}

/// A defect inside one line, before the line's place in a file is known.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormError {
    /// What is wrong.
    pub defect: Defect,
    /// Byte offset inside the line.
    pub offset: usize,
    /// Detail.
    pub message: String,
}

impl FormError {
    fn new(defect: Defect, offset: usize, message: impl Into<String>) -> Self {
        FormError {
            defect,
            offset,
            message: message.into(),
        }
    }

    fn in_file(self, file: FileKind, line_offset: usize) -> StoreFileError {
        StoreFileError {
            defect: self.defect,
            file,
            offset: line_offset + self.offset,
            message: self.message,
        }
    }
}

impl fmt::Display for FormError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "byte {}: {}: {}",
            self.offset,
            self.defect.as_str(),
            self.message
        )
    }
}

impl std::error::Error for FormError {}

fn file_error(
    defect: Defect,
    file: FileKind,
    offset: usize,
    message: impl Into<String>,
) -> StoreFileError {
    StoreFileError {
        defect,
        file,
        offset,
        message: message.into(),
    }
}

// ------------------------------------------------------------------- model

/// Where new commands go (header `:log`). A setting, not part of the
/// store's identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LogMode {
    /// Commands are appended to the store file.
    Inline,
    /// Commands are appended to the sidecar log.
    Sidecar,
}

impl LogMode {
    /// The keyword name.
    pub fn as_str(self) -> &'static str {
        match self {
            LogMode::Inline => "inline",
            LogMode::Sidecar => "sidecar",
        }
    }
}

/// The store file header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoreHeader {
    /// Store id.
    pub id: String,
    /// The `:log` setting.
    pub log: LogMode,
}

/// The sidecar log header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogHeader {
    /// Id of the store this log belongs to.
    pub store: String,
    /// Head of the store file when the log was created.
    pub base: String,
    /// Sequence number of the last command before the log.
    pub seq: u64,
}

/// One committed application command: every event it wrote, in issue
/// order, with its place in the chain.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    /// Number of this command, from 1 over the life of the store.
    pub seq: u64,
    /// Head before this command.
    pub parent: String,
    /// The exact events.
    pub events: Vec<Iota>,
}

impl Command {
    /// The command's digest, which becomes the head: sha256 hex of the
    /// canonical JSON of `{"events": [..], "parent": P, "seq": N}`, events
    /// in full (`at` included).
    pub fn digest(&self) -> String {
        let events: Vec<Value> = self
            .events
            .iter()
            .map(|i| serde_json::to_value(i).expect("an iota is always serializable"))
            .collect();
        sha256_canonical(&json!({
            "events": events,
            "parent": self.parent,
            "seq": self.seq,
        }))
    }
}

/// The state a compressed store file starts from: its records in file
/// order and its clock, with the head and number of the last command they
/// cover.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    /// Head after the last command the snapshot covers.
    pub head: String,
    /// Number of that command (0 if the store had none).
    pub seq: u64,
    /// Records and clock.
    pub base: BaseState,
}

impl Snapshot {
    /// The snapshot's digest: sha256 hex of the canonical JSON of
    /// `{"clock": C, "head": H, "records": [..], "seq": N}`, records in
    /// file order.
    pub fn digest(&self) -> Result<String, FormError> {
        let records = self
            .base
            .records
            .iter()
            .map(record_value)
            .collect::<Result<Vec<_>, _>>()?;
        Ok(snapshot_digest(
            &records,
            &clock_value(&self.base.clock),
            &self.head,
            self.seq,
        ))
    }
}

fn snapshot_digest(records: &[Value], clock: &Value, head: &str, seq: u64) -> String {
    sha256_canonical(&json!({
        "clock": clock,
        "head": head,
        "records": records,
        "seq": seq,
    }))
}

fn sha256_canonical(v: &Value) -> String {
    let mut s = String::new();
    canonical_json(v, &mut s);
    hex::encode(Sha256::digest(s.as_bytes()))
}

/// The head of a store that has no command yet: sha256 hex of the
/// canonical JSON of the header's format, version and store id. The `:log`
/// setting is not part of it.
pub fn genesis_head(store_id: &str) -> String {
    sha256_canonical(&json!({
        "format": STORE_FORMAT,
        "id": store_id,
        "version": STORE_VERSION,
    }))
}

fn record_value(r: &NodeRecord) -> Result<Value, FormError> {
    r.to_value()
        .map_err(|e| FormError::new(Defect::Unrepresentable, 0, e.to_string()))
}

fn clock_value(c: &ClockState) -> Value {
    serde_json::to_value(c).expect("a clock state is always serializable")
}

fn is_hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

// ------------------------------------------------------------------- paths

/// Check that `path` can name a store file: it ends in `.edn` and is not
/// itself named `*-log.edn`.
pub fn check_store_name(path: &Path) -> Result<(), StoreFileError> {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let bad = |m: &str| Err(file_error(Defect::BadName, FileKind::Store, 0, m));
    if name.ends_with(LOG_SUFFIX) {
        return bad("a store file may not be named `*-log.edn`: that is a sidecar log");
    }
    if !name.ends_with(STORE_SUFFIX) || name.len() == STORE_SUFFIX.len() {
        return bad("a store file is named `NAME.edn`");
    }
    Ok(())
}

/// `NAME-log.edn` beside the store file `NAME.edn`. Derive it from the
/// canonical path of the store file so two spellings share one sidecar.
pub fn sidecar_path(store: &Path) -> PathBuf {
    let name = store.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let stem = name.strip_suffix(STORE_SUFFIX).unwrap_or(name);
    store.with_file_name(format!("{stem}{LOG_SUFFIX}"))
}

/// `NAME.edn.lock` beside the store file `NAME.edn` (canonical path, as
/// for [`sidecar_path`]).
pub fn lock_path(store: &Path) -> PathBuf {
    let name = store.file_name().and_then(|n| n.to_str()).unwrap_or("");
    store.with_file_name(format!("{name}.lock"))
}

// ----------------------------------------------------------------- scanner

/// A file split into its lines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scanned<'a> {
    /// Every newline-terminated line: byte offset of its first byte and its
    /// bytes without the newline.
    pub lines: Vec<(usize, &'a [u8])>,
    /// The bytes after the last newline, if any, with the offset where
    /// they start.
    pub tail: Option<(usize, &'a [u8])>,
}

/// Split `bytes` at newlines. Nothing is interpreted: a newline inside a
/// string is always printed escaped, so every raw newline ends a form.
pub fn scan_lines(bytes: &[u8]) -> Scanned<'_> {
    let mut lines = Vec::new();
    let mut start = 0;
    for (i, b) in bytes.iter().enumerate() {
        if *b == b'\n' {
            lines.push((start, &bytes[start..i]));
            start = i + 1;
        }
    }
    let tail = (start < bytes.len()).then(|| (start, &bytes[start..]));
    Scanned { lines, tail }
}

// ---------------------------------------------------------------- printers

fn unrepresentable(d: Diagnostic) -> FormError {
    FormError::new(Defect::Unrepresentable, 0, d.message)
}

fn render_store_header(h: &StoreHeader) -> String {
    format!(
        "({PIM_FORM} {{:format :{STORE_FORMAT} :version {STORE_VERSION} :id {} :log :{}}})",
        print_string(&h.id),
        h.log.as_str()
    )
}

fn render_log_header(h: &LogHeader) -> String {
    format!(
        "({PIM_FORM} {{:format :{LOG_FORMAT} :version {STORE_VERSION} :store {} :base {} :seq {}}})",
        print_string(&h.store),
        print_string(&h.base),
        h.seq
    )
}

fn render_record(r: &NodeRecord) -> Result<String, FormError> {
    let payload = print_payload(&record_value(r)?).map_err(unrepresentable)?;
    Ok(format!("({RECORD_FORM} {payload})"))
}

fn render_snapshot_line(s: &SnapshotLine) -> Result<String, FormError> {
    let clock = print_payload(&clock_value(&s.clock)).map_err(unrepresentable)?;
    Ok(format!(
        "({SNAPSHOT_FORM} {{:head {} :seq {} :records {} :clock {clock} :digest {}}})",
        print_string(&s.head),
        s.seq,
        s.records,
        print_string(&s.digest)
    ))
}

fn render_command(c: &Command, digest: &str) -> Result<String, FormError> {
    let mut out = format!(
        "({COMMAND_FORM} {{:seq {} :parent {} :digest {}}}",
        c.seq,
        print_string(&c.parent),
        print_string(digest)
    );
    for e in &c.events {
        out.push(' ');
        out.push_str(&print_event(e).map_err(unrepresentable)?);
    }
    out.push(')');
    Ok(out)
}

fn line(mut s: String) -> String {
    s.push('\n');
    s
}

/// The store header line.
pub fn print_store_header(h: &StoreHeader) -> String {
    line(render_store_header(h))
}

/// The sidecar header line.
pub fn print_log_header(h: &LogHeader) -> String {
    line(render_log_header(h))
}

/// One record line.
pub fn print_record(r: &NodeRecord) -> Result<String, FormError> {
    render_record(r).map(line)
}

/// The snapshot line that closes `snapshot.base.records`.
pub fn print_snapshot(snapshot: &Snapshot) -> Result<String, FormError> {
    render_snapshot_line(&SnapshotLine {
        head: snapshot.head.clone(),
        seq: snapshot.seq,
        records: snapshot.base.records.len() as u64,
        clock: snapshot.base.clock.clone(),
        digest: snapshot.digest()?,
    })
    .map(line)
}

/// One command line, with its digest.
pub fn print_command(c: &Command) -> Result<String, FormError> {
    render_command(c, &c.digest()).map(line)
}

/// Read `text` (one printed line, newline included) back and require the
/// form the reader returns to equal `expected`.
fn read_back(text: &str, expected: &Form) -> Result<(), FormError> {
    let body = text.strip_suffix('\n').unwrap_or(text);
    if body.contains('\n') {
        return Err(FormError::new(
            Defect::Unrepresentable,
            0,
            "the printed form spans more than one line",
        ));
    }
    match read_form(body.as_bytes()) {
        Ok(form) if &form == expected => Ok(()),
        Ok(_) => Err(FormError::new(
            Defect::Unrepresentable,
            0,
            "the form does not read back as it was printed",
        )),
        Err(e) => Err(FormError::new(
            if e.defect == Defect::FormLimit {
                Defect::FormLimit
            } else {
                Defect::Unrepresentable
            },
            e.offset,
            format!("the printed form cannot be read back: {}", e.message),
        )),
    }
}

/// [`print_store_header`], read back and compared before it is returned.
pub fn print_store_header_checked(h: &StoreHeader) -> Result<String, FormError> {
    let text = print_store_header(h);
    read_back(&text, &Form::StoreHeader(h.clone()))?;
    Ok(text)
}

/// [`print_log_header`], read back and compared before it is returned.
pub fn print_log_header_checked(h: &LogHeader) -> Result<String, FormError> {
    let text = print_log_header(h);
    read_back(&text, &Form::LogHeader(h.clone()))?;
    Ok(text)
}

/// [`print_record`], read back and compared before it is returned.
pub fn print_record_checked(r: &NodeRecord) -> Result<String, FormError> {
    let text = print_record(r)?;
    read_back(&text, &Form::Record(Box::new(r.clone())))?;
    Ok(text)
}

/// [`print_command`], read back and compared before it is returned: the
/// check a writer runs before it appends. A command the reader would
/// refuse (a form over the reader limits, a value the event form cannot
/// carry, such as an integer above `i64::MAX`) is refused here, with
/// nothing written.
pub fn print_command_checked(c: &Command) -> Result<String, FormError> {
    let text = print_command(c)?;
    read_back(&text, &Form::Command(c.clone()))?;
    Ok(text)
}

/// A whole store file: header, then the snapshot's records and snapshot
/// line if there is one, then the commands. Not validated; read it back
/// with [`read_store_file`].
pub fn print_store_file(
    header: &StoreHeader,
    snapshot: Option<&Snapshot>,
    commands: &[Command],
) -> Result<String, FormError> {
    let mut out = print_store_header(header);
    if let Some(s) = snapshot {
        for r in &s.base.records {
            out.push_str(&print_record(r)?);
        }
        out.push_str(&print_snapshot(s)?);
    }
    for c in commands {
        out.push_str(&print_command(c)?);
    }
    Ok(out)
}

/// Prefix of the canonical EDN archive preamble. Its digest covers the exact
/// bytes of the self-contained store file following the first newline.
const ARCHIVE_PREFIX: &str = "(pim {:format :pim/store-archive ";

fn archive_header(body: &[u8]) -> String {
    format!(
        "{ARCHIVE_PREFIX}:version 1 :sha256 \"{:x}\"}})",
        Sha256::digest(body)
    )
}

/// Does the file declare an EDN store archive?
pub fn is_archive(bytes: &[u8]) -> bool {
    bytes.starts_with(ARCHIVE_PREFIX.as_bytes())
}

/// Print an archive from the captured store and its retained commands.
pub fn print_archive(file: &StoreFile) -> Result<String, FormError> {
    let body = file.print()?;
    Ok(format!("{}\n{body}", archive_header(body.as_bytes())))
}

/// Read an immutable export. A missing or partial last command is an error,
/// even when the remaining bytes would constitute a valid live store.
pub fn read_archive(bytes: &[u8]) -> Result<StoreFile, StoreFileError> {
    let end = bytes.iter().position(|&b| b == b'\n').ok_or_else(|| {
        file_error(
            Defect::MissingHeader,
            FileKind::Store,
            0,
            "missing archive header",
        )
    })?;
    let body = &bytes[end + 1..];
    if archive_header(body).as_bytes() != &bytes[..end] {
        return Err(file_error(
            Defect::BadDigest,
            FileKind::Store,
            0,
            "invalid archive header, version or content checksum",
        ));
    }
    let file = read_store_file(body)?;
    if file.tail != Tail::Clean {
        return Err(file_error(
            Defect::InvalidForm,
            FileKind::Store,
            bytes.len(),
            "an archive must end with a complete newline-terminated form",
        ));
    }
    Ok(file)
}

/// A whole sidecar log. Not validated; read it back with [`read_sidecar`].
pub fn print_sidecar(header: &LogHeader, commands: &[Command]) -> Result<String, FormError> {
    let mut out = print_log_header(header);
    for c in commands {
        out.push_str(&print_command(c)?);
    }
    Ok(out)
}

// ------------------------------------------------------------ form reader

/// The snapshot form as written, before its records are attached.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SnapshotLine {
    /// `:head`.
    pub head: String,
    /// `:seq`.
    pub seq: u64,
    /// `:records`: how many record lines precede it.
    pub records: u64,
    /// `:clock`.
    pub clock: ClockState,
    /// `:digest`.
    pub digest: String,
}

/// One top-level form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Form {
    /// The store file header.
    StoreHeader(StoreHeader),
    /// The sidecar header.
    LogHeader(LogHeader),
    /// A record.
    Record(Box<NodeRecord>),
    /// A snapshot.
    Snapshot(SnapshotLine),
    /// A command. Its event digests and its own digest have been checked;
    /// its place in the chain has not.
    Command(Command),
}

fn invalid(offset: usize, message: impl Into<String>) -> FormError {
    FormError::new(Defect::InvalidForm, offset, message)
}

fn start(cst: &Cst, id: CstId) -> usize {
    cst.node(id).span.byte_start
}

fn from_diagnostic(d: Diagnostic) -> FormError {
    let defect = match d.code {
        Code::SizeLimitExceeded | Code::DepthLimitExceeded => Defect::FormLimit,
        Code::DigestMismatch => Defect::BadDigest,
        _ => Defect::InvalidForm,
    };
    FormError::new(
        defect,
        d.span.map_or(0, |s| s.byte_start),
        format!("{}: {}", d.code, d.message),
    )
}

/// The keyword-keyed entries of a map node, by key name.
fn keyword_map(cst: &Cst, map: CstId) -> Result<BTreeMap<&str, CstId>, FormError> {
    if cst.kind(map) != NodeKind::Map {
        return Err(invalid(start(cst, map), "expected a map"));
    }
    let mut out = BTreeMap::new();
    for (k, v) in cst.map_entries(map) {
        let Some(name) = cst.keyword(k) else {
            return Err(invalid(start(cst, k), "expected a keyword key"));
        };
        out.insert(name, v);
    }
    Ok(out)
}

fn entry(cst: &Cst, map: CstId, m: &BTreeMap<&str, CstId>, key: &str) -> Result<CstId, FormError> {
    m.get(key)
        .copied()
        .ok_or_else(|| invalid(start(cst, map), format!("missing key `:{key}`")))
}

fn text_at(cst: &Cst, id: CstId, what: &str) -> Result<String, FormError> {
    match cst.string(id) {
        Some(s) if !s.is_empty() => Ok(s.to_string()),
        _ => Err(invalid(
            start(cst, id),
            format!("`{what}` must be a non-empty string"),
        )),
    }
}

fn hash_at(cst: &Cst, id: CstId, what: &str) -> Result<String, FormError> {
    match cst.string(id) {
        Some(s) if is_hex64(s) => Ok(s.to_string()),
        _ => Err(invalid(
            start(cst, id),
            format!("`{what}` must be 64 lowercase hex digits"),
        )),
    }
}

fn count_at(cst: &Cst, id: CstId, what: &str) -> Result<u64, FormError> {
    match cst.kind(id) {
        NodeKind::Integer(n) if *n >= 0 => Ok(*n as u64),
        _ => Err(invalid(
            start(cst, id),
            format!("`{what}` must be a non-negative integer"),
        )),
    }
}

/// The exact JSON value of a data subtree: admitted data with string keys
/// and no keywords.
fn json_at(cst: &Cst, root: CstId) -> Result<Value, FormError> {
    let end = cst.node(root).subtree_end;
    for i in root..end {
        let n = cst.node(i);
        if matches!(n.kind, NodeKind::Keyword(_)) {
            return Err(invalid(
                n.span.byte_start,
                "keys and values are exact JSON: a keyword is not allowed here",
            ));
        }
    }
    value_to_json(cst, root).map_err(|mut ds| from_diagnostic(ds.remove(0)))
}

fn arity(cst: &Cst, form: CstId, name: &str, args: usize) -> Result<(), FormError> {
    let got = cst.children(form).len() - 1;
    if got != args {
        return Err(invalid(
            start(cst, form),
            format!("`{name}` expects {args} argument(s), got {got}"),
        ));
    }
    Ok(())
}

fn read_pim(cst: &Cst, form: CstId) -> Result<Form, FormError> {
    arity(cst, form, PIM_FORM, 1)?;
    let map = cst.children(form)[1];
    let m = keyword_map(cst, map)?;
    let format_node = entry(cst, map, &m, "format")?;
    let format = cst.keyword(format_node).unwrap_or("");
    if format != STORE_FORMAT && format != LOG_FORMAT {
        return Err(FormError::new(
            Defect::UnknownFormat,
            start(cst, format_node),
            format!(
                "`:format` is `{}`; a store file is `:{STORE_FORMAT}` and a sidecar log `:{LOG_FORMAT}`",
                cst.source(format_node)
            ),
        ));
    }
    let version_node = entry(cst, map, &m, "version")?;
    if cst.kind(version_node) != NodeKind::Integer(STORE_VERSION) {
        return Err(FormError::new(
            Defect::UnsupportedVersion,
            start(cst, version_node),
            format!(
                "`:version` is `{}`; this reader supports version {STORE_VERSION}",
                cst.source(version_node)
            ),
        ));
    }
    if format == STORE_FORMAT {
        let id = text_at(cst, entry(cst, map, &m, "id")?, ":id")?;
        let log_node = entry(cst, map, &m, "log")?;
        let log = match cst.keyword(log_node) {
            Some("inline") => LogMode::Inline,
            Some("sidecar") => LogMode::Sidecar,
            _ => {
                return Err(invalid(
                    start(cst, log_node),
                    "`:log` must be `:inline` or `:sidecar`",
                ));
            }
        };
        Ok(Form::StoreHeader(StoreHeader { id, log }))
    } else {
        Ok(Form::LogHeader(LogHeader {
            store: text_at(cst, entry(cst, map, &m, "store")?, ":store")?,
            base: hash_at(cst, entry(cst, map, &m, "base")?, ":base")?,
            seq: count_at(cst, entry(cst, map, &m, "seq")?, ":seq")?,
        }))
    }
}

fn read_record(cst: &Cst, form: CstId) -> Result<Form, FormError> {
    arity(cst, form, RECORD_FORM, 1)?;
    let payload = cst.children(form)[1];
    let value = json_at(cst, payload)?;
    let record =
        NodeRecord::from_value(&value).map_err(|e| invalid(start(cst, payload), e.to_string()))?;
    Ok(Form::Record(Box::new(record)))
}

fn read_snapshot(cst: &Cst, form: CstId) -> Result<Form, FormError> {
    arity(cst, form, SNAPSHOT_FORM, 1)?;
    let map = cst.children(form)[1];
    let m = keyword_map(cst, map)?;
    let clock_node = entry(cst, map, &m, "clock")?;
    let clock: ClockState = serde_json::from_value(json_at(cst, clock_node)?)
        .map_err(|e| invalid(start(cst, clock_node), format!("malformed clock: {e}")))?;
    Ok(Form::Snapshot(SnapshotLine {
        head: hash_at(cst, entry(cst, map, &m, "head")?, ":head")?,
        seq: count_at(cst, entry(cst, map, &m, "seq")?, ":seq")?,
        records: count_at(cst, entry(cst, map, &m, "records")?, ":records")?,
        clock,
        digest: hash_at(cst, entry(cst, map, &m, "digest")?, ":digest")?,
    }))
}

/// A command and the digest written beside it.
fn read_command(cst: &Cst, form: CstId) -> Result<(Command, String), FormError> {
    let kids = cst.children(form);
    let Some(&map) = kids.get(1) else {
        return Err(invalid(
            start(cst, form),
            "`command` expects a `{:seq :parent :digest}` map and its events",
        ));
    };
    let m = keyword_map(cst, map)?;
    let seq = count_at(cst, entry(cst, map, &m, "seq")?, ":seq")?;
    let parent = hash_at(cst, entry(cst, map, &m, "parent")?, ":parent")?;
    let digest_node = entry(cst, map, &m, "digest")?;
    let digest = hash_at(cst, digest_node, ":digest")?;
    let mut events = Vec::with_capacity(kids.len() - 2);
    for &ev in &kids[2..] {
        if cst.head_symbol(ev) != Some(EVENT_FORM) {
            return Err(invalid(
                start(cst, ev),
                "a `command` holds `(event PAYLOAD {:digest D})` forms only",
            ));
        }
        events.push(read_event_form(cst, ev).map_err(from_diagnostic)?);
    }
    let command = Command {
        seq,
        parent,
        events,
    };
    if command.digest() != digest {
        return Err(FormError::new(
            Defect::BadDigest,
            start(cst, digest_node),
            "command digest does not match its parent, sequence number and events",
        ));
    }
    Ok((command, digest))
}

/// Read one line (without its newline) as one top-level form.
///
/// The line must hold exactly one form, within the reader limits, and be
/// byte for byte what the printer emits for it. Event and command digests
/// are checked here; a command's place in the chain, a snapshot's digest
/// and count, and where a form may appear are checked by the file readers.
pub fn read_form(bytes: &[u8]) -> Result<Form, FormError> {
    if bytes.len() > MAX_SIZE {
        return Err(FormError::new(
            Defect::FormLimit,
            0,
            format!(
                "the form is {} bytes; the limit for one form is {MAX_SIZE} bytes (16 MiB)",
                bytes.len()
            ),
        ));
    }
    let cst = crate::syntax::parse(bytes).map_err(from_diagnostic)?;
    let root = match cst.roots() {
        [one] => *one,
        [] => return Err(invalid(0, "the line holds no form")),
        [_, second, ..] => {
            return Err(invalid(
                start(&cst, *second),
                "the line holds more than one form",
            ));
        }
    };
    let (form, printed) = match cst.head_symbol(root) {
        Some(PIM_FORM) => {
            let form = read_pim(&cst, root)?;
            let printed = match &form {
                Form::StoreHeader(h) => render_store_header(h),
                Form::LogHeader(h) => render_log_header(h),
                _ => unreachable!("read_pim returns a header"),
            };
            (form, printed)
        }
        Some(RECORD_FORM) => {
            let form = read_record(&cst, root)?;
            let Form::Record(r) = &form else {
                unreachable!("read_record returns a record")
            };
            let printed = render_record(r)?;
            (form, printed)
        }
        Some(SNAPSHOT_FORM) => {
            let form = read_snapshot(&cst, root)?;
            let Form::Snapshot(s) = &form else {
                unreachable!("read_snapshot returns a snapshot")
            };
            let printed = render_snapshot_line(s)?;
            (form, printed)
        }
        Some(COMMAND_FORM) => {
            let (command, digest) = read_command(&cst, root)?;
            let printed = render_command(&command, &digest)?;
            (Form::Command(command), printed)
        }
        Some(other) => {
            return Err(FormError::new(
                Defect::UnknownForm,
                start(&cst, root),
                format!("unknown top-level form `{other}`"),
            ));
        }
        None => {
            return Err(invalid(
                start(&cst, root),
                format!(
                    "expected a top-level form, got a {}",
                    cst.kind(root).describe()
                ),
            ));
        }
    };
    if printed.as_bytes() != bytes {
        let at = printed
            .bytes()
            .zip(bytes.iter())
            .position(|(a, b)| a != *b)
            .unwrap_or_else(|| printed.len().min(bytes.len()));
        return Err(invalid(
            at,
            "the line is not in the printed form of its content",
        ));
    }
    Ok(form)
}

// ------------------------------------------------------------ file readers

/// What follows the last newline of a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tail {
    /// Nothing: the file ends with a newline.
    Clean,
    /// A final line without a newline that is not a complete, valid,
    /// chained command. It was never acknowledged and is not part of the
    /// content. A writer holding the lock truncates the file to `offset`;
    /// a reader ignores it.
    Torn {
        /// Where the torn line starts.
        offset: usize,
    },
    /// A final line without a newline that is a complete, valid command
    /// chaining from the head. It is committed and is part of the content.
    /// A writer adds the newline before it appends.
    Unterminated {
        /// Where the line starts.
        offset: usize,
    },
}

/// A read and validated store file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoreFile {
    /// The header.
    pub header: StoreHeader,
    /// The snapshot with its records, if the file was compressed.
    pub snapshot: Option<Snapshot>,
    /// The commands after the snapshot, in order.
    pub commands: Vec<Command>,
    /// What follows the last newline.
    pub tail: Tail,
}

impl StoreFile {
    /// The genesis head of this store.
    pub fn genesis(&self) -> String {
        genesis_head(&self.header.id)
    }

    /// Head after the file's last command.
    pub fn head(&self) -> String {
        match (self.commands.last(), &self.snapshot) {
            (Some(c), _) => c.digest(),
            (None, Some(s)) => s.head.clone(),
            (None, None) => self.genesis(),
        }
    }

    /// Number of the file's last command (0 if the store has none).
    pub fn seq(&self) -> u64 {
        match (self.commands.last(), &self.snapshot) {
            (Some(c), _) => c.seq,
            (None, Some(s)) => s.seq,
            (None, None) => 0,
        }
    }

    /// Print the file's content (see [`print_store_file`]). For a file
    /// with a [`Tail::Clean`] tail this is the file's bytes.
    pub fn print(&self) -> Result<String, FormError> {
        print_store_file(&self.header, self.snapshot.as_ref(), &self.commands)
    }
}

/// A read and validated sidecar log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SidecarFile {
    /// The header.
    pub header: LogHeader,
    /// The commands, in order.
    pub commands: Vec<Command>,
    /// What follows the last newline.
    pub tail: Tail,
}

impl SidecarFile {
    /// Head after the log's last command.
    pub fn head(&self) -> String {
        self.commands
            .last()
            .map_or_else(|| self.header.base.clone(), Command::digest)
    }

    /// Number of the log's last command.
    pub fn seq(&self) -> u64 {
        self.commands.last().map_or(self.header.seq, |c| c.seq)
    }

    /// Print the log's content (see [`print_sidecar`]).
    pub fn print(&self) -> Result<String, FormError> {
        print_sidecar(&self.header, &self.commands)
    }
}

/// The running end of a command chain.
struct Chain {
    head: String,
    seq: u64,
}

impl Chain {
    /// Check that `c` is the next command, and advance.
    fn accept(&mut self, c: &Command) -> Result<(), FormError> {
        if c.seq != self.seq + 1 {
            return Err(FormError::new(
                Defect::SequenceGap,
                0,
                format!(
                    "command has `:seq` {}; the next command is number {}",
                    c.seq,
                    self.seq + 1
                ),
            ));
        }
        if c.parent != self.head {
            return Err(FormError::new(
                Defect::BrokenChain,
                0,
                format!(
                    "command {} has `:parent` {}; the head it follows is {}",
                    c.seq, c.parent, self.head
                ),
            ));
        }
        self.head = c.digest();
        self.seq = c.seq;
        Ok(())
    }
}

/// Classify the bytes after the last newline, where a command may follow:
/// a complete, valid command that chains is committed and returned.
fn read_tail(tail: Option<(usize, &[u8])>, chain: &mut Chain) -> (Tail, Option<Command>) {
    let Some((offset, bytes)) = tail else {
        return (Tail::Clean, None);
    };
    match read_form(bytes) {
        Ok(Form::Command(c)) if chain.accept(&c).is_ok() => {
            (Tail::Unterminated { offset }, Some(c))
        }
        _ => (Tail::Torn { offset }, None),
    }
}

/// The first line of a file as its header form.
fn read_first<'a>(scanned: &Scanned<'a>, file: FileKind) -> Result<Form, StoreFileError> {
    let Some((offset, bytes)) = scanned.lines.first() else {
        return Err(file_error(
            Defect::MissingHeader,
            file,
            0,
            if scanned.tail.is_some() {
                "the file ends inside its header line"
            } else {
                "the file is empty; it must start with a `(pim {...})` header line"
            },
        ));
    };
    read_form(bytes).map_err(|e| e.in_file(file, *offset))
}

/// Read and validate a store file (`NAME.edn`).
///
/// Order: the header line; then record lines in ascending node id order;
/// then the snapshot that closes them (required if there is any record;
/// its count, clock and digest must agree); then commands, each chaining
/// from the one before, starting at the snapshot's head and number or at
/// the genesis head and 1. Any bytes after the last newline are classified
/// as a [`Tail`]. Everything else is refused; see [`Defect`].
pub fn read_store_file(bytes: &[u8]) -> Result<StoreFile, StoreFileError> {
    const FILE: FileKind = FileKind::Store;
    let scanned = scan_lines(bytes);
    let header = match read_first(&scanned, FILE)? {
        Form::StoreHeader(h) => h,
        Form::LogHeader(_) => {
            return Err(file_error(
                Defect::UnknownFormat,
                FILE,
                0,
                format!("this is a sidecar log (`:{LOG_FORMAT}`), not a store file"),
            ));
        }
        _ => {
            return Err(file_error(
                Defect::MissingHeader,
                FILE,
                0,
                "a store file starts with a `(pim {...})` header line",
            ));
        }
    };
    let mut chain = Chain {
        head: genesis_head(&header.id),
        seq: 0,
    };
    let mut records: Vec<NodeRecord> = Vec::new();
    let mut record_values: Vec<Value> = Vec::new();
    let mut snapshot: Option<Snapshot> = None;
    let mut commands: Vec<Command> = Vec::new();

    for (offset, bytes) in &scanned.lines[1..] {
        let offset = *offset;
        let refuse = |defect, message: &str| Err(file_error(defect, FILE, offset, message));
        match read_form(bytes).map_err(|e| e.in_file(FILE, offset))? {
            Form::StoreHeader(_) | Form::LogHeader(_) => {
                return refuse(Defect::DuplicateHeader, "a second header line");
            }
            Form::Record(r) => {
                if snapshot.is_some() || !commands.is_empty() {
                    return refuse(
                        Defect::MisplacedForm,
                        "a record after the snapshot or a command",
                    );
                }
                if records.last().is_some_and(|p| p.node.id >= r.node.id) {
                    return refuse(
                        Defect::InvalidForm,
                        "records are not in ascending node id order",
                    );
                }
                record_values.push(record_value(&r).map_err(|e| e.in_file(FILE, offset))?);
                records.push(*r);
            }
            Form::Snapshot(s) => {
                if snapshot.is_some() {
                    return refuse(Defect::MisplacedForm, "a second snapshot");
                }
                if !commands.is_empty() {
                    return refuse(
                        Defect::MisplacedForm,
                        "a snapshot after a command; the snapshot precedes every command",
                    );
                }
                if s.records != records.len() as u64 {
                    return Err(file_error(
                        Defect::SnapshotMismatch,
                        FILE,
                        offset,
                        format!(
                            "the snapshot counts {} record(s) but {} precede it",
                            s.records,
                            records.len()
                        ),
                    ));
                }
                if snapshot_digest(&record_values, &clock_value(&s.clock), &s.head, s.seq)
                    != s.digest
                {
                    return refuse(
                        Defect::BadDigest,
                        "snapshot digest does not match its records, clock, head and sequence number",
                    );
                }
                if s.seq == 0 && s.head != chain.head {
                    return refuse(
                        Defect::SnapshotMismatch,
                        "a snapshot at sequence number 0 must carry the genesis head",
                    );
                }
                let base = BaseState {
                    records: std::mem::take(&mut records),
                    clock: s.clock,
                };
                if let Err(e) = base.check() {
                    return Err(file_error(
                        Defect::SnapshotMismatch,
                        FILE,
                        offset,
                        e.to_string(),
                    ));
                }
                record_values = Vec::new();
                chain = Chain {
                    head: s.head.clone(),
                    seq: s.seq,
                };
                snapshot = Some(Snapshot {
                    head: s.head,
                    seq: s.seq,
                    base,
                });
            }
            Form::Command(c) => {
                if !records.is_empty() {
                    return refuse(
                        Defect::MisplacedForm,
                        "a command before the snapshot that closes the records",
                    );
                }
                chain.accept(&c).map_err(|e| e.in_file(FILE, offset))?;
                commands.push(c);
            }
        }
    }
    if !records.is_empty() {
        return Err(file_error(
            Defect::MissingSnapshot,
            FILE,
            scanned.tail.map_or(bytes.len(), |(o, _)| o),
            format!("{} record(s) are not closed by a snapshot", records.len()),
        ));
    }
    let (tail, last) = read_tail(scanned.tail, &mut chain);
    commands.extend(last);
    Ok(StoreFile {
        header,
        snapshot,
        commands,
        tail,
    })
}

/// Read and validate a sidecar log (`NAME-log.edn`) on its own: its header
/// line, then commands chaining from the header's `:base` and `:seq`.
/// Whether it belongs to a given store file is [`read_store`]'s check.
pub fn read_sidecar(bytes: &[u8]) -> Result<SidecarFile, StoreFileError> {
    const FILE: FileKind = FileKind::Sidecar;
    let scanned = scan_lines(bytes);
    let header = match read_first(&scanned, FILE)? {
        Form::LogHeader(h) => h,
        Form::StoreHeader(_) => {
            return Err(file_error(
                Defect::UnknownFormat,
                FILE,
                0,
                format!("this is a store file (`:{STORE_FORMAT}`), not a sidecar log"),
            ));
        }
        _ => {
            return Err(file_error(
                Defect::MissingHeader,
                FILE,
                0,
                "a sidecar log starts with a `(pim {...})` header line",
            ));
        }
    };
    let mut chain = Chain {
        head: header.base.clone(),
        seq: header.seq,
    };
    let mut commands = Vec::new();
    for (offset, bytes) in &scanned.lines[1..] {
        let offset = *offset;
        match read_form(bytes).map_err(|e| e.in_file(FILE, offset))? {
            Form::StoreHeader(_) | Form::LogHeader(_) => {
                return Err(file_error(
                    Defect::DuplicateHeader,
                    FILE,
                    offset,
                    "a second header line",
                ));
            }
            Form::Record(_) | Form::Snapshot(_) => {
                return Err(file_error(
                    Defect::MisplacedForm,
                    FILE,
                    offset,
                    "a sidecar log holds commands only",
                ));
            }
            Form::Command(c) => {
                chain.accept(&c).map_err(|e| e.in_file(FILE, offset))?;
                commands.push(c);
            }
        }
    }
    let (tail, last) = read_tail(scanned.tail, &mut chain);
    commands.extend(last);
    Ok(SidecarFile {
        header,
        commands,
        tail,
    })
}

/// How a sidecar relates to its store file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sidecar {
    /// There is no sidecar.
    Absent,
    /// The sidecar continues the store file: its commands follow the
    /// file's.
    Live(SidecarFile),
    /// The sidecar was already folded into the store file's snapshot (a
    /// compression was interrupted before it removed the sidecar): its
    /// commands are not part of the content. A writer removes it; a reader
    /// ignores it.
    Folded(SidecarFile),
}

/// A store: its file and, when one exists, its sidecar, validated
/// together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoreContent {
    /// The store file.
    pub file: StoreFile,
    /// The sidecar.
    pub sidecar: Sidecar,
}

impl StoreContent {
    /// The state the commands are folded onto: the snapshot's records and
    /// clock, or nothing.
    pub fn base(&self) -> BaseState {
        self.file
            .snapshot
            .as_ref()
            .map(|s| s.base.clone())
            .unwrap_or_default()
    }

    /// Every command after the snapshot, in order: the store file's, then
    /// a live sidecar's.
    pub fn commands(&self) -> impl Iterator<Item = &Command> {
        let live: &[Command] = match &self.sidecar {
            Sidecar::Live(s) => &s.commands,
            Sidecar::Absent | Sidecar::Folded(_) => &[],
        };
        self.file.commands.iter().chain(live)
    }

    /// Head after the last command.
    pub fn head(&self) -> String {
        match &self.sidecar {
            Sidecar::Live(s) => s.head(),
            Sidecar::Absent | Sidecar::Folded(_) => self.file.head(),
        }
    }

    /// Number of the last command.
    pub fn seq(&self) -> u64 {
        match &self.sidecar {
            Sidecar::Live(s) => s.seq(),
            Sidecar::Absent | Sidecar::Folded(_) => self.file.seq(),
        }
    }
}

/// Read and validate a store file with its sidecar, if one exists.
///
/// A sidecar that exists is always read, whatever the header's `:log`
/// says. It must name this store, and continue from the store file's head
/// and sequence number ([`Sidecar::Live`]); or its last command must be
/// the one the store file's snapshot records as its head, which means the
/// sidecar was already folded ([`Sidecar::Folded`]).
pub fn read_store(store: &[u8], sidecar: Option<&[u8]>) -> Result<StoreContent, StoreFileError> {
    let file = read_store_file(store)?;
    let Some(sidecar) = sidecar else {
        return Ok(StoreContent {
            file,
            sidecar: Sidecar::Absent,
        });
    };
    let log = read_sidecar(sidecar)?;
    if log.header.store != file.header.id {
        return Err(file_error(
            Defect::SidecarStore,
            FileKind::Sidecar,
            0,
            format!(
                "the sidecar belongs to store {}; this store is {}",
                log.header.store, file.header.id
            ),
        ));
    }
    let sidecar = if log.header.base == file.head() && log.header.seq == file.seq() {
        Sidecar::Live(log)
    } else if !log.commands.is_empty()
        && file
            .snapshot
            .as_ref()
            .is_some_and(|s| s.head == log.head() && s.seq == log.seq())
    {
        Sidecar::Folded(log)
    } else {
        return Err(file_error(
            Defect::SidecarBase,
            FileKind::Sidecar,
            0,
            format!(
                "the sidecar continues from command {} ({}); the store file is at command {} ({})",
                log.header.seq,
                log.header.base,
                file.seq(),
                file.head()
            ),
        ));
    };
    Ok(StoreContent { file, sidecar })
}

/// If `bytes` starts with a store file or sidecar header line, its
/// `:format`. Lets the document reader refuse such a file by its format
/// instead of misreading it as a document.
pub fn sniff_format(bytes: &[u8]) -> Option<&'static str> {
    // A header line is short; do not parse an arbitrary first line.
    const LIMIT: usize = 4096;
    let end = bytes.iter().take(LIMIT).position(|b| *b == b'\n')?;
    match read_form(&bytes[..end]) {
        Ok(Form::StoreHeader(_)) => Some(STORE_FORMAT),
        Ok(Form::LogHeader(_)) => Some(LOG_FORMAT),
        _ => None,
    }
}
