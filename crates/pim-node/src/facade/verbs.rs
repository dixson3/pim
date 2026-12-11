//! [`Pim`]: the binding-neutral handle over `pim-app` (plan-005 Epic 2).
//!
//! One handle = one opened [`Context`] (store, namespace, actor, `raw`,
//! `cwd`). Every method takes plain data and returns the envelope `data`
//! value the CLI's `--json` would print (the human rendering is dropped);
//! errors are [`pim_core::Error`]s, which a binding shapes as
//! `[code] message`.
//!
//! * Generic verbs ([`Pim::verb`], names in [`VERBS`]) take one JSON object
//!   deserialized into the `pim-app` argument struct: field names are the
//!   CLI long names (`prop-str`, `to-namespace`, ...) else the positional's
//!   id, booleans are JSON booleans.
//! * App commands ([`Pim::run`]) and builtins ([`Pim::builtin`]) take a
//!   `name -> string` map; [`coerce_args`] turns a JSON object of strings
//!   and booleans into it (`true` -> `"true"`), which is how switches such
//!   as `explain` / `run` / `reject` cross the boundary.
//!
//! No napi here: `pim-py` uses this module with `default-features = false`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use pim_app::app::{AppCommand, AppShowArgs, BindArgs, NamespaceCommand};
use pim_app::dag::{EdgeCommand, LabelCommand};
use pim_app::init::InitArgs;
use pim_app::node::NodeCommand;
use pim_app::ref_cmd::RefCommand;
use pim_app::{Context, OpenMode, StoreLocator, from_value};
use pim_core::{Error, Result};
use serde::Deserialize;
use serde_json::Value;

/// The generic verbs a binding exposes, by their snake_case facade name
/// (napi methods are the camelCase form: `node_create` -> `nodeCreate`).
pub const VERBS: &[&str] = &[
    "node_create",
    "node_show",
    "node_update",
    "node_close",
    "node_reopen",
    "node_rm",
    "node_list",
    "edge_add",
    "edge_rm",
    "edge_list",
    "label_add",
    "label_rm",
    "comment",
    "ref_add",
    "ref_list",
    "app_bind",
    "app_show",
    "namespace_list",
    "graph_mount",
    "graph_mounts",
    "guard_enable",
    "guard_seal",
    "guard_show",
];

/// Options for [`Pim::open`] (the CLI's global options a binding may set).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct OpenOpts {
    /// Default actor when a verb gets no `by` (the CLI's `$PIM_ACTOR`).
    pub actor: Option<String>,
    /// Bypass AppSpec validation; the actor is recorded as `raw:<actor>`.
    pub raw: bool,
    /// Working directory (discovery, relative paths, gate commands);
    /// default: the process's current directory.
    pub cwd: Option<PathBuf>,
    /// Replica id stamped on new iotas (default: `.pim/pim.json`, else `local`).
    pub replica: Option<String>,
    /// Create the store if it is missing (`OpenMode::Create`); otherwise a
    /// missing store is `not_found`.
    pub create: bool,
    /// Rust callers only (never deserialized from a binding's options):
    /// the directory holding the bundled `pim-owner` and its manifest.
    /// Default: the loaded native library's directory (see
    /// [`super::bundle`]). Verified identically either way.
    #[serde(skip)]
    pub owner_dir: Option<PathBuf>,
}

impl OpenOpts {
    /// Deserialize from a JSON object (`null` = defaults); `invalid_args`
    /// on an unknown key or a mistyped value.
    pub fn from_value(value: Value) -> Result<OpenOpts> {
        from_value(value)
    }
}

/// Coerce a JSON object of `string | boolean` values into the plain-data
/// argument map app commands and builtins take: booleans become
/// `"true"` / `"false"`, `null` (the whole object) is the empty map. Any
/// other value type is `invalid_args`.
pub fn coerce_args(value: Value) -> Result<BTreeMap<String, String>> {
    let map = match value {
        Value::Null => return Ok(BTreeMap::new()),
        Value::Object(map) => map,
        other => {
            return Err(Error::InvalidArgs(format!(
                "arguments must be an object of strings and booleans, got {other}"
            )));
        }
    };
    map.into_iter()
        .map(|(k, v)| match v {
            Value::String(s) => Ok((k, s)),
            Value::Bool(b) => Ok((k, b.to_string())),
            other => Err(Error::InvalidArgs(format!(
                "argument {k:?} must be a string or a boolean, got {other}"
            ))),
        })
        .collect()
}

/// A verb that takes no arguments: `null` or `{}`.
fn no_args(value: Value) -> Result<()> {
    match value {
        Value::Null => Ok(()),
        Value::Object(map) => match map.keys().next() {
            None => Ok(()),
            Some(k) => Err(Error::InvalidArgs(format!(
                "unexpected argument '{k}' found"
            ))),
        },
        other => Err(Error::InvalidArgs(format!(
            "arguments must be an object, got {other}"
        ))),
    }
}

fn absolutize(path: &Path, base: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    }
}

/// An open pim store handle over `pim-app`: the envelope mirror.
pub struct Pim {
    cx: Context,
    /// Durable receipt of the last command this handle committed on a
    /// journal-authority store ([`Pim::last_command`]).
    last_command: Option<Value>,
}

impl Pim {
    /// Open the store `store` (as `--store`: `ladybug:DIR` = a persistent
    /// LadybugDB store served by its per-store owner, `ladybug-memory:` =
    /// a store owned by this handle, `edn:PATH` = a store kept in the EDN
    /// file PATH and locked by this handle until it is dropped,
    /// `offline:PATH` = read-only inspection,
    /// empty = discover from `cwd` like the CLI; the retired `git:` scheme
    /// is refused as `unsupported`) on `namespace` (default: the
    /// store's default namespace).
    ///
    /// A persistent LadybugDB store is always reached through its owner:
    /// the bundled, verified `pim-owner` is auto-started when no live owner
    /// serves the store (never a `PATH` lookup). A missing or mismatched
    /// bundled owner is an error before anything is opened.
    pub fn open(store: &str, namespace: Option<&str>, opts: OpenOpts) -> Result<Pim> {
        let here = std::env::current_dir()?;
        let cwd = match opts.cwd {
            Some(c) => absolutize(&c, &here),
            None => here,
        };
        // Persistent LadybugDB requires the verified bundled owner; implicit
        // discovery may resolve to one, so it gets the owner when it
        // verifies (else a discovered LadybugDB store needs a live owner and
        // fails with owner_unavailable).
        let owner = if super::bundle::is_persistent_ladybug(store) {
            Some(super::bundle::owner_command(opts.owner_dir.as_deref())?)
        } else if store.is_empty() {
            super::bundle::owner_command(opts.owner_dir.as_deref()).ok()
        } else {
            None
        };
        let locator = StoreLocator {
            store: (!store.is_empty()).then(|| store.to_string()),
            namespace: namespace.map(str::to_string),
            app: None,
            replica: opts.replica,
            raw: opts.raw,
            actor: opts.actor,
            owner,
            sidecar_log: false,
            compress_on_close: false,
        };
        let mode = if opts.create {
            OpenMode::Create
        } else {
            OpenMode::Existing
        };
        Ok(Pim {
            cx: pim_app::open(&locator, &cwd, mode)?,
            last_command: None,
        })
    }

    /// The durable receipt of the last mutating command this handle
    /// committed on a journal-authority store (the CLI envelope's `command`
    /// member: `{status: "committed_applied", journal_id, command_id, head:
    /// {sequence, id}, request, event_count}`), or `None` when the last call
    /// committed nothing (a read, a failure, a store without a command
    /// journal). A committed
    /// but not yet materialized command is reported as an error with code
    /// `committed_pending` and its receipt in `details.command`.
    pub fn last_command(&self) -> Option<&Value> {
        self.last_command.as_ref()
    }

    /// Run `f` as one front-end call, recording its receipt.
    fn call<T>(&mut self, f: impl FnOnce(&mut Context) -> Result<T>) -> Result<T> {
        pim_app::clear_last_receipt();
        self.last_command = None;
        let out = f(&mut self.cx);
        let receipt = pim_app::take_last_receipt();
        if out.is_ok() {
            self.last_command = receipt.as_ref().map(pim_app::envelope::receipt_json);
        }
        out
    }

    /// The store URI (the envelope `store` field).
    pub fn store_uri(&self) -> &str {
        &self.cx.store_uri
    }

    /// The namespace this handle was opened on, if one was given.
    pub fn namespace(&self) -> Option<&str> {
        self.cx.locator.namespace.as_deref()
    }

    /// The underlying context (for front ends and tests).
    pub fn context(&mut self) -> &mut Context {
        &mut self.cx
    }

    /// `pim init --app <app>` in `dir` (relative to the handle's `cwd`):
    /// import `app` (a shipped name or a `file:` DSN for an EDN app definition under `dir`), create and
    /// bind the handle's namespace and make it the default. Writes
    /// `.pim/pim.json` under `dir` only when the CLI would (not inside a Git
    /// repository using the discovered shared store). `args` = `{force?: bool, by?: string}`.
    pub fn init(&mut self, dir: &str, app: &str, args: Value) -> Result<Value> {
        let args: InitArgs = from_value(args)?;
        let dir = absolutize(Path::new(dir), &self.cx.cwd);
        let (data, _human) = self.call(|cx| pim_app::init::run_in(cx, &dir, Some(app), &args))?;
        Ok(data)
    }

    /// Run generic verb `name` (one of [`VERBS`]) with its JSON argument
    /// object.
    pub fn verb(&mut self, name: &str, args: Value) -> Result<Value> {
        use pim_app::{app, dag, node, ref_cmd};
        let (data, _human) = self.call(|cx| match name {
            "node_create" => node::run_in(&NodeCommand::Create(from_value(args)?), cx),
            "node_show" => node::run_in(&NodeCommand::Show(from_value(args)?), cx),
            "node_update" => node::run_in(&NodeCommand::Update(from_value(args)?), cx),
            "node_close" => node::run_in(&NodeCommand::Close(from_value(args)?), cx),
            "node_reopen" => node::run_in(&NodeCommand::Reopen(from_value(args)?), cx),
            "node_rm" => node::run_in(&NodeCommand::Rm(from_value(args)?), cx),
            "node_list" => node::run_in(&NodeCommand::List(from_value(args)?), cx),
            "edge_add" => dag::run_edge_in(&EdgeCommand::Add(from_value(args)?), cx),
            "edge_rm" => dag::run_edge_in(&EdgeCommand::Rm(from_value(args)?), cx),
            "edge_list" => dag::run_edge_in(&EdgeCommand::List(from_value(args)?), cx),
            "label_add" => dag::run_label_in(&LabelCommand::Add(from_value(args)?), cx),
            "label_rm" => dag::run_label_in(&LabelCommand::Rm(from_value(args)?), cx),
            "comment" => dag::run_comment_in(&from_value(args)?, cx),
            "ref_add" => ref_cmd::run_in(&RefCommand::Add(from_value(args)?), cx),
            "ref_list" => ref_cmd::run_in(&RefCommand::List(from_value(args)?), cx),
            "app_bind" => app::run_in(&AppCommand::Bind(from_value::<BindArgs>(args)?), cx),
            "app_show" => app::run_in(&AppCommand::Show(from_value::<AppShowArgs>(args)?), cx),
            "guard_enable" => pim_app::closeguard::run_in(
                &pim_app::closeguard::GuardCommand::Enable(from_value(args)?),
                cx,
            ),
            "guard_seal" => pim_app::closeguard::run_in(
                &pim_app::closeguard::GuardCommand::Seal(from_value(args)?),
                cx,
            ),
            "guard_show" => pim_app::closeguard::run_in(
                &pim_app::closeguard::GuardCommand::Show(from_value(args)?),
                cx,
            ),
            "graph_mount" => pim_app::mount::run_in(&from_value(args)?, cx),
            "graph_mounts" => pim_app::mount::run_list_in(&from_value(args)?, cx),
            "namespace_list" => {
                no_args(args)?;
                app::run_namespace_in(&NamespaceCommand::List, cx)
            }
            other => Err(Error::InvalidArgs(format!(
                "unknown verb {other:?} (verbs: {})",
                VERBS.join(", ")
            ))),
        })?;
        Ok(data)
    }

    /// Run the bound app's `[[commands]]` row `command` (a template or a
    /// builtin row) with plain-data arguments; `by` is the acting actor.
    pub fn run(
        &mut self,
        command: &str,
        args: &BTreeMap<String, String>,
        by: Option<&str>,
    ) -> Result<Value> {
        let (data, _human) = self.call(|cx| pim_app::appcmd::run_command(cx, command, args, by))?;
        Ok(data)
    }

    /// Run registry builtin `id` (`readiness`, `gate.resolve`, `gate.show`)
    /// as the bound app enables it: the spec row's `defaults` apply, and a
    /// builtin the bound app does not enable is the CLI's `invalid_args`.
    pub fn builtin(&mut self, id: &str, args: &BTreeMap<String, String>) -> Result<Value> {
        let (data, _human) = self.call(|cx| pim_app::builtins::run_builtin(cx, id, args))?;
        Ok(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn assert_send<T: Send>() {}

    #[test]
    fn pim_is_send() {
        assert_send::<Pim>();
    }

    #[test]
    fn coerce_args_strings_and_bools() {
        let m = coerce_args(json!({"title": "t", "explain": true, "run": false})).unwrap();
        assert_eq!(m["title"], "t");
        assert_eq!(m["explain"], "true");
        assert_eq!(m["run"], "false");
        assert!(coerce_args(Value::Null).unwrap().is_empty());
        for bad in [
            json!({"n": 1}),
            json!({"x": null}),
            json!(["a"]),
            json!("s"),
        ] {
            assert_eq!(coerce_args(bad).unwrap_err().code(), "invalid_args");
        }
    }

    #[test]
    fn open_opts_reject_unknown() {
        let e = OpenOpts::from_value(json!({"bogus": 1})).unwrap_err();
        assert_eq!(e.code(), "invalid_args");
        let o = OpenOpts::from_value(json!({"create": true, "actor": "a"})).unwrap();
        assert!(o.create && !o.raw);
    }

    #[test]
    fn no_args_rejects_keys() {
        no_args(Value::Null).unwrap();
        no_args(json!({})).unwrap();
        assert_eq!(no_args(json!({"x": 1})).unwrap_err().code(), "invalid_args");
    }
}
