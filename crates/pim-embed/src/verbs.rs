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
//! No napi or pyo3 here: pim-cli, pim-node and pim-py all use this module
//! as it is, and pim-embed has no features.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use pim_app::init::InitArgs;
use pim_app::store::{self, GlobalArgs, StoreUri};
use pim_app::{Context, GateCommandPolicy, OpenMode, StoreLocator, from_value};
use pim_core::gate::CommandRunner;
use pim_core::{Error, Result};
use serde::Deserialize;
use serde_json::Value;
use std::sync::Arc;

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
    /// Working directory for store discovery and relative paths; default:
    /// the process's current directory. Gate commands do not use it: they
    /// run in the `gate.resolve` `cwd` argument when given, otherwise in
    /// the process's working directory.
    pub cwd: Option<PathBuf>,
    /// Replica id stamped on new iotas (default: `.pim/pim.json`, else `local`).
    pub replica: Option<String>,
    /// Create the store if it is missing (`OpenMode::Create`); otherwise a
    /// missing store is `not_found`.
    pub create: bool,
    pub sidecar_log: bool,
    pub compress_on_close: bool,
    /// `edn:` stores only: the longest one call on this handle waits for
    /// the store's locks, in whole milliseconds, summed over the call's
    /// acquisitions (default absent: `PIM_EDN_LOCK_TIMEOUT_MS`, else 10
    /// seconds; 0 = one attempt per acquisition). A negative or
    /// fractional value is `invalid_args`. Accepted and without effect on
    /// any other store. One call can be bounded differently with
    /// [`crate::LockBudget`].
    pub lock_timeout_ms: Option<u64>,
    /// Allow `gate.resolve` to execute gate command conditions with the
    /// shell (`sh -c`), as the CLI does. Default `false`: the handle never
    /// spawns a gate command (see [`GateCommandPolicy`]).
    pub gate_commands: bool,
    /// Rust callers only (never deserialized from a binding's options): a
    /// runner that executes gate command conditions instead of the shell.
    /// Takes precedence over `gate_commands`.
    #[serde(skip)]
    pub gate_runner: Option<GateRunner>,
    /// Rust callers only (never deserialized from a binding's options):
    /// the directory holding the bundled `pim-owner` and its manifest.
    /// Default: the loaded native library's directory (see
    /// [`crate::bundle`]). Verified identically either way.
    #[cfg(feature = "ladybug")]
    #[serde(skip)]
    pub owner_dir: Option<PathBuf>,
    /// Rust callers only (never deserialized from a binding's options):
    /// the owner executable a `ladybug:PATH` store auto-starts when no live
    /// owner serves it, used as given and not verified (the CLI passes its
    /// own executable, `<exe> owner serve`). When set, `owner_dir` and the
    /// bundled owner are not consulted. See [`Pim::open`].
    #[cfg(feature = "ladybug")]
    #[serde(skip)]
    pub owner: Option<pim_owner::client::OwnerCommand>,
}

/// A gate-command runner supplied by a Rust embedder ([`OpenOpts::gate_runner`]).
#[derive(Clone)]
pub struct GateRunner(pub Arc<dyn CommandRunner + Send + Sync>);

impl GateRunner {
    /// Wrap `runner`.
    pub fn new(runner: impl CommandRunner + Send + Sync + 'static) -> GateRunner {
        GateRunner(Arc::new(runner))
    }
}

impl std::fmt::Debug for GateRunner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("GateRunner(..)")
    }
}

impl OpenOpts {
    /// The gate-command policy these options select: the supplied runner,
    /// else the shell when `gate_commands` is set, else refuse.
    pub fn gate_command_policy(&self) -> GateCommandPolicy {
        match (&self.gate_runner, self.gate_commands) {
            (Some(r), _) => GateCommandPolicy::Runner(r.0.clone()),
            (None, true) => GateCommandPolicy::Shell,
            (None, false) => GateCommandPolicy::Refuse,
        }
    }

    /// Deserialize from a JSON object (`null` = defaults); `invalid_args`
    /// on an unknown key or a mistyped value.
    pub fn from_value(value: Value) -> Result<OpenOpts> {
        from_value(value)
    }
}

/// Give `locator` the bundled, verified owner when it resolves to a
/// `ladybug:` store `uri` and names no owner, as [`Pim::open`] does. An
/// explicit `--store` with no usable bundle is an error; an implicit
/// (discovered) Ladybug store can still use an already-running owner when a
/// development binding has no verified bundle to launch. Any other store is
/// left without an owner, so an `edn:` call never looks for one.
#[cfg(feature = "ladybug")]
pub(crate) fn attach_bundled_owner(
    locator: &mut StoreLocator,
    uri: &StoreUri,
    owner_dir: Option<&Path>,
) -> Result<()> {
    if matches!(uri, StoreUri::Ladybug(_)) && locator.owner.is_none() {
        let owner = crate::bundle::owner_command(owner_dir);
        locator.owner = if locator.store.is_none() {
            owner.ok()
        } else {
            Some(owner?)
        };
    }
    Ok(())
}

/// Without the Ladybug engine there is no owner: a `ladybug:` store is
/// refused by pim-app's open (`unsupported`), not by a bundle lookup.
#[cfg(not(feature = "ladybug"))]
pub(crate) fn attach_bundled_owner(
    _: &mut StoreLocator,
    _: &StoreUri,
    _: Option<&Path>,
) -> Result<()> {
    Ok(())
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
pub(crate) fn no_args(value: Value) -> Result<()> {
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

pub(crate) fn absolutize(path: &Path, base: &Path) -> PathBuf {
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

    pub(crate) fn new((data, human): (Value, String), receipt: Option<Value>) -> Outcome {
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
    /// `Some(create)` for a handle from [`Pim::open_global`]: the retained
    /// context (non-`edn:` stores) is opened by the first call.
    deferred: Option<bool>,
    /// The bound app's spec from [`Pim::app_commands`], for the open mode of
    /// an app command.
    app_spec: Option<pim_core::appspec::AppSpec>,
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
            "readiness" => {
                coerce_args(args).and_then(|a| crate::ops::builtin_in(&mut cx, "readiness", &a))
            }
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
                    crate::ops::app_command_in(&mut cx, "run", &a, None)
                })
            }
            _ => read_verb(name, args, &mut cx),
        };
        cx.locator.namespace = previous;
        result.map(|r| r.0)
    }
}

/// The read-session queries: generic read verbs through the same internal
/// functions as the handle's verbs, and `ref_show`.
fn read_verb(name: &str, args: Value, cx: &mut Context) -> Result<(Value, String)> {
    match name {
        "node_show" | "node_list" | "ref_list" | "graph_mounts" | "guard_show" => {
            crate::ops::decode_verb(name, args)?.run_in(cx)
        }
        "ref_show" => crate::ops::ref_show_in(&from_value(args)?, cx),
        _ => Err(Error::InvalidArgs(format!("unknown read verb {name:?}"))),
    }
}

impl Pim {
    /// Capture one EDN view using this handle's namespace and resolution options.
    pub fn read_session(&mut self) -> Result<ReadSession> {
        self.last_command = None;
        let _budget = pim_app::edn::LockBudget::enter(None);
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
            pim_app::edn::lock_wait(self.locator.lock_timeout_ms)?,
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
        let gate_commands = opts.gate_command_policy();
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
            #[cfg(feature = "ladybug")]
            owner: opts.owner,
            sidecar_log: opts.sidecar_log,
            compress_on_close: opts.compress_on_close,
            lock_timeout_ms: opts.lock_timeout_ms,
            gate_commands,
        };
        #[cfg(feature = "ladybug")]
        let owner_dir = opts.owner_dir;
        #[cfg(not(feature = "ladybug"))]
        let owner_dir: Option<PathBuf> = None;
        Pim::open_located(locator, cwd, opts.create, owner_dir.as_deref(), false)
    }

    /// Open the store the CLI's global options `global` select from `cwd`,
    /// as the CLI resolves it: `--store`, else `.pim/pim.json`, else
    /// discovery, with the namespace, `--app` binding check, replica, raw
    /// mode, actor, sidecar log and compress-on-close of `global`. A refused
    /// locator is refused here as [`crate::front::refused_store`] reports it.
    /// `create` opens in create mode. `global.owner` is the owner command
    /// (see [`Pim::open`] for the default when it is `None`). `global.actor`
    /// is used as given: pass [`crate::front::env_actor`] for the CLI's
    /// environment default. `global.compress_on_close` is checked (refused
    /// off `edn:`) but not performed by the handle: the front end calls
    /// [`crate::front::compress_on_close`] once the command is done.
    ///
    /// The store is resolved here and opened by the first call, in that
    /// call's mode (create when `create` is set), as the CLI opens it once
    /// per command: nothing is opened or created by `open_global` itself.
    pub fn open_global(global: GlobalArgs, cwd: &Path, create: bool) -> Result<Pim> {
        let cwd = absolutize(cwd, &std::env::current_dir()?);
        Pim::open_located(global, cwd, create, None, true)
    }

    fn open_located(
        mut locator: StoreLocator,
        cwd: PathBuf,
        create: bool,
        owner_dir: Option<&Path>,
        deferred: bool,
    ) -> Result<Pim> {
        let _budget = pim_app::edn::LockBudget::enter(None);
        let mode = if create {
            OpenMode::Create
        } else {
            OpenMode::ReadOnly
        };
        // Resolve before probing the bundled owner. Pin the selected store so a
        // concurrent config or directory change cannot switch backends at open.
        let local = store::find_local_config(&cwd)?;
        let (uri, source) = store::resolve_uri(&locator, &cwd, local.as_ref())?;
        attach_bundled_owner(&mut locator, &uri, owner_dir)?;
        let mut pim = Pim {
            retained: None,
            locator,
            store_uri: uri.to_string(),
            uri,
            source,
            cwd,
            last_command: None,
            deferred: None,
            app_spec: None,
        };
        if deferred {
            pim.deferred = Some(create);
            return Ok(pim);
        }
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
    pub(crate) fn call_with<T>(
        &mut self,
        mode: OpenMode,
        needs_writer: impl FnOnce(&Context) -> bool,
        f: impl FnOnce(&mut Context) -> Result<T>,
    ) -> Result<(T, Option<Value>)> {
        // One lock-wait budget for the reader open, the writer open and
        // compress-on-close of this call.
        let _budget = pim_app::edn::LockBudget::enter(None);
        // pim-app records the receipt in a thread-local of the thread that
        // committed; `f` runs on this thread, so clear before and take after.
        pim_app::clear_last_receipt();
        self.last_command = None;
        if self.retained.is_none()
            && !matches!(self.uri, StoreUri::Edn(_))
            && let Some(create) = self.deferred
        {
            // `open_global`: the first call opens the retained context.
            let mode = if create { OpenMode::Create } else { mode };
            let cx = self.open_context(mode, store::find_local_config(&self.cwd)?)?;
            self.retained = Some(cx);
        }
        let out = match &mut self.retained {
            Some(cx) => f(cx),
            None => {
                let local = store::find_local_config(&self.cwd)?;
                let mode = if self.deferred == Some(true) {
                    OpenMode::Create
                } else {
                    mode
                };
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

    /// Compress-on-close after a successful call, for a handle from
    /// [`Pim::open`]. A handle from [`Pim::open_global`] leaves it to the
    /// front end ([`crate::front::compress_on_close`]), which compresses
    /// once per command, as the CLI does. Both go through
    /// [`crate::front::compress_on_close`].
    pub(crate) fn compress_after_success(&self) {
        if self.deferred.is_none()
            && self.locator.compress_on_close
            && matches!(self.uri, StoreUri::Edn(_))
            && let Err(e) = crate::front::compress_on_close(&self.locator, &self.cwd)
        {
            eprintln!("warning: --compress-on-close: the store was not compressed: {e}");
        }
    }

    /// JSON entry for [`Pim::compress_with`]: `args` = `{path?, log?,
    /// redact-value?, redact-values-file?}`.
    pub fn compress(&mut self, args: Value) -> Result<Outcome> {
        self.last_command = None;
        let args: pim_app::compress::CompressArgs = from_value(args)?;
        self.compress_with(args)
    }

    /// JSON entry for [`Pim::batch_ops`]: `ops` = an array of
    /// `{verb, args?, by?}`.
    pub fn batch(&mut self, ops: Value) -> Result<Outcome> {
        self.last_command = None;
        let ops = pim_app::batch::parse_ops_value(ops)?;
        self.batch_ops(&ops)
    }

    /// `pim init --app <app>` in `dir` (relative to the handle's `cwd`):
    /// import `app` (a shipped name or a `file:` DSN for an EDN app definition under `dir`), create and
    /// bind the handle's namespace and make it the default. Writes
    /// `.pim/pim.json` under `dir` only when the CLI would (not inside a Git
    /// repository using the discovered shared store). `args` = `{force?: bool, by?: string}`.
    ///
    /// JSON entry for [`Pim::init_with`], as one command
    /// ([`crate::InitCommit::OneCommand`]).
    pub fn init(&mut self, dir: &str, app: &str, args: Value) -> Result<Outcome> {
        let args: InitArgs = from_value(args)?;
        self.init_with(
            Path::new(dir),
            Some(app),
            &args,
            crate::InitCommit::OneCommand,
        )
    }

    /// Run generic verb `name` (one of [`VERBS`]) with its JSON argument
    /// object: the JSON entry for the typed functions ([`Pim::node`],
    /// [`Pim::edge`], [`Pim::label`], [`Pim::comment`], [`Pim::refs`],
    /// [`Pim::app`], [`Pim::namespaces`], [`Pim::mount`], [`Pim::mounts`]).
    pub fn verb(&mut self, name: &str, args: Value) -> Result<Outcome> {
        self.last_command = None;
        let verb = crate::ops::decode_verb(name, args)?;
        self.run_verb(&verb)
    }

    /// The open store's identity and head: `{backend, store_id, journal_id,
    /// head, seq}` (no CLI command; see [`pim_app::graph::store_identity`]
    /// for the per-backend shapes and null fields). `backend` is the store
    /// URI's scheme (`edn`, `offline`, `ladybug`, `ladybug-memory`).
    ///
    /// - `edn:` / `offline:` over an EDN file: `head` is a hash string and
    ///   `seq` the last committed command's number; `journal_id` is the
    ///   chain's genesis head (distinct from `store_id`).
    /// - `ladybug:` / `ladybug-memory:`: `head` is `{sequence, id}` and `seq`
    ///   equals `head.sequence`.
    ///
    /// A read: it writes nothing, takes no lock beyond the store's read and
    /// issues no receipt. Like every call, it clears [`Pim::last_command`],
    /// so read the receipt of a write before calling this.
    pub fn store_identity(&mut self) -> Result<Value> {
        self.last_command = None;
        let _budget = pim_app::edn::LockBudget::enter(None);
        if matches!(self.uri, StoreUri::Edn(_) | StoreUri::Offline(_)) {
            // Read the file directly: no context, no replay.
            return pim_app::graph::store_identity_with(
                &self.uri,
                None,
                self.locator.lock_timeout_ms,
            );
        }
        let uri = self.uri.clone();
        self.call_with(
            OpenMode::ReadOnly,
            |_| false,
            |cx| pim_app::graph::store_identity(&uri, Some(&cx.handle.opened)),
        )
        .map(|(v, _)| v)
    }

    /// Clear [`Pim::last_command`], as every handle call does first. A
    /// front end calls it when a call fails before it reaches the handle
    /// (its own argument parsing), so that call too leaves no receipt.
    pub fn clear_last_command(&mut self) {
        self.last_command = None;
    }

    pub(crate) fn absolute(&self, path: &Path) -> PathBuf {
        absolutize(path, &self.cwd)
    }

    pub(crate) fn uri(&self) -> &StoreUri {
        &self.uri
    }

    pub(crate) fn locator(&self) -> &StoreLocator {
        &self.locator
    }

    pub(crate) fn cwd(&self) -> &Path {
        &self.cwd
    }

    /// Run `f` with the handle's `--app` binding check off (`pim init`:
    /// `--app` names the spec to import), on the per-call and the retained
    /// context alike. Afterwards the retained context gets the handle's
    /// `--app` back, including a context `f` opened (the first call on an
    /// [`Pim::open_global`] handle).
    pub(crate) fn without_app_check<T>(&mut self, f: impl FnOnce(&mut Pim) -> T) -> T {
        let app = self.locator.app.take();
        if let Some(cx) = self.retained.as_mut() {
            cx.locator.app = None;
        }
        let out = f(self);
        if let Some(cx) = self.retained.as_mut() {
            cx.locator.app.clone_from(&app);
        }
        self.locator.app = app;
        out
    }

    pub(crate) fn app_call(
        &mut self,
        name: &str,
        builtin: bool,
        args: &BTreeMap<String, String>,
        run: impl FnOnce(&mut Context) -> Result<(Value, String)>,
    ) -> Result<Outcome> {
        let row_mode = |spec: &pim_core::appspec::AppSpec| {
            let row = spec.commands.iter().find(|row| {
                if builtin {
                    row.builtin.as_deref() == Some(name)
                } else {
                    row.name == name
                }
            })?;
            Some(pim_app::appcmd::open_mode(row, args))
        };
        // The spec the front end resolved ([`Pim::app_commands`]) gives the
        // row's mode without an open; otherwise read it under the reader
        // lock and reopen under the writer lock when the row writes.
        let (out, receipt) = match self.app_spec.as_ref().and_then(row_mode) {
            Some(mode) => self.call_with(mode, |_| false, run)?,
            None => {
                let needs_writer = |cx: &Context| {
                    cx.resolve()
                        .ok()
                        .and_then(|r| r.spec)
                        .as_ref()
                        .and_then(row_mode)
                        == Some(OpenMode::Existing)
                };
                self.call_with(OpenMode::ReadOnly, needs_writer, run)?
            }
        };
        Ok(Outcome::new(out, receipt))
    }

    /// The bound app's spec, whose `commands` a front end adds to its
    /// command tree before parsing arguments (see
    /// [`crate::front::app_commands`]). The handle keeps it, so a following
    /// [`Pim::run`] or [`Pim::builtin`] opens an `edn:` store once, in the
    /// row's mode; the row itself is still resolved inside the command's
    /// transaction.
    pub fn app_commands(
        &mut self,
    ) -> std::result::Result<pim_core::appspec::AppSpec, pim_app::appcmd::Unresolved> {
        let _budget = pim_app::edn::LockBudget::enter(None);
        let spec = pim_app::appcmd::resolve_commands_typed(&self.locator, &self.cwd)?;
        self.app_spec = Some(spec.clone());
        Ok(spec)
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
