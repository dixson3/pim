//! `pim init [--app issue|guidance|provenance|process|<file>] [--namespace NS]`:
//! create the store if absent, write `.pim/pim.toml`, import the spec, create
//! and bind the namespace, and make it the default. Idempotent; `--force`
//! rebinds a namespace bound to a different spec.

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

/// Shipped AppSpecs, embedded byte-equal to the repository's `apps/*.toml`.
pub const SHIPPED: &[(&str, &str)] = &[
    ("issue", include_str!("../../pim-cli/apps/issue.toml")),
    ("guidance", include_str!("../../pim-cli/apps/guidance.toml")),
    (
        "provenance",
        include_str!("../../pim-cli/apps/provenance.toml"),
    ),
    ("process", include_str!("../../pim-cli/apps/process.toml")),
];

/// The text of a shipped spec.
pub fn shipped(name: &str) -> Option<&'static str> {
    SHIPPED.iter().find(|(n, _)| *n == name).map(|(_, t)| *t)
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
    /// Acting actor.
    #[arg(long)]
    #[serde(default)]
    pub by: Option<String>,
}

fn spec_text(app: &str, cwd: &Path) -> Result<String> {
    if let Some(text) = shipped(app) {
        return Ok(text.to_string());
    }
    let path = cwd.join(app);
    if path.is_file() {
        return Ok(std::fs::read_to_string(path)?);
    }
    Err(Error::InvalidArgs(format!(
        "--app {app:?} is neither a shipped app (issue, guidance, provenance, process) nor a file"
    )))
}

/// Write `.pim/pim.toml` (and a `.pim/.gitignore`) under `root` unless one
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
    let text = toml::to_string(&cfg).map_err(|e| Error::Internal(e.to_string()))?;
    std::fs::write(
        &file,
        format!("# pim local overrides (never the source of truth; see ADR 0012)\n{text}"),
    )?;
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
/// `dir` receives `.pim/pim.toml` as the CLI would write it there.
pub fn run_in(
    ctx: &mut Context,
    dir: &Path,
    app: Option<&str>,
    args: &InitArgs,
) -> Result<(Value, String)> {
    let text = app.map(|a| spec_text(a, dir)).transpose()?;
    init_with(ctx, dir, text, args)
}

fn init_with(
    ctx: &mut Context,
    cwd: &Path,
    text: Option<String>,
    args: &InitArgs,
) -> Result<(Value, String)> {
    ctx.enter_config()?;
    let ns = ctx
        .locator
        .namespace
        .clone()
        .unwrap_or_else(|| DEFAULT_NS.to_string());
    config::validate_user_ns(&ns)?;

    // Local config: where the store was resolved determines the root and URI.
    let local_written = match ctx.handle.source {
        // A private memory store has no project root and no URI to record.
        StoreSource::LocalConfig | StoreSource::Memory => None,
        StoreSource::Flag => Some(write_local_config(
            cwd,
            ctx.locator.store.as_deref().unwrap_or_default(),
        )?),
        StoreSource::DiscoveredGit => Some(write_local_config(ctx.handle.uri.path(), "git:.")?),
        StoreSource::DefaultSqlite => Some(write_local_config(cwd, "sqlite:.pim/pim.db")?),
    };

    let by = ctx.actor_of(args.by.as_deref());
    let current = ctx.view.binding(&ns).cloned();
    let store_uri = ctx.store_uri.clone();
    let (imported, bound) = with_store!(&mut ctx.handle.opened, s => -> Result<_> {
        let imported = match &text {
            Some(t) => Some(config::import_spec(s, t, None, Some(&by))?),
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
                    let foreign = config::foreign_stamps(s, &ns, &imp.name);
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
        if view.settings.as_ref().and_then(|x| x.default_namespace.as_deref()) != Some(&ns) {
            config::set_default_namespace(s, &ns, Some(&by))?;
        }
        Ok((imported, bound))
    })?;
    ctx.refresh()?;

    let app = imported.as_ref().map(|i| i.name.clone());
    let mut human = format!("store {store_uri}\nnamespace {ns} (default)");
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
            "local_config": local_written.as_ref().map(|(p, _)| p.display().to_string()),
        }),
        human,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The embedded copies must stay byte-equal to `apps/*.toml` (R8).
    #[test]
    fn init_embedded_specs_match_repository_apps() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps");
        for (name, text) in SHIPPED {
            let disk = std::fs::read_to_string(root.join(format!("{name}.toml"))).unwrap();
            assert_eq!(
                &disk, text,
                "crates/pim-cli/apps/{name}.toml drifted from apps/"
            );
            let spec = pim_core::AppSpec::from_toml(text).unwrap();
            crate::builtins::check_spec(&spec, crate::builtins::GENERIC_VERBS).unwrap();
        }
    }
}
