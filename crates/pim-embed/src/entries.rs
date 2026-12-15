//! JSON entries for the operations that have no generic verb: the free
//! functions `prime`, `graph_export`, `graph_import` and `graph_fork`
//! (which open the store themselves), and the handle operations `app
//! import` / `export` / `list` / `unbind`, `namespace create` / `default`
//! and `ref rm`. Each entry decodes its JSON arguments into the argument
//! struct the CLI parses and calls the one function the CLI command calls.
//!
//! Copyright (c) 2026 James Dixson (dixson3). MIT License.

use std::path::{Path, PathBuf};

use pim_app::app::{
    AppCommand, ExportArgs, ImportArgs, NamespaceCommand, NamespaceCreateArgs,
    NamespaceDefaultArgs, UnbindArgs,
};
use pim_app::from_value;
use pim_app::prime::PrimeArgs;
use pim_app::ref_cmd::{RefCommand, RmArgs};
use pim_app::store::{self, GlobalArgs};
use pim_core::Result;
use serde::Deserialize;
use serde_json::Value;

use crate::verbs::{Outcome, Pim, absolutize, attach_bundled_owner, no_args};

/// The CLI's global options a module function takes, by flag name:
/// `{store?, namespace?, app?, replica?, raw?, sidecar-log?,
/// compress-on-close?, lock-timeout-ms?, actor?, cwd?}`. `cwd` (default: the process's
/// current directory) is where the store is discovered and relative paths
/// resolve. Unknown keys are `invalid_args`.
///
/// As in the CLI, `sidecar-log` affects only `graph import` and `graph
/// import --fork` into an `edn:` store (the new store records `:log
/// :sidecar`), and `compress-on-close` compresses the selected `edn:` store
/// after any successful call (see [`compress_after`]).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct GlobalOpts {
    pub store: Option<String>,
    pub namespace: Option<String>,
    pub app: Option<String>,
    pub replica: Option<String>,
    pub raw: bool,
    #[serde(rename = "sidecar-log")]
    pub sidecar_log: bool,
    #[serde(rename = "compress-on-close")]
    pub compress_on_close: bool,
    /// The lock wait of an `edn:` store in whole milliseconds, for all of
    /// the call's acquisitions together (see [`crate::OpenOpts::lock_timeout_ms`]).
    #[serde(rename = "lock-timeout-ms")]
    pub lock_timeout_ms: Option<u64>,
    pub actor: Option<String>,
    pub cwd: Option<PathBuf>,
}

/// Decode `opts` ([`GlobalOpts`], `null` = defaults) into the CLI's
/// [`GlobalArgs`] and working directory. When the options select a
/// `ladybug:` store, the bundled, verified owner is attached as
/// [`Pim::open`] attaches it, so a call on a `ladybug:` store with no live
/// owner starts one as the CLI does. A locator that does not resolve is left
/// to the operation, which reports it as the CLI would. A build without the
/// `ladybug` feature attaches no owner: pim-app refuses a `ladybug:` store
/// with `unsupported` when the operation opens it.
pub fn global_args(opts: Value) -> Result<(GlobalArgs, PathBuf)> {
    let o: GlobalOpts = from_value(opts)?;
    let here = std::env::current_dir()?;
    let cwd = match o.cwd {
        Some(c) => absolutize(&c, &here),
        None => here,
    };
    let mut global = GlobalArgs {
        store: o.store.filter(|s| !s.is_empty()),
        namespace: o.namespace,
        app: o.app,
        replica: o.replica,
        raw: o.raw,
        sidecar_log: o.sidecar_log,
        compress_on_close: o.compress_on_close,
        lock_timeout_ms: o.lock_timeout_ms,
        actor: o.actor,
        // prime and the graph functions never resolve a gate: keep the Refuse default.
        ..GlobalArgs::default()
    };
    let local = store::find_local_config(&cwd)?;
    if let Ok((uri, _)) = store::resolve_uri(&global, &cwd, local.as_ref()) {
        attach_bundled_owner(&mut global, &uri, None)?;
    }
    Ok((global, cwd))
}

/// `compress-on-close` for a module function, as the CLI applies it after
/// a command: once `result` succeeded, compress the `edn:` store `global`
/// selects from `cwd`. A failed compression is a warning on standard
/// error; the result stands. The typed functions ([`crate::prime`] and the
/// graph functions) leave this to their front end, as the CLI does.
fn compress_after(global: &GlobalArgs, cwd: &Path, result: Result<Outcome>) -> Result<Outcome> {
    // Joins the budget of the function the result came from.
    let _budget = pim_app::edn::LockBudget::enter(None);
    if result.is_ok()
        && global.compress_on_close
        && let Err(e) = crate::front::compress_on_close(global, cwd)
    {
        eprintln!("warning: --compress-on-close: the store was not compressed: {e}");
    }
    result
}

/// JSON entry for [`crate::prime`]: `args` = `{}` (no options; `null` is
/// accepted), `opts` = [`GlobalOpts`], `version` = the caller's package
/// version, reported as `version` in the primer.
pub fn prime_value(args: Value, opts: Value, version: &'static str) -> Result<Outcome> {
    let args: PrimeArgs = from_value(args)?;
    let (global, cwd) = global_args(opts)?;
    let _budget = pim_app::edn::LockBudget::enter(None);
    compress_after(&global, &cwd, crate::prime(&args, &global, &cwd, version))
}

/// JSON entry for [`crate::graph_export`]: write the store `opts` selects
/// to the new EDN file `file_dsn` (a `file:` DSN, relative to `opts.cwd`).
pub fn graph_export_value(file_dsn: &str, opts: Value) -> Result<Outcome> {
    let (global, cwd) = global_args(opts)?;
    let _budget = pim_app::edn::LockBudget::enter(None);
    compress_after(&global, &cwd, crate::graph_export(&global, &cwd, file_dsn))
}

/// JSON entry for [`crate::graph_import`]: restore the EDN archive
/// `file_dsn` to the store `opts` selects, keeping its identity.
pub fn graph_import_value(file_dsn: &str, opts: Value) -> Result<Outcome> {
    let (global, cwd) = global_args(opts)?;
    let _budget = pim_app::edn::LockBudget::enter(None);
    compress_after(&global, &cwd, crate::graph_import(&global, &cwd, file_dsn))
}

/// JSON entry for [`crate::graph_fork`]: import `file_dsn` to the store
/// `opts` selects under a fresh store identity.
pub fn graph_fork_value(file_dsn: &str, opts: Value) -> Result<Outcome> {
    let (global, cwd) = global_args(opts)?;
    let _budget = pim_app::edn::LockBudget::enter(None);
    compress_after(&global, &cwd, crate::graph_fork(&global, &cwd, file_dsn))
}

impl Pim {
    /// `pim app import FILE [--name N]`: `{file, name?, by?}` ([`Pim::app`]).
    /// `file` is relative to the handle's `cwd`. The CLI creates a missing
    /// store for this command; a handle has opened its store already (with
    /// `create` for a new one).
    pub fn app_import(&mut self, args: Value) -> Result<Outcome> {
        self.clear_last_command();
        let a: ImportArgs = from_value(args)?;
        self.app(&AppCommand::Import(a))
    }

    /// `pim app export APP [-o OUTPUT]`: `{app, output?}` ([`Pim::app`]).
    pub fn app_export(&mut self, args: Value) -> Result<Outcome> {
        self.clear_last_command();
        let a: ExportArgs = from_value(args)?;
        self.app(&AppCommand::Export(a))
    }

    /// `pim app list`: no arguments (`null` or `{}`; [`Pim::app`]).
    pub fn app_list(&mut self, args: Value) -> Result<Outcome> {
        self.clear_last_command();
        no_args(args)?;
        self.app(&AppCommand::List)
    }

    /// `pim app unbind NS`: `{ns, by?}` ([`Pim::app`]).
    pub fn app_unbind(&mut self, args: Value) -> Result<Outcome> {
        self.clear_last_command();
        let a: UnbindArgs = from_value(args)?;
        self.app(&AppCommand::Unbind(a))
    }

    /// `pim namespace create NS`: `{ns, by?}` ([`Pim::namespaces`]).
    pub fn namespace_create(&mut self, args: Value) -> Result<Outcome> {
        self.clear_last_command();
        let a: NamespaceCreateArgs = from_value(args)?;
        self.namespaces(&NamespaceCommand::Create(a))
    }

    /// `pim namespace default [NS]`: `{ns?, by?}`; without `ns` it reports
    /// the default ([`Pim::namespaces`]).
    pub fn namespace_default(&mut self, args: Value) -> Result<Outcome> {
        self.clear_last_command();
        let a: NamespaceDefaultArgs = from_value(args)?;
        self.namespaces(&NamespaceCommand::Default(a))
    }

    /// `pim ref rm NODE REFERENCE`: `{node, reference, by?}` ([`Pim::refs`]).
    pub fn ref_rm(&mut self, args: Value) -> Result<Outcome> {
        self.clear_last_command();
        let a: RmArgs = from_value(args)?;
        self.refs(&RefCommand::Rm(a))
    }
}
