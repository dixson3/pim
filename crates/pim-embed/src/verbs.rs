//! [`Pim`]: the binding-neutral handle over `pim-app` (plan-005 Epic 2).
//!
//! One handle = one opened [`Context`] (store, namespace, actor, `raw`,
//! `cwd`). Every method that executes a command takes plain data and
//! returns an [`Outcome`]: the envelope `data` value the CLI's `--json`
//! would print, the human rendering the CLI would print without `--json`,
//! and the durable receipt of the command when the call committed one.
//! Errors are [`pim_core::Error`]s, which a binding shapes as
//! `[code] message`.
//!
//! Receipts: only journal-authority LadybugDB stores issue one
//! (`ladybug:` through its owner, and `ladybug-memory:`). An `edn:` store
//! and `offline:` inspection commit through pim-core's journal-less store,
//! whose commit report carries no receipt, so [`Outcome::receipt`] is
//! always `None` there (the capability manifest's `receipts` flag says the
//! same per backend). A read, or a call that fails, returns no receipt.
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
use pim_app::store::{self, GlobalArgs, StoreUri};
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
    pub sidecar_log: bool,
    pub compress_on_close: bool,
    /// Rust callers only (never deserialized from a binding's options):
    /// the directory holding the bundled `pim-owner` and its manifest.
    /// Default: the loaded native library's directory (see
    /// [`crate::bundle`]). Verified identically either way.
    #[serde(skip)]
    pub owner_dir: Option<PathBuf>,
    /// Rust callers only (never deserialized from a binding's options):
    /// the owner executable a `ladybug:PATH` store auto-starts when no live
    /// owner serves it, used as given and not verified (the CLI passes its
    /// own executable, `<exe> owner serve`). When set, `owner_dir` and the
    /// bundled owner are not consulted. See [`Pim::open`].
    #[serde(skip)]
    pub owner: Option<pim_owner::client::OwnerCommand>,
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

/// What one handle call that executes a command returned.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Outcome {
    /// The envelope `data` value (what the CLI's `--json` prints as `data`).
    pub data: Value,
    /// The human rendering pim-app produced for this call (what the CLI
    /// prints without `--json`).
    pub human: String,
    /// The durable receipt of the command this call committed (the CLI
    /// envelope's `command` member, the same value [`Pim::last_command`]
    /// reports afterwards), or `None` when the call committed nothing
    /// durable: a read, or a store that issues no receipts (`edn:`,
    /// `offline:`).
    pub receipt: Option<Value>,
}

impl Outcome {
    /// The success envelope the CLI prints with `--json` for this call:
    /// `data`, and the receipt as its `command` member when there is one.
    pub fn envelope(&self) -> pim_app::envelope::Envelope {
        let mut env = pim_app::envelope::Envelope::success(&self.data);
        if let pim_app::envelope::Envelope::Success { command, .. } = &mut env {
            command.clone_from(&self.receipt);
        }
        env
    }

    fn new((data, human): (Value, String), receipt: Option<Value>) -> Outcome {
        Outcome {
            data,
            human,
            receipt,
        }
    }
}

/// An open pim store handle over `pim-app`: the envelope mirror.
pub struct Pim {
    // EDN commands open their own context so idle clients hold no lock.
    retained: Option<Context>,
    locator: StoreLocator,
    uri: StoreUri,
    source: store::StoreSource,
    cwd: PathBuf,
    store_uri: String,
    /// Durable receipt of the last command this handle committed on a
    /// journal-authority store ([`Pim::last_command`]).
    last_command: Option<Value>,
}

/// Binding-neutral read handle. Only the fixed query set below can access its context.
pub struct ReadSession {
    context: std::sync::Mutex<Context>,
    cursor: Value,
}

impl ReadSession {
    pub fn cursor(&self) -> Value {
        self.cursor.clone()
    }

    pub fn execute(&self, name: &str, mut args: Value) -> Result<Value> {
        let mut cx = self
            .context
            .lock()
            .map_err(|_| Error::Internal("read session lock poisoned".into()))?;
        let previous = cx.locator.namespace.clone();
        if let Some(fields) = args.as_object_mut()
            && let Some(namespace) = fields.remove("namespace")
        {
            if name == "graph_mounts" {
                if fields.insert("in".into(), namespace).is_some() {
                    return Err(Error::InvalidArgs(
                        "supply only one mount namespace filter".into(),
                    ));
                }
            } else {
                cx.locator.namespace = Some(from_value(namespace)?);
            }
        }
        let result = match name {
            "readiness" => coerce_args(args)
                .and_then(|a| pim_app::builtins::run_builtin(&mut cx, "readiness", &a)),
            "rounds" | "invocations" | "run_ready" | "run_show" => {
                coerce_args(args).and_then(|mut a| {
                    let op = name.strip_prefix("run_").unwrap_or(name);
                    if a.insert("op".into(), op.into()).is_some() {
                        return Err(Error::InvalidArgs(format!(
                            "{name} does not accept an op argument"
                        )));
                    }
                    let run = pim_app::appcmd::resolve_command(&mut cx, "run")?;
                    if run.builtin.as_deref() != Some("process") {
                        return Err(Error::InvalidArgs(
                            "read session command 'run' must use the process builtin".into(),
                        ));
                    }
                    pim_app::appcmd::run(&run, &a, None, &mut cx)
                })
            }
            _ => read_verb(name, args, &mut cx),
        };
        cx.locator.namespace = previous;
        result.map(|r| r.0)
    }
}

fn read_verb(name: &str, args: Value, cx: &mut Context) -> Result<(Value, String)> {
    use pim_app::{closeguard, mount, node, ref_cmd};
    match name {
        "node_show" => node::run_in(&NodeCommand::Show(from_value(args)?), cx),
        "node_list" => node::run_in(&NodeCommand::List(from_value(args)?), cx),
        "ref_list" => ref_cmd::run_in(&RefCommand::List(from_value(args)?), cx),
        "ref_show" => ref_cmd::show_in(&from_value(args)?, cx),
        "graph_mounts" => mount::run_list_in(&from_value(args)?, cx),
        "guard_show" => closeguard::run_in(&closeguard::GuardCommand::Show(from_value(args)?), cx),
        _ => Err(Error::InvalidArgs(format!("unknown read verb {name:?}"))),
    }
}

impl Pim {
    /// Capture one EDN view using this handle's namespace and resolution options.
    pub fn read_session(&mut self) -> Result<ReadSession> {
        self.last_command = None;
        let StoreUri::Edn(path) = &self.uri else {
            return Err(Error::Unsupported(
                "read sessions require an edn: store".into(),
            ));
        };
        let local = store::find_local_config(&self.cwd)?;
        let replica = store::resolved_replica(&self.locator, local.as_ref());
        let view = pim_app::edn::ReadSession::open(
            path,
            pim_core::ReplicaId::new(&replica),
            pim_app::edn::lock_timeout_from_env()?,
        )?;
        let cursor = serde_json::json!({"store_id":view.store_id,"head":view.head,"seq":view.seq});
        let handle = store::StoreHandle {
            opened: store::Opened::EdnSnapshot {
                store: view.into_store(),
                captured_at_ms: pim_core::gate::now_ms(),
            },
            uri: self.uri.clone(),
            source: self.source,
            replica,
            local,
        };
        Ok(ReadSession {
            context: std::sync::Mutex::new(Context::from_handle(&self.locator, &self.cwd, handle)?),
            cursor,
        })
    }
    /// Open the store `store` (as `--store`: `ladybug:DIR` = a persistent
    /// LadybugDB store served by its per-store owner, `ladybug-memory:` =
    /// a store owned by this handle, `edn:PATH` = a store kept in the EDN
    /// file PATH and opened per call,
    /// `offline:PATH` = read-only inspection,
    /// empty = discover from `cwd` like the CLI; the retired `git:` scheme
    /// is refused as `unsupported`) on `namespace` (default: the
    /// store's default namespace).
    ///
    /// A persistent LadybugDB store is always reached through its owner,
    /// auto-started when no live owner serves the store (never a `PATH`
    /// lookup). The owner is [`OpenOpts::owner`] when the caller supplies
    /// one (used as given, not verified). Otherwise it is the bundled,
    /// verified `pim-owner` of a binding package, in [`OpenOpts::owner_dir`]
    /// or next to the loaded native library; a missing or mismatched bundled
    /// owner is then an error before anything is opened. A Rust embedder that
    /// is neither the CLI nor a binding package ships no bundle, so to open a
    /// `ladybug:` store it supplies `owner`: an absolute path to an
    /// executable that serves the owner protocol (`pim owner serve`, or
    /// `pim-owner serve`), built from the same engine.
    pub fn open(store: &str, namespace: Option<&str>, opts: OpenOpts) -> Result<Pim> {
        let here = std::env::current_dir()?;
        let cwd = match opts.cwd {
            Some(c) => absolutize(&c, &here),
            None => here,
        };
        let locator = StoreLocator {
            store: (!store.is_empty()).then(|| store.to_string()),
            namespace: namespace.map(str::to_string),
            app: None,
            replica: opts.replica,
            raw: opts.raw,
            actor: opts.actor,
            owner: opts.owner,
            sidecar_log: opts.sidecar_log,
            compress_on_close: opts.compress_on_close,
        };
        Pim::open_located(locator, cwd, opts.create, opts.owner_dir.as_deref())
    }

    /// Open the store the CLI's global options `global` select from `cwd`,
    /// as the CLI resolves it: `--store`, else `.pim/pim.json`, else
    /// discovery, with the namespace, `--app` binding check, replica, raw
    /// mode, actor, sidecar log and compress-on-close of `global`. A refused
    /// locator is refused here as [`crate::front::refused_store`] reports it.
    /// `create` opens in create mode. `global.owner` is the owner command
    /// (see [`Pim::open`] for the default when it is `None`). `global.actor`
    /// is used as given: pass [`crate::front::env_actor`] for the CLI's
    /// environment default.
    pub fn open_global(global: GlobalArgs, cwd: &Path, create: bool) -> Result<Pim> {
        let cwd = absolutize(cwd, &std::env::current_dir()?);
        Pim::open_located(global, cwd, create, None)
    }

    fn open_located(
        mut locator: StoreLocator,
        cwd: PathBuf,
        create: bool,
        owner_dir: Option<&Path>,
    ) -> Result<Pim> {
        let mode = if create {
            OpenMode::Create
        } else {
            OpenMode::ReadOnly
        };
        // Resolve before probing the bundled owner. Pin the selected store so a
        // concurrent config or directory change cannot switch backends at open.
        let local = store::find_local_config(&cwd)?;
        let (uri, source) = store::resolve_uri(&locator, &cwd, local.as_ref())?;
        if matches!(uri, StoreUri::Ladybug(_)) && locator.owner.is_none() {
            let owner = crate::bundle::owner_command(owner_dir);
            // An implicit Ladybug store can also use an already-running owner
            // when a development binding has no verified bundle to launch.
            locator.owner = if locator.store.is_none() {
                owner.ok()
            } else {
                Some(owner?)
            };
        }
        let mut pim = Pim {
            retained: None,
            locator,
            store_uri: uri.to_string(),
            uri,
            source,
            cwd,
            last_command: None,
        };
        let cx = pim.open_context(mode, local)?;
        if !matches!(pim.uri, StoreUri::Edn(_)) {
            pim.retained = Some(cx);
        }
        Ok(pim)
    }

    // Bind the resolved PathBuf to this handle. Its display string is for
    // client output only: on Unix, formatting a path may replace bytes.
    fn open_context(&self, mode: OpenMode, local: Option<store::FoundConfig>) -> Result<Context> {
        let handle =
            store::open_resolved(&self.locator, mode, local, (self.uri.clone(), self.source))?;
        Context::from_handle(&self.locator, &self.cwd, handle)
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

    /// Run `f` as one front-end call on the handle's context, recording its
    /// receipt for [`Pim::last_command`]. A raw path for Rust callers and
    /// tests: `f` returns what it likes, so the receipt is reported only
    /// through [`Pim::last_command`]; the typed methods return it in their
    /// [`Outcome`].
    pub fn call<T>(&mut self, f: impl FnOnce(&mut Context) -> Result<T>) -> Result<T> {
        self.call_with(OpenMode::Existing, |_| false, f)
            .map(|(v, _)| v)
    }

    // App commands are resolved under the reader lock. If the selected row
    // writes, release that lock and resolve/execute again under the writer lock.
    fn call_with<T>(
        &mut self,
        mode: OpenMode,
        needs_writer: impl FnOnce(&Context) -> bool,
        f: impl FnOnce(&mut Context) -> Result<T>,
    ) -> Result<(T, Option<Value>)> {
        // pim-app records the receipt in a thread-local of the thread that
        // committed; `f` runs on this thread, so clear before and take after.
        pim_app::clear_last_receipt();
        self.last_command = None;
        let out = match &mut self.retained {
            Some(cx) => f(cx),
            None => {
                let local = store::find_local_config(&self.cwd)?;
                let mut cx = self.open_context(mode, local)?;
                if needs_writer(&cx) {
                    drop(cx);
                    cx = self
                        .open_context(OpenMode::Existing, store::find_local_config(&self.cwd)?)?;
                }
                f(&mut cx)
            }
        };
        let receipt = pim_app::take_last_receipt();
        let out = out?;
        let receipt = receipt.as_ref().map(pim_app::envelope::receipt_json);
        self.last_command = receipt.clone();
        self.compress_after_success();
        Ok((out, receipt))
    }

    /// The store URI (the envelope `store` field).
    pub fn store_uri(&self) -> &str {
        &self.store_uri
    }

    /// The namespace this handle was opened on, if one was given.
    pub fn namespace(&self) -> Option<&str> {
        self.retained
            .as_ref()
            .map_or(&self.locator, |cx| &cx.locator)
            .namespace
            .as_deref()
    }

    fn compress_after_success(&self) {
        if self.locator.compress_on_close
            && let StoreUri::Edn(path) = &self.uri
            && path.exists()
            && let Err(e) = pim_app::edn::lock_timeout_from_env()
                .and_then(|timeout| pim_app::edn::compress(path, timeout, None))
        {
            eprintln!("warning: --compress-on-close: the store was not compressed: {e}");
        }
    }

    /// `pim compress` on the handle's `edn:` file (or `args.path`). It
    /// rewrites the file and commits no command, so the receipt is `None`.
    pub fn compress(&mut self, args: Value) -> Result<Outcome> {
        self.last_command = None;
        let mut args: pim_app::compress::CompressArgs = from_value(args)?;
        if args.path.is_none() {
            store::check_edn_only("pim compress", &self.uri)?;
            args.path = Some(self.uri.path().to_path_buf());
        }
        let out = pim_app::compress::run(&args, &self.locator, &self.cwd)?;
        self.compress_after_success();
        Ok(Outcome::new(out, None))
    }

    /// `pim batch`: the operations run as one command.
    pub fn batch(&mut self, ops: Value) -> Result<Outcome> {
        self.last_command = None;
        let ops = pim_app::batch::parse_ops_value(ops)?;
        let (out, receipt) = self.call_with(
            OpenMode::Existing,
            |_| false,
            |cx| pim_app::batch::run_in(&ops, cx),
        )?;
        Ok(Outcome::new(out, receipt))
    }

    /// `pim init --app <app>` in `dir` (relative to the handle's `cwd`):
    /// import `app` (a shipped name or a `file:` DSN for an EDN app definition under `dir`), create and
    /// bind the handle's namespace and make it the default. Writes
    /// `.pim/pim.json` under `dir` only when the CLI would (not inside a Git
    /// repository using the discovered shared store). `args` = `{force?: bool, by?: string}`.
    pub fn init(&mut self, dir: &str, app: &str, args: Value) -> Result<Outcome> {
        let args: InitArgs = from_value(args)?;
        let dir = absolutize(Path::new(dir), &self.cwd);
        // `pim init` opens its store in create mode.
        let (out, receipt) = self.call_with(
            OpenMode::Create,
            |_| false,
            |cx| pim_app::init::run_in(cx, &dir, Some(app), &args),
        )?;
        Ok(Outcome::new(out, receipt))
    }

    /// Run generic verb `name` (one of [`VERBS`]) with its JSON argument
    /// object.
    pub fn verb(&mut self, name: &str, args: Value) -> Result<Outcome> {
        use pim_app::{app, dag, node, ref_cmd};
        let mode = match name {
            "node_show" | "node_list" | "edge_list" | "ref_list" | "app_show"
            | "namespace_list" | "graph_mounts" | "guard_show" => OpenMode::ReadOnly,
            _ => OpenMode::Existing,
        };
        let (out, receipt) = self.call_with(
            mode,
            |_| false,
            |cx| match name {
                "node_create" => node::run_in(&NodeCommand::Create(from_value(args)?), cx),
                "node_show" | "node_list" | "ref_list" | "graph_mounts" | "guard_show" => {
                    read_verb(name, args, cx)
                }
                "node_update" => node::run_in(&NodeCommand::Update(from_value(args)?), cx),
                "node_close" => node::run_in(&NodeCommand::Close(from_value(args)?), cx),
                "node_reopen" => node::run_in(&NodeCommand::Reopen(from_value(args)?), cx),
                "node_rm" => node::run_in(&NodeCommand::Rm(from_value(args)?), cx),
                "edge_add" => dag::run_edge_in(&EdgeCommand::Add(from_value(args)?), cx),
                "edge_rm" => dag::run_edge_in(&EdgeCommand::Rm(from_value(args)?), cx),
                "edge_list" => dag::run_edge_in(&EdgeCommand::List(from_value(args)?), cx),
                "label_add" => dag::run_label_in(&LabelCommand::Add(from_value(args)?), cx),
                "label_rm" => dag::run_label_in(&LabelCommand::Rm(from_value(args)?), cx),
                "comment" => dag::run_comment_in(&from_value(args)?, cx),
                "ref_add" => ref_cmd::run_in(&RefCommand::Add(from_value(args)?), cx),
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
                "graph_mount" => pim_app::mount::run_in(&from_value(args)?, cx),
                "namespace_list" => {
                    no_args(args)?;
                    app::run_namespace_in(&NamespaceCommand::List, cx)
                }
                other => Err(Error::InvalidArgs(format!(
                    "unknown verb {other:?} (verbs: {})",
                    VERBS.join(", ")
                ))),
            },
        )?;
        Ok(Outcome::new(out, receipt))
    }

    fn app_call(
        &mut self,
        name: &str,
        builtin: bool,
        args: &BTreeMap<String, String>,
        run: impl FnOnce(&mut Context) -> Result<(Value, String)>,
    ) -> Result<Outcome> {
        let needs_writer = |cx: &Context| {
            cx.resolve().ok().and_then(|r| r.spec).and_then(|spec| {
                let row = spec.commands.iter().find(|row| {
                    if builtin {
                        row.builtin.as_deref() == Some(name)
                    } else {
                        row.name == name
                    }
                })?;
                Some(pim_app::appcmd::open_mode(row, args))
            }) == Some(OpenMode::Existing)
        };
        let (out, receipt) = self.call_with(OpenMode::ReadOnly, needs_writer, run)?;
        Ok(Outcome::new(out, receipt))
    }

    /// Run the bound app's `[[commands]]` row `command` (a template or a
    /// builtin row) with plain-data arguments; `by` is the acting actor.
    pub fn run(
        &mut self,
        command: &str,
        args: &BTreeMap<String, String>,
        by: Option<&str>,
    ) -> Result<Outcome> {
        self.app_call(command, false, args, |cx| {
            pim_app::appcmd::run_command(cx, command, args, by)
        })
    }

    /// Run registry builtin `id` (`readiness`, `gate.resolve`, `gate.show`)
    /// as the bound app enables it: the spec row's `defaults` apply, and a
    /// builtin the bound app does not enable is the CLI's `invalid_args`.
    pub fn builtin(&mut self, id: &str, args: &BTreeMap<String, String>) -> Result<Outcome> {
        self.app_call(id, true, args, |cx| {
            pim_app::builtins::run_builtin(cx, id, args)
        })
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
    fn read_session_rejects_mutating_verbs_and_process_op_overrides() {
        let dir = tempfile::tempdir().unwrap();
        let uri = format!("edn:{}", dir.path().join("test.edn").display());
        let options = OpenOpts::from_value(json!({"create": true})).unwrap();
        let mut live = Pim::open(&uri, Some("work"), options).unwrap();
        let session = live.read_session().unwrap();
        for (name, args) in [
            ("node_create", json!({})),
            ("gate.resolve", json!({"run": true})),
            ("compress", json!({})),
            ("run_show", json!({"target": "a", "op": "start"})),
        ] {
            assert_eq!(
                session.execute(name, args).unwrap_err().code(),
                "invalid_args"
            );
        }
        assert_eq!(live.read_session().unwrap().cursor(), session.cursor());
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
