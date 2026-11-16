//! EDN `:app-definition` documents in the runtime (plan edn-native-pim P5;
//! contracts.md C5.2 `import_app`, C6.2, C6.7 Option A).
//!
//! An app-definition is compiled by `pim-document` to canonical AppSpec
//! TOML and then handled **exactly like a TOML app document**: validated by
//! `AppSpec::from_toml` plus this front end's [`builtins::check_spec`],
//! imported into `_config` by the existing [`config::import_spec`] path
//! (content-hash dedup, ADR 0012 hash of the generated TOML) and bound by the
//! existing [`config::bind`]. The only addition is the optional
//! `edn_source_sha256` prop on a newly created `appspec` node. No AppSpec,
//! `config_spec` or persistence format changes.
//!
//! A catalog entry built here ([`add_app_definition`]) lets
//! [`super::instantiate`] use an EDN-defined app; the instance pins that
//! TOML in its own `_config`, so [`super::resume`] reopens it with exactly
//! that spec, whatever the catalog holds later (C6.2 order, C6.4).

use std::path::Path;

use pim_core::{Journal, NodeId, Props, Store};
use pim_document::{AppCatalog, AppDocument, CatalogError, Code, CompiledApp, Diagnostic};
use serde_json::Value;

use super::DocumentError;
use crate::{builtins, config};

/// Compile an `:app-definition` (P5 Option A) and check it against this
/// front end: builtin ids, generic-verb collisions and builtin defaults
/// ([`builtins::check_spec`], as every TOML import does). A refusal there
/// is `bad_argument` at the `app` form.
///
/// The diagnostic is anchored on the offending `command` declaration (found
/// by checking the commands one at a time), else on the declaration the
/// message names, else on the `app` form.
pub fn compile_app(bytes: &[u8]) -> Result<CompiledApp, DocumentError> {
    let c = pim_document::compile_app_definition(bytes)?;
    if let Err(e) = builtins::check_spec(&c.spec, builtins::GENERIC_VERBS) {
        let msg = e.to_string();
        let culprit = c.spec.commands.iter().find(|cmd| {
            let mut one = c.spec.clone();
            one.commands = vec![(*cmd).clone()];
            builtins::check_spec(&one, builtins::GENERIC_VERBS).is_err()
        });
        let decl = culprit
            .and_then(|cmd| {
                c.declarations
                    .iter()
                    .find(|d| d.form == "command" && d.name == cmd.name)
            })
            .or_else(|| pim_document::locate_declaration(&c.declarations, &msg));
        let d = match decl {
            Some(d) => Diagnostic::at(Code::BadArgument, d.span, msg)
                .with_form(d.form)
                .with_alias(d.name.clone()),
            None => Diagnostic::at(Code::BadArgument, c.app_span, msg).with_form("app"),
        };
        return Err(DocumentError::Diagnostics(vec![d]));
    }
    Ok(c)
}

fn catalog_error(e: CatalogError) -> DocumentError {
    match e {
        CatalogError::Document(d) => DocumentError::Diagnostics(d),
        CatalogError::Spec(e) => DocumentError::Core(e),
        CatalogError::NotUtf8 => {
            Diagnostic::error(Code::InvalidEncoding, None, "app document is not UTF-8").into()
        }
    }
}

impl From<Diagnostic> for DocumentError {
    fn from(d: Diagnostic) -> Self {
        DocumentError::Diagnostics(vec![d])
    }
}

/// Add an EDN app-definition to `catalog` (C6.2: the caller passes the
/// bytes explicitly; nothing is looked up). The entry's text is the
/// generated TOML and its hash the ADR 0012 hash of that TOML.
pub fn add_app_definition<'c>(
    catalog: &'c mut AppCatalog,
    bytes: &[u8],
) -> Result<&'c AppDocument, DocumentError> {
    compile_app(bytes)?;
    catalog.add_app_definition(bytes).map_err(catalog_error)
}

/// Add an app document file's bytes to `catalog`: `.edn` / `.pim` files are
/// app-definitions ([`add_app_definition`]), anything else is AppSpec TOML
/// (the existing [`AppCatalog::add`]).
pub fn add_app_file<'c>(
    catalog: &'c mut AppCatalog,
    path: &Path,
    bytes: &[u8],
) -> Result<&'c AppDocument, DocumentError> {
    let edn = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| pim_document::envelope::EXTENSIONS.contains(&e));
    if edn {
        add_app_definition(catalog, bytes)
    } else {
        // The same front-end check as for an app-definition.
        let text = std::str::from_utf8(bytes).map_err(|_| catalog_error(CatalogError::NotUtf8))?;
        let spec = pim_core::AppSpec::from_toml(text)?;
        builtins::check_spec(&spec, builtins::GENERIC_VERBS)?;
        catalog.add(bytes).map_err(catalog_error)
    }
}

/// Outcome of [`import_app`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportedApp {
    /// `[app] name`.
    pub name: String,
    /// `[app] version`.
    pub version: u32,
    /// ADR 0012 hash of the generated TOML.
    pub hash: String,
    /// The `edn_source_sha256` actually **stored** on the `appspec` node.
    /// First source wins ([`config::import_spec_with`]): on dedup this is
    /// the earlier import's value (`None` if that was plain TOML), not
    /// necessarily this document's.
    pub source_sha256: Option<String>,
    /// True if the stored source hash is this document's
    /// ([`ImportedApp::compiled_source_sha256`]).
    pub source_recorded: bool,
    /// sha256 of the EDN source that was compiled for this call.
    pub compiled_source_sha256: String,
    /// The `appspec` node.
    pub node: NodeId,
    /// False when a spec with this hash was already imported (no write).
    pub created: bool,
    /// The new binding node, when `bind` was given.
    pub binding: Option<NodeId>,
}

/// `import_app(app_definition)` (C5.2, P5): compile an EDN app-definition
/// and import its canonical TOML into `store`'s `_config` with the existing
/// [`config::import_spec`] mechanics, then optionally [`config::bind`]
/// namespace `bind` to it. The store's attached spec is restored afterwards.
pub fn import_app<J: Journal>(
    store: &mut Store<J>,
    bytes: &[u8],
    bind: Option<&str>,
    by: Option<&str>,
) -> Result<ImportedApp, DocumentError> {
    let c = compile_app(bytes)?;
    if let Some(ns) = bind {
        config::validate_user_ns(ns)?;
    }
    let prior = store.appspec().cloned();
    store.set_appspec(Some(config::config_spec()));
    let extra: Props = [(
        config::PROP_EDN_SOURCE_SHA256.to_string(),
        Value::from(c.source_sha256.as_str()),
    )]
    .into_iter()
    .collect();
    let result = config::import_spec_with(store, &c.toml, None, extra, by).and_then(|imp| {
        let binding = match bind {
            Some(ns) => Some(config::bind(store, ns, imp.node, by)?),
            None => None,
        };
        Ok((imp, binding))
    });
    store.set_appspec(prior);
    let (imp, binding) = result?;
    if imp.hash != c.app_hash {
        return Err(pim_core::Error::Internal(format!(
            "app hash drift: compiled {} vs imported {}",
            c.app_hash, imp.hash
        ))
        .into());
    }
    let stored = config::fold(store)?
        .spec_by_node(&imp.node)
        .and_then(|e| e.edn_source_sha256.clone());
    Ok(ImportedApp {
        name: imp.name,
        version: c.spec.app.version,
        hash: imp.hash,
        source_recorded: stored.as_deref() == Some(c.source_sha256.as_str()),
        source_sha256: stored,
        compiled_source_sha256: c.source_sha256,
        node: imp.node,
        created: imp.created,
        binding,
    })
}

/// Canonical app-definition EDN for AppSpec TOML text (validated with
/// `AppSpec::from_toml` first). A value with no EDN form is refused with
/// `nonrepresentable_value` naming the field.
pub fn export_app(toml_text: &str) -> Result<String, DocumentError> {
    Ok(pim_document::export_app_toml(toml_text)?)
}
