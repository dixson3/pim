//! `pim init [--app issue|guidance|provenance|process|<file>] [--namespace NS]`:
//! create the store if absent, record the store in `.pim/pim.json` when it
//! was selected by `--store` or defaulted outside a Git repository (inside a
//! Git repository the shared store is rediscovered and no file is written),
//! import the spec, create and bind the namespace, and make it the default. Idempotent; `--force`
//! rebinds a namespace bound to a different spec. Without `--force`, a
//! refused `init` writes no journal entries: the binding and foreign-stamp
//! conflicts are decided from the document's hash before the spec is
//! imported, so no spec, namespace, setting or binding is written and
//! `.pim/pim.json` is not created or changed. (Opening the store may still
//! create an empty store directory.) With
//! `--force` the behaviour is unchanged: the spec is imported, then bound.

use std::path::{Path, PathBuf};

use clap::Args;
use pim_core::{Error, Result};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::config;
use crate::context::Context;
use crate::store::{
    GlobalArgs, LOCAL_CONFIG, LocalConfig, OpenMode, PIM_DIR, StoreSource, with_store,
};

/// The namespace `init` uses when `--namespace` is not given.
pub const DEFAULT_NS: &str = "local";

/// The public shipped apps, in order. Their authoritative source is the
/// bundled `apps/NAME.app.edn` ([`pim_document::bundled`]).
pub const SHIPPED: &[&str] = pim_document::bundled::PUBLIC_APPS;

/// The canonical AppSpec TOML of a shipped app: compiled once from its
/// bundled EDN definition. This is the document `init` imports and hashes.
pub fn shipped(name: &str) -> Option<&'static str> {
    pim_document::shipped_app(name).map(|a| a.toml.as_str())
}

/// A spec document to import: the TOML text and, when it was compiled from
/// an EDN app-definition, the sha256 of that source (recorded as the
/// optional `edn_source_sha256` prop, P5 Option A).
pub(crate) struct SpecInput {
    pub(crate) text: String,
    pub(crate) edn_source_sha256: Option<String>,
}

/// `pim init` arguments. `--app` and `--namespace` are the global options.
#[derive(Debug, Default, Args, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InitArgs {
    /// Rebind the namespace even if it is bound to a different spec or holds
    /// nodes stamped by another app.
    #[arg(long)]
    #[serde(default)]
    pub force: bool,
    /// Make the namespace the store default even if another default is set
    /// (without this, `init` sets the default only when the store has none).
    #[arg(long = "default")]
    #[serde(default, rename = "default")]
    pub set_default: bool,
    /// Acting actor.
    #[arg(long)]
    #[serde(default)]
    pub by: Option<String>,
}

fn spec_text(app: &str, cwd: &Path) -> Result<SpecInput> {
    if let Some(a) = pim_document::shipped_app(app) {
        return Ok(SpecInput {
            text: a.toml.clone(),
            edn_source_sha256: Some(a.source_sha256.clone()),
        });
    }
    if app.starts_with("file:") {
        return read_spec_file(Path::new(app), cwd);
    }
    let path = cwd.join(app);
    if path.is_file() {
        return read_spec_file(Path::new(app), cwd);
    }
    Err(Error::InvalidArgs(format!(
        "--app {app:?} is neither a shipped app ({}) nor a file",
        SHIPPED.join(", ")
    )))
}

/// Read an explicit spec file: an EDN app-definition (`.edn`/`.pim`) is
/// compiled to its canonical TOML; anything else is AppSpec TOML, imported
/// byte-exact.
pub(crate) fn read_spec_file(input: &Path, cwd: &Path) -> Result<SpecInput> {
    let dsn = app_dsn_path(input, cwd)?;
    let path = dsn.unwrap_or_else(|| cwd.join(input));
    let edn = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| pim_document::envelope::EXTENSIONS.contains(&e));
    if edn {
        let bytes = std::fs::read(&path)?;
        let c = crate::document::appdef::compile_app(&bytes).map_err(|e| match e {
            crate::document::DocumentError::Core(e) => e,
            e => Error::InvalidArgs(format!("{}: {e}", path.display())),
        })?;
        Ok(SpecInput {
            text: c.toml,
            edn_source_sha256: Some(c.source_sha256),
        })
    } else {
        Ok(SpecInput {
            text: std::fs::read_to_string(path)?,
            edn_source_sha256: None,
        })
    }
}

/// Decode an explicit app file DSN and enforce its EDN payload extension.
pub(crate) fn app_dsn_path(input: &Path, cwd: &Path) -> Result<Option<PathBuf>> {
    let Some(dsn) = input.to_str().filter(|s| s.starts_with("file:")) else {
        return Ok(None);
    };
    let path = pim_document::parse_file_dsn(dsn).map_err(|e| Error::InvalidArgs(e.to_string()))?;
    if !path
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|s| pim_document::envelope::EXTENSIONS.contains(&s))
    {
        return Err(Error::InvalidArgs(format!(
            "app file DSN must name an .edn or .pim document: {dsn}"
        )));
    }
    Ok(Some(cwd.join(path)))
}

/// Write `.pim/pim.json` (and a `.pim/.gitignore`) under `root` unless one
/// exists. Returns the file path and whether it was written.
fn write_local_config(root: &Path, store_uri: &str) -> Result<(PathBuf, bool)> {
    let dir = root.join(PIM_DIR);
    let file = dir.join(LOCAL_CONFIG);
    if file.exists() {
        return Ok((file, false));
    }
    std::fs::create_dir_all(&dir)?;
    let cfg = LocalConfig {
        store: Some(store_uri.to_string()),
        ..LocalConfig::default()
    };
    let text = serde_json::to_string_pretty(&cfg).map_err(|e| Error::Internal(e.to_string()))?;
    std::fs::write(&file, format!("{text}\n"))?;
    let ignore = dir.join(".gitignore");
    if !ignore.exists() {
        std::fs::write(&ignore, "# local pim state\n*\n")?;
    }
    Ok((file, true))
}

/// Run `pim init`.
pub fn run(args: &InitArgs, global: &GlobalArgs, cwd: &Path) -> Result<(Value, String)> {
    let text = global
        .app
        .as_deref()
        .map(|a| spec_text(a, cwd))
        .transpose()?;
    // `--app` here names a spec to import, not a binding to check.
    let open_args = GlobalArgs {
        app: None,
        ..global.clone()
    };
    let mut ctx = Context::open(&open_args, cwd, OpenMode::Create)?;
    init_with(&mut ctx, cwd, text, args)
}

/// `pim init` against an open [`Context`]: import `app` (a shipped name or
/// a spec file relative to `dir`), create and bind the namespace (the
/// context's `namespace`, else [`DEFAULT_NS`]) and make it the default;
/// `dir` receives `.pim/pim.json` when the CLI would write one there (not
/// inside a Git repository using the discovered shared store).
pub fn run_in(
    ctx: &mut Context,
    dir: &Path,
    app: Option<&str>,
    args: &InitArgs,
) -> Result<(Value, String)> {
    ctx.transact(|ctx| run_in_command(ctx, dir, app, args))
}

fn run_in_command(
    ctx: &mut Context,
    dir: &Path,
    app: Option<&str>,
    args: &InitArgs,
) -> Result<(Value, String)> {
    let text = app.map(|a| spec_text(a, dir)).transpose()?;
    init_with(ctx, dir, text, args)
}

/// The app spec `pim init --app APP` imports (a shipped name or a spec
/// file relative to `dir`), read before any store is opened, as [`run`]
/// reads it.
pub struct InitSpec(SpecInput);

/// Read the spec for [`run_on`] (see [`InitSpec`]).
pub fn read_spec(app: &str, dir: &Path) -> Result<InitSpec> {
    spec_text(app, dir).map(InitSpec)
}

/// `pim init` against an open [`Context`] with a spec read by
/// [`read_spec`]. `one_command` runs it as one command in one transaction,
/// as [`run_in`] does (one receipt on a journal-authority store); without
/// it, init runs without a transaction, as [`run`] does (each write is its
/// own command and no receipt is recorded).
pub fn run_on(
    ctx: &mut Context,
    dir: &Path,
    spec: Option<InitSpec>,
    args: &InitArgs,
    one_command: bool,
) -> Result<(Value, String)> {
    let text = spec.map(|s| s.0);
    if one_command {
        ctx.transact(|ctx| init_with(ctx, dir, text, args))
    } else {
        init_with(ctx, dir, text, args)
    }
}

fn init_with(
    ctx: &mut Context,
    cwd: &Path,
    text: Option<SpecInput>,
    args: &InitArgs,
) -> Result<(Value, String)> {
    ctx.enter_config()?;
    let ns = ctx
        .locator
        .namespace
        .clone()
        .unwrap_or_else(|| DEFAULT_NS.to_string());
    config::validate_user_ns(&ns)?;
    // Without `--force`, every refusal is decided before any journal write
    // (no spec import, namespace, setting or binding) and before the local
    // config file is written. The store itself is already open (and may have
    // been created empty).
    if let (Some(t), false) = (&text, args.force) {
        precheck_bind(ctx, &ns, t)?;
    }

    // Local config: where the store was resolved determines the root and URI.
    let local_written = match ctx.handle.source {
        // A private memory store has no project root and no URI to record.
        StoreSource::LocalConfig | StoreSource::Memory | StoreSource::Reference => None,
        // A process-local memory store has nothing durable to point at.
        StoreSource::Flag if ctx.handle.uri == crate::store::StoreUri::LadybugMemory => None,
        // The Git common directory rediscovers the shared store from every
        // linked worktree; recording one worktree's path would not.
        StoreSource::DiscoveredLadybug | StoreSource::DiscoveredEdn => None,
        StoreSource::DefaultEdn => Some(write_local_config(cwd, "edn:.pim/store.edn")?),
        StoreSource::DefaultLadybug => Some(write_local_config(cwd, "ladybug:.pim/store")?),
        StoreSource::Flag => Some(write_local_config(
            cwd,
            ctx.locator.store.as_deref().unwrap_or_default(),
        )?),
    };

    let by = ctx.actor_of(args.by.as_deref());
    let current = ctx.view.binding(&ns).cloned();
    let store_uri = ctx.store_uri.clone();
    let (imported, bound, default_ns, default_changed) = with_store!(&mut ctx.handle.opened, s => -> Result<_> {
        let imported = match &text {
            Some(t) => Some(config::import_spec_with(s, &t.text, None, edn_extra(t), Some(&by))?),
            None => None,
        };
        config::create_namespace(s, &ns, Some(&by))?;
        let mut bound = false;
        if let Some(imp) = &imported {
            match &current {
                Some(b) if b.appspec == imp.node => {}
                Some(_) if !args.force => {
                    return Err(Error::Conflict(format!(
                        "namespace {ns:?} is bound to a different spec; pass --force to rebind"
                    )));
                }
                _ => {
                    let foreign = config::foreign_stamps(s, &ns, &imp.name)?;
                    if foreign > 0 && !args.force {
                        return Err(Error::Conflict(format!(
                            "namespace {ns:?} holds {foreign} node(s) created under another app; \
                             pass --force to rebind"
                        )));
                    }
                    config::bind(s, &ns, imp.node, Some(&by))?;
                    bound = true;
                }
            }
        }
        let view = config::fold(s)?;
        let current_default = view.settings.as_ref().and_then(|x| x.default_namespace.clone());
        let default_changed = match current_default.as_deref() {
            None => true,
            Some(d) => args.set_default && d != ns,
        };
        if default_changed {
            config::set_default_namespace(s, &ns, Some(&by))?;
        }
        let default_ns = if default_changed { ns.clone() } else { current_default.unwrap_or_default() };
        Ok((imported, bound, default_ns, default_changed))
    })?;
    ctx.refresh()?;

    let app = imported.as_ref().map(|i| i.name.clone());
    let mut human = if default_ns == ns {
        format!("store {store_uri}\nnamespace {ns} (default)")
    } else {
        format!(
            "store {store_uri}\nnamespace {ns} (default stays {default_ns}; pass --default to change it)"
        )
    };
    if let Some(imp) = &imported {
        human.push_str(&format!(
            "\napp {}@{} {}",
            imp.name,
            &imp.hash[..12],
            if bound { "bound" } else { "already bound" }
        ));
    }
    if let Some((path, true)) = &local_written {
        human.push_str(&format!("\nwrote {}", path.display()));
    }
    Ok((
        json!({
            "store": store_uri,
            "namespace": ns,
            "app": app,
            "hash": imported.as_ref().map(|i| i.hash.clone()),
            "imported": imported.as_ref().map(|i| i.created),
            "bound": bound,
            "default_namespace": default_ns,
            "default_changed": default_changed,
            "local_config": local_written.as_ref().map(|(p, _)| p.display().to_string()),
        }),
        human,
    ))
}

/// The conflicts `init` (without `--force`) would raise after importing
/// `input`, decided from the document's hash alone, before any journal write: the
/// namespace is bound to a different document, or (unbound) it holds nodes
/// stamped by another app. The same checks run again in `init_with` (the
/// `--force` path and races are unchanged).
fn precheck_bind(ctx: &mut Context, ns: &str, input: &SpecInput) -> Result<()> {
    let spec = pim_core::AppSpec::from_toml(&input.text)?;
    crate::builtins::check_spec(&spec, crate::builtins::GENERIC_VERBS)?;
    let hash = config::spec_hash(&input.text);
    if let Some(b) = ctx.view.binding(ns) {
        let bound = ctx.view.spec_by_node(&b.appspec).map(|e| e.hash.as_str());
        if bound != Some(hash.as_str()) {
            return Err(Error::Conflict(format!(
                "namespace {ns:?} is bound to a different spec; pass --force to rebind"
            )));
        }
        return Ok(());
    }
    // Import dedups by hash and keeps the stored name; a new document is
    // stored under `[app].name`.
    let name = ctx
        .view
        .spec_by_hash(&hash)
        .map(|e| e.name.clone())
        .unwrap_or(spec.app.name);
    let foreign = with_store!(&ctx.handle.opened, s => config::foreign_stamps(s, ns, &name))?;
    if foreign > 0 {
        return Err(Error::Conflict(format!(
            "namespace {ns:?} holds {foreign} node(s) created under another app; \
             pass --force to rebind"
        )));
    }
    Ok(())
}

/// The optional import props for a spec input.
pub(crate) fn edn_extra(t: &SpecInput) -> pim_core::Props {
    t.edn_source_sha256
        .iter()
        .map(|h| (config::PROP_EDN_SOURCE_SHA256.to_string(), json!(h)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every shipped app resolves to the TOML compiled from its bundled EDN
    /// (never a TOML file), passes the front-end builtin check, and is the
    /// same document the embedded document catalog holds.
    #[test]
    fn init_shipped_specs_are_compiled_from_bundled_edn() {
        let catalog = pim_document::AppCatalog::embedded();
        for (i, name) in SHIPPED.iter().enumerate() {
            let text = shipped(name).unwrap();
            let edn = pim_document::shipped_app(name).unwrap().edn;
            let c = pim_document::compile_app_definition(edn.as_bytes()).unwrap();
            assert_eq!(text, c.toml, "{name}");
            let spec = pim_core::AppSpec::from_toml(text).unwrap();
            crate::builtins::check_spec(&spec, crate::builtins::GENERIC_VERBS).unwrap();
            assert_eq!(catalog.entries()[i].text, text);
            assert_eq!(catalog.entries()[i].hash, config::spec_hash(text));
        }
        assert!(shipped("_config").is_none());
        let e = spec_text("nope", Path::new("/nonexistent")).err().unwrap();
        assert!(
            e.to_string()
                .contains("issue, guidance, provenance, process"),
            "{e}"
        );
    }
}
