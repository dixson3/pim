//! Diagnostics (contracts.md §D): one closed code set, exact 1-based
//! positions (columns count Unicode scalar values) and a deterministic order.
//!
//! The syntax and envelope layers stop at their first error. Profile,
//! vocabulary, app and resolution diagnostics are collected and sorted with
//! [`sort_diagnostics`] by (`byte_start`, `code`, `alias`).

use std::fmt;

use serde_json::{Map, Value, json};

/// A position in the source: byte offset plus 1-based line and column.
/// Columns count Unicode scalar values, not bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Pos {
    /// Byte offset from the start of the input.
    pub byte: usize,
    /// 1-based line (lines are separated by `\n`).
    pub line: usize,
    /// 1-based column in Unicode scalar values.
    pub column: usize,
}

impl Pos {
    /// The first position of any input.
    pub const START: Pos = Pos {
        byte: 0,
        line: 1,
        column: 1,
    };

    /// Compute the position of byte offset `byte` in `text` by scanning.
    /// `byte` must lie on a char boundary of `text` (or equal its length).
    pub fn of(text: &str, byte: usize) -> Pos {
        let prefix = &text[..byte];
        let line = prefix.bytes().filter(|b| *b == b'\n').count() + 1;
        let line_start = prefix.rfind('\n').map_or(0, |i| i + 1);
        let column = prefix[line_start..].chars().count() + 1;
        Pos { byte, line, column }
    }
}

/// A source range. `byte_end`, `end_line` and `end_column` are exclusive:
/// they give the position just past the last character.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Span {
    /// First byte.
    pub byte_start: usize,
    /// One past the last byte.
    pub byte_end: usize,
    /// 1-based line of the first character.
    pub line: usize,
    /// 1-based column (Unicode scalars) of the first character.
    pub column: usize,
    /// 1-based line of the position just past the last character.
    pub end_line: usize,
    /// 1-based column of the position just past the last character.
    pub end_column: usize,
}

impl Span {
    /// The span from `start` (inclusive) to `end` (exclusive).
    pub fn new(start: Pos, end: Pos) -> Span {
        Span {
            byte_start: start.byte,
            byte_end: end.byte,
            line: start.line,
            column: start.column,
            end_line: end.line,
            end_column: end.column,
        }
    }

    /// Start position.
    pub fn start(&self) -> Pos {
        Pos {
            byte: self.byte_start,
            line: self.line,
            column: self.column,
        }
    }

    /// End position (exclusive).
    pub fn end(&self) -> Pos {
        Pos {
            byte: self.byte_end,
            line: self.end_line,
            column: self.end_column,
        }
    }

    /// The smallest span covering `self` and `other`.
    pub fn join(self, other: Span) -> Span {
        let start = if other.byte_start < self.byte_start {
            other.start()
        } else {
            self.start()
        };
        let end = if other.byte_end > self.byte_end {
            other.end()
        } else {
            self.end()
        };
        Span::new(start, end)
    }

    /// `(line, column)` of the start, the form fixture-matrix.md uses.
    pub fn line_col(&self) -> (usize, usize) {
        (self.line, self.column)
    }

    fn to_json(self) -> Value {
        json!({
            "byte_start": self.byte_start,
            "byte_end": self.byte_end,
            "line": self.line,
            "column": self.column,
            "end_line": self.end_line,
            "end_column": self.end_column,
        })
    }
}

macro_rules! codes {
    ($($(#[$m:meta])* $v:ident => $s:literal,)*) => {
        /// The closed v1 diagnostic code set (contracts.md §D). New codes need
        /// a contract update.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Code {
            $($(#[$m])* $v,)*
        }

        impl Code {
            /// Every code, in contract order.
            pub const ALL: &'static [Code] = &[$(Code::$v,)*];

            /// The wire spelling (`snake_case`).
            pub fn as_str(self) -> &'static str {
                match self {
                    $(Code::$v => $s,)*
                }
            }
        }
    };
}

codes! {
    // Syntax.
    /// Not UTF-8, or a byte-order mark.
    InvalidEncoding => "invalid_encoding",
    /// Input larger than 16 MiB.
    SizeLimitExceeded => "size_limit_exceeded",
    /// Nesting deeper than 128.
    DepthLimitExceeded => "depth_limit_exceeded",
    /// A token outside the PIM EDN profile (C1.4).
    InvalidToken => "invalid_token",
    /// A string escape outside `\t \r \n \\ \" \uXXXX`, or a lone surrogate.
    InvalidEscape => "invalid_escape",
    /// A malformed number.
    InvalidNumber => "invalid_number",
    /// An unsuffixed integer outside i64.
    IntegerOutOfRange => "integer_out_of_range",
    /// A float that overflows f64.
    FloatOutOfRange => "float_out_of_range",
    /// A missing or mismatched closing delimiter.
    UnbalancedDelimiter => "unbalanced_delimiter",
    /// A map with an odd number of forms.
    OddMapEntries => "odd_map_entries",
    /// Two equal keys in one map.
    DuplicateMapKey => "duplicate_map_key",
    /// Two equal elements in one set.
    DuplicateSetElement => "duplicate_set_element",
    // Profile.
    /// Valid EDN with no exact JSON mapping (C1.3).
    UnsupportedConstruct => "unsupported_construct",
    /// A symbol in data position (C1.6).
    SymbolInValue => "symbol_in_value",
    /// Two keys that map to the same JSON key (C1.7).
    DuplicatePropertyKey => "duplicate_property_key",
    /// A loader-owned property or label (C3.7).
    ReservedProperty => "reserved_property",
    // Envelope.
    /// The top-level form is not `(pim HEADER ...)`.
    NotPimDocument => "not_pim_document",
    /// A second top-level form.
    ExtraTopLevelForm => "extra_top_level_form",
    /// A required header key is absent.
    MissingHeaderKey => "missing_header_key",
    /// A header key outside the closed set.
    UnknownHeaderKey => "unknown_header_key",
    /// `:format` is not `:pim/document`.
    UnknownFormat => "unknown_format",
    /// `:version` is not 1.
    UnsupportedVersion => "unsupported_version",
    /// `:role` is not a known role.
    UnknownRole => "unknown_role",
    /// Path loading of a file that is not `.edn` / `.pim`.
    UnsupportedExtension => "unsupported_extension",
    /// The operation does not accept this role.
    RoleMismatch => "role_mismatch",
    // Vocabulary / resolution.
    /// The head symbol is not in the vocabulary.
    UnknownForm => "unknown_form",
    /// A known BPMN construct outside the process profile (C12).
    UnsupportedBpmnConstruct => "unsupported_bpmn_construct",
    /// A form outside its permitted parent.
    FormNotAllowedHere => "form_not_allowed_here",
    /// Wrong argument count.
    BadArity => "bad_arity",
    /// Wrong argument type.
    BadArgument => "bad_argument",
    /// An alias outside `^[A-Za-z][A-Za-z0-9_.-]{0,63}$`.
    InvalidAlias => "invalid_alias",
    /// An alias declared twice in one scope (or shadowing an outer one).
    DuplicateAlias => "duplicate_alias",
    /// An exact duplicate label or ref declaration.
    DuplicateDeclaration => "duplicate_declaration",
    /// A reference that names no declaration.
    UnresolvedReference => "unresolved_reference",
    /// Two live entities share an alias (runtime fold, C4.3).
    AmbiguousAlias => "ambiguous_alias",
    /// More than one namespace in a v1 definition.
    MultiNamespaceUnsupported => "multi_namespace_unsupported",
    /// Process profile validation (P6).
    InvalidProcess => "invalid_process",
    // App.
    /// The namespace header has no `:app`.
    AppRequired => "app_required",
    /// No catalog entry has that name (and hash).
    AppUnresolved => "app_unresolved",
    /// Several catalog entries share the name and no hash is pinned.
    AppAmbiguous => "app_ambiguous",
    /// The pinned hash differs from every catalog entry of that name.
    AppHashMismatch => "app_hash_mismatch",
    /// `:app_hash` is not 64 hex digits.
    InvalidAppHash => "invalid_app_hash",
    /// The app is named by a path or URL.
    AppLocatorUnsupported => "app_locator_unsupported",
    /// An alias table target is not declared by the app.
    VocabularyMismatch => "vocabulary_mismatch",
    /// Two vocabulary categories claim one form name.
    FormNameCollision => "form_name_collision",
    /// The app declares the reserved label set `pim-alias`.
    ReservedLabelSet => "reserved_label_set",
    // Core passthrough (P2).
    /// An AppSpec rule violation reported by `Store::apply`.
    AppspecViolation => "appspec_violation",
    /// A blocking cycle reported by `Store::apply`.
    Conflict => "conflict",
    // Runtime (P3+).
    /// `instantiate` into a non-empty destination.
    DestinationNotEmpty => "destination_not_empty",
    /// `update` across definition lineages.
    LineageMismatch => "lineage_mismatch",
    /// Stale `expected_frontier`.
    RevisionConflict => "revision_conflict",
    /// Document lock timeout.
    LockUnavailable => "lock_unavailable",
    /// Source changed since it was read.
    StaleDocument => "stale_document",
    /// A process definition changed under an in-flight run (P6): a run
    /// never adopts a new definition, and `update` may not change a process
    /// while one of its runs is running.
    ProcessDefinitionChanged => "process_definition_changed",
    /// `update` would remove a declaration.
    StructuralRemovalUnsupported => "structural_removal_unsupported",
    /// Edge payload edits need #28.
    EdgePayloadUpdateUnsupported => "edge_payload_update_unsupported",
    // Restore (P4).
    /// Truncated instance document.
    PartialDocument => "partial_document",
    /// Unknown or malformed event field.
    UnknownEventField => "unknown_event_field",
    /// Event namespace differs from its journal section.
    NamespaceMismatch => "namespace_mismatch",
    /// Stamps not strictly increasing.
    InvalidEventOrder => "invalid_event_order",
    /// A digest does not match.
    DigestMismatch => "digest_mismatch",
    /// A recorded content id does not match its recomputation.
    IdentityMismatch => "identity_mismatch",
    /// The instance lacks its app closure.
    IncompleteClosure => "incomplete_closure",
    /// Same stamp, different content in the destination.
    RestoreConflict => "restore_conflict",
    /// A value with no EDN representation (u64 above i64::MAX).
    NonrepresentableValue => "nonrepresentable_value",
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Diagnostic severity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Severity {
    /// Refuses the document or operation.
    Error,
    /// Informational; does not refuse.
    Warning,
}

impl Severity {
    /// Wire spelling.
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
        }
    }
}

/// A secondary location (for example the first declaration of a duplicate
/// alias).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Related {
    /// Where.
    pub span: Span,
    /// Why it is relevant.
    pub message: String,
}

/// One diagnostic (contracts.md §D library type).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    /// Closed code.
    pub code: Code,
    /// AppSpec or profile rule id, when one applies.
    pub rule: Option<String>,
    /// Severity.
    pub severity: Severity,
    /// Source name, when the caller supplied one.
    pub file: Option<String>,
    /// Anchor. `None` for file-level diagnostics.
    pub span: Option<Span>,
    /// The alias concerned, if any.
    pub alias: Option<String>,
    /// The form (head symbol) concerned, if any.
    pub form: Option<String>,
    /// Human-readable message; deterministic for identical input.
    pub message: String,
    /// Secondary locations.
    pub related: Vec<Related>,
}

impl Diagnostic {
    /// An error diagnostic.
    pub fn error(code: Code, span: Option<Span>, message: impl Into<String>) -> Diagnostic {
        Diagnostic {
            code,
            rule: None,
            severity: Severity::Error,
            file: None,
            span,
            alias: None,
            form: None,
            message: message.into(),
            related: Vec::new(),
        }
    }

    /// An error anchored at `span`.
    pub fn at(code: Code, span: Span, message: impl Into<String>) -> Diagnostic {
        Diagnostic::error(code, Some(span), message)
    }

    /// Set `alias`.
    pub fn with_alias(mut self, alias: impl Into<String>) -> Diagnostic {
        self.alias = Some(alias.into());
        self
    }

    /// Set `form`.
    pub fn with_form(mut self, form: impl Into<String>) -> Diagnostic {
        self.form = Some(form.into());
        self
    }

    /// Set `rule`.
    pub fn with_rule(mut self, rule: impl Into<String>) -> Diagnostic {
        self.rule = Some(rule.into());
        self
    }

    /// Add a related location.
    pub fn with_related(mut self, span: Span, message: impl Into<String>) -> Diagnostic {
        self.related.push(Related {
            span,
            message: message.into(),
        });
        self
    }

    /// Set `file`.
    pub fn with_file(mut self, file: impl Into<String>) -> Diagnostic {
        self.file = Some(file.into());
        self
    }

    /// `(line, column)` of the anchor, if any.
    pub fn line_col(&self) -> Option<(usize, usize)> {
        self.span.map(|s| s.line_col())
    }

    /// JSON rendering for API envelopes (`details.diagnostics`, P3).
    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("code".into(), json!(self.code.as_str()));
        m.insert("severity".into(), json!(self.severity.as_str()));
        m.insert("message".into(), json!(self.message));
        if let Some(r) = &self.rule {
            m.insert("rule".into(), json!(r));
        }
        if let Some(f) = &self.file {
            m.insert("file".into(), json!(f));
        }
        m.insert(
            "span".into(),
            self.span.map_or(Value::Null, |s| s.to_json()),
        );
        if let Some(a) = &self.alias {
            m.insert("alias".into(), json!(a));
        }
        if let Some(f) = &self.form {
            m.insert("form".into(), json!(f));
        }
        let related: Vec<Value> = self
            .related
            .iter()
            .map(|r| json!({"span": r.span.to_json(), "message": r.message}))
            .collect();
        m.insert("related".into(), Value::Array(related));
        Value::Object(m)
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(file) = &self.file {
            write!(f, "{file}:")?;
        }
        if let Some(s) = &self.span {
            write!(f, "{}:{}: ", s.line, s.column)?;
        }
        write!(f, "{}: {}", self.code, self.message)
    }
}

/// Sort collected diagnostics by (`byte_start`, `code`, `alias`), then by
/// message for full determinism. File-level diagnostics (no span) sort first.
pub fn sort_diagnostics(diags: &mut [Diagnostic]) {
    diags.sort_by(|a, b| {
        let ka = (a.span.map(|s| s.byte_start), a.code.as_str(), &a.alias);
        let kb = (b.span.map(|s| s.byte_start), b.code.as_str(), &b.alias);
        ka.cmp(&kb).then_with(|| a.message.cmp(&b.message))
    });
}

/// Set `file` on every diagnostic.
pub fn set_file(diags: &mut [Diagnostic], file: &str) {
    for d in diags {
        d.file = Some(file.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_unique_snake_case() {
        let mut seen = std::collections::BTreeSet::new();
        for c in Code::ALL {
            assert!(seen.insert(c.as_str()), "duplicate {c}");
            assert!(
                c.as_str()
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b == b'_')
            );
        }
    }

    #[test]
    fn pos_of_counts_scalars() {
        let t = "ab\né€x";
        let p = Pos::of(t, t.find('x').unwrap());
        assert_eq!((p.line, p.column), (2, 3));
    }
}
