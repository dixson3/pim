//! Document envelope (ADR 0014):
//! `(pim {:format :pim/document :version 1 :role ROLE [:id S] [:doc S]} BODY...)`.
//!
//! The header is closed. Envelope errors stop at the first one, checked in
//! this order: top-level shape, extra top-level form, header shape, unknown
//! keys (document order), missing keys (`:format`, `:version`, `:role`), then
//! the values of `:format`, `:version`, `:role`, `:id` and `:doc`.
//!
//! The extension never selects semantics: [`check_extension`] only gates
//! path-based loading (`.edn` / `.pim`), and the string APIs take none.

use std::path::Path;

use crate::diag::{Code, Diagnostic};
use crate::syntax::{Cst, CstId, NodeKind, Scan};

/// The only `:format` value.
pub const FORMAT: &str = "pim/document";
/// The only `:version` value.
pub const VERSION: i64 = 1;
/// Extensions accepted by path-based loading.
pub const EXTENSIONS: &[&str] = &["edn", "pim"];

/// Document role (C5.1). Never inferred.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    /// Reusable authored intent (`namespace` body).
    Definition,
    /// An AppSpec authored in EDN (P5).
    AppDefinition,
    /// A machine-written runtime journal export (P3/P4).
    Instance,
}

impl Role {
    /// Keyword name (without `:`).
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Definition => "definition",
            Role::AppDefinition => "app-definition",
            Role::Instance => "instance",
        }
    }

    fn parse(s: &str) -> Option<Role> {
        match s {
            "definition" => Some(Role::Definition),
            "app-definition" => Some(Role::AppDefinition),
            "instance" => Some(Role::Instance),
            _ => None,
        }
    }
}

/// A checked envelope.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Envelope {
    /// The `(pim ...)` list.
    pub pim: CstId,
    /// The header map.
    pub header: CstId,
    /// The role.
    pub role: Role,
    /// The `:role` value node (anchor of `role_mismatch`).
    pub role_node: CstId,
    /// Header `:id`.
    pub id: Option<String>,
    /// Header `:doc`.
    pub doc: Option<String>,
    /// Body forms after the header, in order.
    pub body: Vec<CstId>,
}

const HEADER_KEYS: &[&str] = &["format", "version", "role", "id", "doc"];
const REQUIRED_KEYS: &[&str] = &["format", "version", "role"];

/// Check the envelope of a parsed document.
pub fn read_envelope(cst: &Cst) -> Result<Envelope, Diagnostic> {
    let shape = Scan {
        roots: cst.roots().len(),
        first: cst.roots().first().map(|r| cst.node(*r).span),
        second: cst.roots().get(1).map(|r| cst.node(*r).span),
        first_is_pim: cst
            .roots()
            .first()
            .is_some_and(|r| cst.head_symbol(*r) == Some("pim")),
    };
    check_shape(&shape)?;
    let root = cst.roots()[0];
    let not_pim = |id: CstId| {
        Diagnostic::at(
            Code::NotPimDocument,
            cst.node(id).span,
            "top-level form is not `(pim HEADER ...)`",
        )
    };
    let items = cst.children(root);
    let Some(&header) = items.get(1) else {
        return Err(Diagnostic::at(
            Code::MissingHeaderKey,
            cst.node(root).open,
            "`(pim ...)` has no header map",
        ));
    };
    if cst.node(header).kind != NodeKind::Map {
        return Err(not_pim(header));
    }
    let entries = cst.map_entries(header);
    for (k, _) in &entries {
        let known = cst.keyword(*k).is_some_and(|s| HEADER_KEYS.contains(&s));
        if !known {
            return Err(Diagnostic::at(
                Code::UnknownHeaderKey,
                cst.node(*k).span,
                format!("unknown header key `{}`", cst.source(*k)),
            ));
        }
    }
    let get = |key: &str| {
        entries
            .iter()
            .find(|(k, _)| cst.keyword(*k) == Some(key))
            .map(|(_, v)| *v)
    };
    for key in REQUIRED_KEYS {
        if get(key).is_none() {
            return Err(Diagnostic::at(
                Code::MissingHeaderKey,
                cst.node(header).span,
                format!("missing header key `:{key}`"),
            ));
        }
    }
    let (format, version, role_node) = match (get("format"), get("version"), get("role")) {
        (Some(f), Some(v), Some(r)) => (f, v, r),
        _ => unreachable!("required keys checked above"),
    };
    if cst.keyword(format) != Some(FORMAT) {
        return Err(Diagnostic::at(
            Code::UnknownFormat,
            cst.node(format).span,
            format!("unknown format `{}`", cst.source(format)),
        ));
    }
    if cst.node(version).kind != NodeKind::Integer(VERSION) {
        return Err(Diagnostic::at(
            Code::UnsupportedVersion,
            cst.node(version).span,
            format!("unsupported version `{}`", cst.source(version)),
        ));
    }
    let Some(role) = cst.keyword(role_node).and_then(Role::parse) else {
        return Err(Diagnostic::at(
            Code::UnknownRole,
            cst.node(role_node).span,
            format!("unknown role `{}`", cst.source(role_node)),
        ));
    };
    let string_value = |key: &str| -> Result<Option<String>, Diagnostic> {
        match get(key) {
            None => Ok(None),
            Some(v) => cst.string(v).map(|s| Some(s.to_string())).ok_or_else(|| {
                Diagnostic::at(
                    Code::BadArgument,
                    cst.node(v).span,
                    format!("header `:{key}` must be a string"),
                )
                .with_form("pim")
            }),
        }
    };
    let id = string_value("id")?;
    let doc = string_value("doc")?;
    Ok(Envelope {
        pim: root,
        header,
        role,
        role_node,
        id,
        doc,
        body: items[2..].to_vec(),
    })
}

/// The top-level shape checks of the envelope, decidable from a
/// [`crate::syntax::scan`] alone (no tree needed): exactly one top-level form,
/// and it is `(pim ...)`. Same diagnostics as [`read_envelope`].
pub fn check_shape(scan: &Scan) -> Result<(), Diagnostic> {
    let Some(first) = scan.first else {
        return Err(Diagnostic::error(
            Code::NotPimDocument,
            None,
            "document has no top-level form; expected `(pim HEADER ...)`",
        ));
    };
    if !scan.first_is_pim {
        return Err(Diagnostic::at(
            Code::NotPimDocument,
            first,
            "top-level form is not `(pim HEADER ...)`",
        ));
    }
    if let Some(extra) = scan.second {
        return Err(Diagnostic::at(
            Code::ExtraTopLevelForm,
            extra,
            "a document holds exactly one `(pim ...)` form",
        ));
    }
    Ok(())
}

/// Refuse an EDN store file or sidecar log (ADR 0021) by its format. Those
/// files are a sequence of top-level forms that begins with a `(pim ...)`
/// header, so without this check a store file would be reported as a
/// document with an extra top-level form, or as too large. The diagnostic
/// is the envelope's own `unknown_format`, anchored at the `:format` value.
/// Anything else passes through unchanged.
pub fn refuse_store_file(bytes: &[u8]) -> Result<(), Diagnostic> {
    let Some(format) = crate::store_file::sniff_format(bytes) else {
        return Ok(());
    };
    let kind = if format == crate::store_file::STORE_FORMAT {
        "an EDN store file"
    } else {
        "an EDN store sidecar log"
    };
    let message = format!("unknown format `:{format}`: this is {kind}, not a PIM document");
    // The header line was just read by `sniff_format`; find the value span.
    let end = bytes
        .iter()
        .position(|b| *b == b'\n')
        .unwrap_or(bytes.len());
    let span = crate::syntax::parse(&bytes[..end]).ok().and_then(|cst| {
        let header = *cst.children(*cst.roots().first()?).get(1)?;
        cst.map_entries(header)
            .into_iter()
            .find(|(k, _)| cst.keyword(*k) == Some("format"))
            .map(|(_, v)| cst.node(v).span)
    });
    Err(Diagnostic::error(Code::UnknownFormat, span, message))
}

/// Require a role (C5.3): anything else is `role_mismatch` at the `:role`
/// value.
pub fn require_role(cst: &Cst, env: &Envelope, role: Role) -> Result<(), Diagnostic> {
    if env.role == role {
        return Ok(());
    }
    Err(Diagnostic::at(
        Code::RoleMismatch,
        cst.node(env.role_node).span,
        format!(
            "role `:{}` is not accepted here; expected `:{}`",
            env.role.as_str(),
            role.as_str()
        ),
    ))
}

/// Path-based loading accepts only `.edn` and `.pim` (C13). A file-level
/// diagnostic: no span.
pub fn check_extension(path: &Path) -> Result<(), Diagnostic> {
    let ext = path.extension().and_then(|e| e.to_str());
    if ext.is_some_and(|e| EXTENSIONS.contains(&e)) {
        return Ok(());
    }
    Err(Diagnostic::error(
        Code::UnsupportedExtension,
        None,
        format!(
            "path loading accepts only .edn and .pim files, not {}",
            ext.map_or("a file without an extension".to_string(), |e| format!(
                ".{e}"
            ))
        ),
    )
    .with_file(path.display().to_string()))
}

/// Error of [`read_document_path`].
#[derive(Debug)]
pub enum PathError {
    /// The path was refused (for example `unsupported_extension`).
    Diagnostic(Diagnostic),
    /// The file could not be read.
    Io(std::io::Error),
}

/// Read a document file named by the caller, after [`check_extension`].
/// This is the only file access in the crate; paths or URLs named *inside*
/// documents are never read.
pub fn read_document_path(path: &Path) -> Result<Vec<u8>, PathError> {
    check_extension(path).map_err(PathError::Diagnostic)?;
    std::fs::read(path).map_err(PathError::Io)
}
