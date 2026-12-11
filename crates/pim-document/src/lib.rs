//! pim-document — the PIM EDN document language: reader, lossless source
//! model and declaration compiler (docs/plans/edn-native-pim, phase P1).
//!
//! Four layers, kept separate (ADR 0014):
//!
//! 1. [`syntax`]: an own iterative reader producing a lossless CST with
//!    spans and trivia ([`syntax::Cst`]). `print(parse(x)) == x`.
//! 2. [`envelope`] + [`profile`]: the `(pim HEADER ...)` envelope and the EDN
//!    subset admitted as data, mapped to JSON values.
//! 3. [`vocab`] + [`resolve`]: app resolution against a caller-supplied
//!    catalog, the form vocabulary and alias resolution, giving the resolved
//!    graph input ([`resolve::Definition`]).
//! 4. [`lower`]: the canonical mutation plan ([`lower::Plan`]) plus the
//!    semantic form and hash. Runtime ids appear only at apply time (P2).
//!
//! [`store_file`] is a separate format, not a document: the files of an
//! `edn:PATH` store (ADR 0021), one form per line. A document reader given
//! such a file refuses it by its format.
//!
//! [`format`] prints a resolved definition back as canonical declarations
//! (C8.6, explicit `pim doc format` only).
//!
//! Definitions bound to the `process` app are also checked against the C12
//! profile ([`process`], P6) before they compile.
//!
//! Reading never evaluates anything, resolves a reference, registers a tag
//! handler or reads a path or URL named in a document (C1.11). Nothing in
//! this crate applies mutations to a store.
//!
//! Depth accounting: only open collections count toward the 128-level limit
//! (C1.10). Pending `#_` / tag prefixes have their own bound
//! ([`syntax::MAX_PREFIXES`], an implementation choice), so prefix chains
//! cannot grow without limit.

// `Diagnostic` is the §D contract type (code, rule, file, span, alias, form,
// message, related). It travels only on the error path, where its size is
// irrelevant, and boxing it would change the public contract shape.
#![allow(clippy::result_large_err)]

pub mod appdef;
pub mod bundled;
pub mod diag;
pub mod edit;
pub mod envelope;
pub mod file_dsn;
pub mod format;
pub mod instance;
pub mod lower;
pub mod process;
pub mod profile;
pub mod resolve;
pub mod store_file;
pub mod syntax;
pub mod vocab;

pub use appdef::{
    CompiledApp, DeclSpan, compile_app_definition, export_app_definition, export_app_toml,
    locate_declaration, spec_to_toml,
};
pub use bundled::{BundledApp, bundled_app, bundled_apps, config_app, shipped_app};
pub use diag::{Code, Diagnostic, Pos, Related, Severity, Span, sort_diagnostics};
pub use edit::{EditOp, EditOutcome, edit_definition};
pub use envelope::{Envelope, Role, check_extension, read_document_path, read_envelope};
pub use file_dsn::{FileDsnError, format_file_dsn, parse_file_dsn};
pub use format::{format_definition, print_definition};
pub use instance::{
    DefinitionRecord, InstanceDoc, InstanceHeader, Section, print_instance, read_instance,
    render_instance,
};
pub use lower::{
    Plan, PlanStep, StepKind, mount_digest, mount_label, mount_plan, mounted_alias,
    parse_mount_label, semantic_form, semantic_hash, source_hash,
};
pub use resolve::{Definition, EdgeDecl, NodeDecl, RefDecl};
pub use syntax::{Cst, CstId, EdnValue, parse, parse_str};
pub use vocab::{AppCatalog, AppDocument, CatalogError, ResolvedApp, app_hash};

/// A compiled `:definition` document.
#[derive(Clone, Debug)]
pub struct Compiled {
    /// The lossless source tree.
    pub cst: Cst,
    /// The checked envelope.
    pub envelope: Envelope,
    /// The resolved graph input.
    pub definition: Definition,
    /// The semantic form (ADR 0015).
    pub semantic: serde_json::Value,
    /// sha256 hex of `canonical_json(semantic)`.
    pub semantic_hash: String,
    /// sha256 hex of the source bytes.
    pub source_hash: String,
}

impl Compiled {
    /// The canonical mutation plan with `by = actor`.
    pub fn plan(&self, actor: &str) -> Plan {
        lower::plan(&self.definition, actor)
    }
}

/// Syntax check without a tree, then the top-level shape, then the full
/// CST. Input whose top level is not a single `(pim ...)` form is refused
/// with the same first diagnostic as before, without building a tree. An
/// EDN store file or sidecar log (ADR 0021) is refused first, by its
/// format (`unknown_format`).
fn read_document(bytes: &[u8]) -> Result<(Cst, Envelope), Diagnostic> {
    envelope::refuse_store_file(bytes)?;
    let shape = syntax::scan(bytes)?;
    envelope::check_shape(&shape)?;
    let cst = parse(bytes)?;
    let env = read_envelope(&cst)?;
    Ok((cst, env))
}

/// Compile a `:definition` document: syntax → envelope → role → app
/// resolution → vocabulary → declarations → resolution → semantic form.
/// Syntax and envelope stop at the first error; later layers return every
/// diagnostic, sorted.
pub fn compile_definition(bytes: &[u8], catalog: &AppCatalog) -> Result<Compiled, Vec<Diagnostic>> {
    let (cst, env) = read_document(bytes).map_err(|d| vec![d])?;
    envelope::require_role(&cst, &env, Role::Definition).map_err(|d| vec![d])?;
    let definition = resolve::resolve_definition(&cst, &env, catalog)?;
    let semantic = semantic_form(&definition);
    let semantic_hash = semantic_hash(&definition);
    Ok(Compiled {
        cst,
        envelope: env,
        definition,
        semantic,
        semantic_hash,
        source_hash: source_hash(bytes),
    })
}

/// Validate a document of any role. A `:definition` is fully compiled and
/// an `:app-definition` fully compiled to its AppSpec (P5); an empty result
/// means valid.
///
/// **Layering:** for an `:app-definition` this checks the document and the
/// AppSpec **structure** only (`AppSpec::from_toml`). Front-end checks
/// (builtin ids, generic-verb collisions, builtin `defaults`) belong to the
/// front end that owns the builtin registry: `pim_app::document::validate`
/// (used by `pim doc validate`) runs both.
///
/// The **body** of an `:instance` (P3) is not checked here (it needs the
/// runtime: `pim_app::document::validate` runs the C11.3 checks): only
/// syntax and envelope are, and the result is one [`Severity::Warning`]
/// diagnostic (`role_mismatch`, anchored at the `:role` value) saying so,
/// never an empty "valid" result. Errors always have [`Severity::Error`].
pub fn validate(bytes: &[u8], catalog: &AppCatalog) -> Vec<Diagnostic> {
    let (cst, env) = match read_document(bytes) {
        Ok(x) => x,
        Err(d) => return vec![d],
    };
    match env.role {
        Role::Definition => match resolve::resolve_definition(&cst, &env, catalog) {
            Ok(_) => Vec::new(),
            Err(ds) => ds,
        },
        Role::AppDefinition => match compile_app_definition(bytes) {
            Ok(_) => Vec::new(),
            Err(ds) => ds,
        },
        Role::Instance => {
            let mut d = Diagnostic::at(
                Code::RoleMismatch,
                cst.node(env.role_node).span,
                format!(
                    "the body of a `:{}` document is not checked in this version; only syntax and envelope were validated",
                    env.role.as_str()
                ),
            );
            d.severity = Severity::Warning;
            vec![d]
        }
    }
}
