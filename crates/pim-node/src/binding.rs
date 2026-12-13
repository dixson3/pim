//! The napi-rs classes exported to JavaScript: [`Pim`] (the envelope mirror
//! over `pim-app`), [`ReadSession`] (a captured EDN view) and [`PimStore`]
//! (the original low-level API).
//!
//! The methods forward to [`pim_embed`] and map a
//! `pim_core::Error` to a JS `Error` whose message is `[code] message`.
//!
//! [`doc`] (a module function, no store) runs a PIM EDN document operation
//! through [`pim_embed::doc`]. Its errors are JS `Error`s whose message
//! is `[code] message`, with `code` (the envelope code), `details` (the
//! CLI envelope's `details`) and `exitCode` set on them.

use napi::Env;
use napi::bindgen_prelude::{Error, Result, Status};
use napi_derive::napi;
use serde_json::Value;

use pim_embed::{self as facade, DocError, Facade, OpenOpts};

fn to_napi(e: pim_core::Error) -> Error {
    let status = match e.untagged() {
        pim_core::Error::InvalidArgs(_) | pim_core::Error::AppSpecViolation { .. } => {
            Status::InvalidArg
        }
        _ => Status::GenericFailure,
    };
    Error::new(status, format!("[{}] {e}", e.code()))
}

/// The original low-level store handle (raw mutations, point reads,
/// queries) over LadybugDB: `":memory:"` is owned by this handle; a
/// directory path (or `ladybug:PATH`) is a persistent store reached through
/// its owner (the package's bundled, verified `pim-owner`).
#[napi]
pub struct PimStore {
    inner: Facade,
}

#[napi]
impl PimStore {
    /// Open (or create) a store at `path` (`":memory:"` for in-memory, a
    /// directory or `ladybug:DIR` for a persistent owner-served store).
    /// `replica` (this handle's writer replica) and `namespace` default to
    /// `"local"`.
    #[napi(factory)]
    pub fn open(path: String, replica: Option<String>, namespace: Option<String>) -> Result<Self> {
        let inner =
            Facade::open(&path, replica.as_deref(), namespace.as_deref()).map_err(to_napi)?;
        Ok(PimStore { inner })
    }

    #[napi]
    pub fn close(&mut self) {
        self.inner.close();
    }

    /// The default namespace of this handle.
    #[napi(getter)]
    pub fn namespace(&self) -> String {
        self.inner.namespace().to_owned()
    }

    /// Backend name (`ladybug`).
    #[napi(getter)]
    pub fn backend(&self) -> String {
        self.inner.backend().to_owned()
    }

    /// Apply an array of mutations atomically; returns `{created, iotas}`.
    #[napi]
    pub fn apply(&mut self, mutations: Value, namespace: Option<String>) -> Result<Value> {
        self.inner
            .apply(&mutations, namespace.as_deref())
            .map_err(to_napi)
    }

    /// Create one node of `kind` with optional `props`; returns its id.
    #[napi]
    pub fn create(
        &mut self,
        kind: String,
        props: Option<Value>,
        namespace: Option<String>,
    ) -> Result<String> {
        self.inner
            .create(&kind, props.as_ref(), namespace.as_deref())
            .map_err(to_napi)
    }

    /// Fetch a node by its 64-hex id, or `null`.
    #[napi]
    pub fn get(&self, id: String) -> Result<Option<Value>> {
        self.inner.get(&id).map_err(to_napi)
    }

    /// Query nodes: `{kind?, status?, label?, ids?, props?, limit?}` -> Node[],
    /// in id order. Every given key must match; any other key is refused
    /// (`invalid_args`) and `null` means absent. Every `props` entry must
    /// equal the stored property by JSON equality with no coercion (`1` does
    /// not match `"1"`); `null` matches a property that is unset or null.
    #[napi]
    pub fn query(&self, query: Option<Value>, namespace: Option<String>) -> Result<Value> {
        self.inner
            .query(query.as_ref(), namespace.as_deref())
            .map_err(to_napi)
    }
}

/// Options for [`Pim::open`].
#[napi(object)]
#[derive(Debug, Clone, Default)]
pub struct OpenOptions {
    /// Default actor when a verb gets no `by` (the CLI's `$PIM_ACTOR`).
    pub actor: Option<String>,
    /// Bypass AppSpec validation; the actor is recorded as `raw:<actor>`.
    pub raw: Option<bool>,
    /// Working directory (discovery, relative paths). Gate commands do not
    /// use it: they run in the `gate.resolve` `cwd` argument when given,
    /// otherwise in the process's working directory.
    pub cwd: Option<String>,
    /// Replica id stamped on new iotas.
    pub replica: Option<String>,
    /// Create the store if it is missing (else a missing store is `not_found`).
    pub create: Option<bool>,
    pub sidecar_log: Option<bool>,
    pub compress_on_close: Option<bool>,
    /// Allow `gate.resolve` to execute gate command conditions with the
    /// shell, as the CLI does. Default `false`: no gate command is spawned;
    /// `run: true` throws `[unsupported]` (details on `lastError()`, with
    /// `reason: 'gate_command_refused'`) and the implicit run re-checks the
    /// gate and lists the skipped commands in `commands_not_run`.
    pub gate_commands: Option<bool>,
}

impl From<OpenOptions> for OpenOpts {
    fn from(o: OpenOptions) -> Self {
        OpenOpts {
            actor: o.actor,
            raw: o.raw.unwrap_or(false),
            cwd: o.cwd.map(Into::into),
            replica: o.replica,
            create: o.create.unwrap_or(false),
            sidecar_log: o.sidecar_log.unwrap_or(false),
            compress_on_close: o.compress_on_close.unwrap_or(false),
            gate_commands: o.gate_commands.unwrap_or(false),
            gate_runner: None,
            owner_dir: None,
            owner: None,
        }
    }
}

/// A pim store handle over `pim-app`: every method returns the `data`
/// object the CLI's `--json` envelope would carry and throws
/// `[code] message` on error. Generic-verb arguments are one object whose
/// keys are the CLI long names (`prop-str`, `to-namespace`, ...) or the
/// positional's name, with JSON booleans for switches.
#[napi]
pub struct Pim {
    inner: facade::Pim,
    /// Structured error of the last failed call ([`Pim::last_error`]).
    last_error: Option<Value>,
}

impl Pim {
    /// Rust entry point. An empty store string requests CLI discovery.
    pub fn open(
        store: String,
        namespace: Option<String>,
        opts: Option<OpenOptions>,
    ) -> Result<Self> {
        let opts = opts.unwrap_or_default().into();
        let inner = facade::Pim::open(&store, namespace.as_deref(), opts).map_err(to_napi)?;
        Ok(Pim {
            inner,
            last_error: None,
        })
    }
}

#[napi]
impl Pim {
    /// Open `store` (`ladybug:DIR` = persistent, owner-served;
    /// `ladybug-memory:` = owned by this handle; `edn:PATH` = a store kept
    /// in the EDN file PATH, opened per call;
    /// `offline:PATH` = read-only;
    /// omitted or `""` = discover from `cwd`) on `namespace` (default: the store's
    /// default namespace). A persistent store auto-starts the package's
    /// bundled, verified owner when none is live.
    #[napi(factory, js_name = "open")]
    pub fn open_js(
        store: Option<String>,
        namespace: Option<String>,
        opts: Option<OpenOptions>,
    ) -> Result<Self> {
        Self::open(store.unwrap_or_default(), namespace, opts)
    }

    /// Capture the current committed EDN view. Call again after a write to refresh.
    #[napi]
    pub fn read_session(&mut self) -> Result<ReadSession> {
        let r = self.inner.read_session();
        self.done(r).map(|inner| ReadSession { inner })
    }

    /// The durable receipt of the last mutating command this handle
    /// committed on a journal-authority store: `{status:
    /// "committed_applied", journal_id, command_id, head: {sequence, id},
    /// request, event_count}`, or `null` when the last call committed
    /// nothing (a read, a failure, a store without a command journal).
    #[napi]
    pub fn last_command(&self) -> Option<Value> {
        self.inner.last_command().cloned()
    }

    /// The structured error of the last failed call, or `null` after a
    /// success: `{code, message, details, exitCode}` (the CLI envelope's
    /// `error` plus its exit code). Typed command outcomes are never only a
    /// string: `code` is `command_rejected` (exit 4),
    /// `authority_outcome_unknown` (6, neither rejected nor committed) or
    /// `committed_pending` (7, committed; native materialization pending),
    /// with `details.command_status` and the complete typed outcome in
    /// `details.command`; `not_current` (5) carries `details.journal_head`
    /// and `details.applied_head`.
    #[napi]
    pub fn last_error(&self) -> Option<Value> {
        self.last_error.clone()
    }

    /// The store URI (the envelope `store` field).
    #[napi(getter)]
    pub fn store_uri(&self) -> String {
        self.inner.store_uri().to_owned()
    }

    #[napi(
        ts_args_type = "ops: Array<{ verb: string, args?: Record<string, unknown>, by?: string }>"
    )]
    pub fn batch(&mut self, ops: Value) -> Result<Value> {
        let r = self.inner.batch(ops).map(|o| o.data);
        self.done(r)
    }

    #[napi(ts_args_type = "args?: { path?: string, log?: 'inline' | 'sidecar' }")]
    pub fn compress(&mut self, args: Option<Value>) -> Result<Value> {
        let r = self
            .inner
            .compress(args.unwrap_or(Value::Null))
            .map(|o| o.data);
        self.done(r)
    }

    /// `pim init --app <app>` in `dir`: import the app, bind the handle's
    /// namespace and make it the default. Writes `dir/.pim/pim.json` only when
    /// the CLI would (not inside a Git repository using the shared store).
    /// `args` = `{force?: boolean, by?: string}`.
    #[napi(ts_args_type = "dir: string, app: string, args?: { force?: boolean, by?: string }")]
    pub fn init(&mut self, dir: String, app: String, args: Option<Value>) -> Result<Value> {
        let r = self
            .inner
            .init(&dir, &app, args.unwrap_or(Value::Null))
            .map(|o| o.data);
        self.done(r)
    }

    /// `pim node create`: `{kind, prop?: string[], "prop-str"?: string[], label?: string[], by?}`.
    #[napi]
    pub fn node_create(&mut self, args: Value) -> Result<Value> {
        self.verb("node_create", args)
    }

    /// `pim node show`: `{id}`.
    #[napi]
    pub fn node_show(&mut self, args: Value) -> Result<Value> {
        self.verb("node_show", args)
    }

    /// `pim node update`: `{id, set?, "set-str"?, status?, "add-label"?, "rm-label"?, by?}`.
    #[napi]
    pub fn node_update(&mut self, args: Value) -> Result<Value> {
        self.verb("node_update", args)
    }

    /// `pim node close`: `{id, reason?, by?}`.
    #[napi]
    pub fn node_close(&mut self, args: Value) -> Result<Value> {
        self.verb("node_close", args)
    }

    /// `pim node reopen`: `{id, by?}`.
    #[napi]
    pub fn node_reopen(&mut self, args: Value) -> Result<Value> {
        self.verb("node_reopen", args)
    }

    /// `pim node rm`: `{id, yes: true, by?}`.
    #[napi]
    pub fn node_rm(&mut self, args: Value) -> Result<Value> {
        self.verb("node_rm", args)
    }

    /// `pim node list`: `{kind?, status?, label?, stamp?, open?, closed?, limit?}`.
    #[napi]
    pub fn node_list(&mut self, args: Option<Value>) -> Result<Value> {
        self.verb("node_list", args.unwrap_or(Value::Null))
    }

    /// `pim edge add`: `{from, to, type, prop?, "to-namespace"?, by?}`.
    #[napi]
    pub fn edge_add(&mut self, args: Value) -> Result<Value> {
        self.verb("edge_add", args)
    }

    /// `pim edge rm`: `{from, edge, by?}`.
    #[napi]
    pub fn edge_rm(&mut self, args: Value) -> Result<Value> {
        self.verb("edge_rm", args)
    }

    /// `pim edge list`: `{id, incoming?}`.
    #[napi]
    pub fn edge_list(&mut self, args: Value) -> Result<Value> {
        self.verb("edge_list", args)
    }

    /// `pim label add`: `{id, label, by?}`.
    #[napi]
    pub fn label_add(&mut self, args: Value) -> Result<Value> {
        self.verb("label_add", args)
    }

    /// `pim label rm`: `{id, label, by?}`.
    #[napi]
    pub fn label_rm(&mut self, args: Value) -> Result<Value> {
        self.verb("label_rm", args)
    }

    /// `pim comment`: `{id, text, by?}`.
    #[napi]
    pub fn comment(&mut self, args: Value) -> Result<Value> {
        self.verb("comment", args)
    }

    /// `pim ref add`: `{node, kind, target, role?, by?}`.
    #[napi]
    pub fn ref_add(&mut self, args: Value) -> Result<Value> {
        self.verb("ref_add", args)
    }

    /// `pim ref list`: `{node}`.
    #[napi]
    pub fn ref_list(&mut self, args: Value) -> Result<Value> {
        self.verb("ref_list", args)
    }

    /// `pim app bind`: `{ns, app, force?, by?}`.
    #[napi]
    pub fn app_bind(&mut self, args: Value) -> Result<Value> {
        self.verb("app_bind", args)
    }

    /// `pim app show`: `{app}`.
    #[napi]
    pub fn app_show(&mut self, args: Value) -> Result<Value> {
        self.verb("app_show", args)
    }

    /// `pim namespace list`.
    #[napi]
    pub fn namespace_list(&mut self) -> Result<Value> {
        self.verb("namespace_list", Value::Null)
    }

    /// `pim node guard enable`: `{id, by?}` (ADR 0019).
    #[napi]
    pub fn guard_enable(&mut self, args: Value) -> Result<Value> {
        self.verb("guard_enable", args)
    }

    /// `pim node guard seal`: `{id, hook?: string[], none?, by?}`.
    #[napi]
    pub fn guard_seal(&mut self, args: Value) -> Result<Value> {
        self.verb("guard_seal", args)
    }

    /// `pim node guard show`: `{id}`.
    #[napi]
    pub fn guard_show(&mut self, args: Value) -> Result<Value> {
        self.verb("guard_show", args)
    }

    /// Run the bound app's command `command` (a `[[commands]]` template or
    /// builtin row), e.g. `run("create", {title: "t"})`. Switches are
    /// `true`/`false` (or `"true"`/`"false"`), absent = the row default.
    #[napi(ts_args_type = "command: string, args?: Record<string, string | boolean>, by?: string")]
    pub fn run(
        &mut self,
        command: String,
        args: Option<Value>,
        by: Option<String>,
    ) -> Result<Value> {
        let args = facade::coerce_args(args.unwrap_or(Value::Null)).map_err(to_napi)?;
        let r = self
            .inner
            .run(&command, &args, by.as_deref())
            .map(|o| o.data);
        self.done(r)
    }

    /// Run registry builtin `id` as the bound app enables it (its row's
    /// `defaults` apply); a builtin the app does not enable throws
    /// `[invalid_args]`, as the CLI does.
    #[napi(
        ts_args_type = "id: 'readiness' | 'gate.resolve' | 'gate.show' | 'process', args?: Record<string, string | boolean>"
    )]
    pub fn builtin(&mut self, id: String, args: Option<Value>) -> Result<Value> {
        let args = facade::coerce_args(args.unwrap_or(Value::Null)).map_err(to_napi)?;
        let r = self.inner.builtin(&id, &args).map(|o| o.data);
        self.done(r)
    }
}

/// A read-only EDN view. Obtain it from `Pim.readSession()`. Each query accepts
/// a `namespace` option to select another namespace in the same captured graph.
#[napi]
pub struct ReadSession {
    inner: facade::ReadSession,
}

#[napi]
impl ReadSession {
    /// The store identity, journal head and sequence captured together with the graph.
    #[napi(
        getter,
        ts_return_type = "{ store_id: string, head: string, seq: number }"
    )]
    pub fn cursor(&self) -> Value {
        self.inner.cursor()
    }

    #[napi(
        ts_args_type = "args?: { kind?: string, status?: string, label?: string[], prop?: string[], 'prop-str'?: string[], stamp?: string, open?: boolean, closed?: boolean, limit?: number, namespace?: string }"
    )]
    pub fn node_list(&self, args: Option<Value>) -> Result<Value> {
        self.execute("node_list", args)
    }

    #[napi(ts_args_type = "args: { id: string, namespace?: string }")]
    pub fn node_show(&self, args: Value) -> Result<Value> {
        self.execute("node_show", Some(args))
    }

    #[napi(ts_args_type = "args: { node: string, namespace?: string }")]
    pub fn ref_list(&self, args: Value) -> Result<Value> {
        self.execute("ref_list", Some(args))
    }

    #[napi(ts_args_type = "args: { node: string, reference: string, namespace?: string }")]
    pub fn ref_show(&self, args: Value) -> Result<Value> {
        self.execute("ref_show", Some(args))
    }

    #[napi(ts_args_type = "args?: { in?: string, namespace?: string }")]
    pub fn graph_mounts(&self, args: Option<Value>) -> Result<Value> {
        self.execute("graph_mounts", args)
    }

    #[napi(ts_args_type = "args: { id: string, namespace?: string }")]
    pub fn guard_show(&self, args: Value) -> Result<Value> {
        self.execute("guard_show", Some(args))
    }

    #[napi(
        ts_args_type = "args: { target: string, hook: string, plan?: string, 'owner-namespace'?: string, namespace?: string }"
    )]
    pub fn rounds(&self, args: Value) -> Result<Value> {
        self.execute("rounds", Some(args))
    }

    #[napi(
        ts_args_type = "args: { target: string, 'owner-namespace'?: string, namespace?: string }"
    )]
    pub fn invocations(&self, args: Value) -> Result<Value> {
        self.execute("invocations", Some(args))
    }

    #[napi(ts_args_type = "args: { target: string, namespace?: string }")]
    pub fn run_show(&self, args: Value) -> Result<Value> {
        self.execute("run_show", Some(args))
    }

    #[napi(ts_args_type = "args: { target: string, namespace?: string }")]
    pub fn run_ready(&self, args: Value) -> Result<Value> {
        self.execute("run_ready", Some(args))
    }

    #[napi(ts_args_type = "args?: { explain?: boolean | string, namespace?: string }")]
    pub fn readiness(&self, args: Option<Value>) -> Result<Value> {
        self.execute("readiness", args)
    }
}

impl ReadSession {
    fn execute(&self, verb: &str, args: Option<Value>) -> Result<Value> {
        self.inner
            .execute(verb, args.unwrap_or(Value::Null))
            .map_err(to_napi)
    }
}

impl Pim {
    fn verb(&mut self, name: &str, args: Value) -> Result<Value> {
        let r = self.inner.verb(name, args).map(|o| o.data);
        self.done(r)
    }

    /// Record the outcome of a call: a failure keeps its structured
    /// envelope error ([`Pim::last_error`]) and throws `[code] message`.
    fn done<T>(&mut self, r: pim_core::Result<T>) -> Result<T> {
        match r {
            Ok(v) => {
                self.last_error = None;
                Ok(v)
            }
            Err(e) => {
                let status = match e.untagged() {
                    pim_core::Error::InvalidArgs(_) | pim_core::Error::AppSpecViolation { .. } => {
                        Status::InvalidArg
                    }
                    _ => Status::GenericFailure,
                };
                let d = DocError::from(e);
                self.last_error = Some(serde_json::json!({
                    "code": d.code,
                    "message": d.message,
                    "details": d.details,
                    "exitCode": d.exit_code,
                }));
                Err(Error::new(status, d.to_string()))
            }
        }
    }

    /// The facade handle (for Rust callers and tests).
    pub fn facade(&mut self) -> &mut facade::Pim {
        &mut self.inner
    }
}

/// Throw `e` as a JS `Error` (`[code] message`) carrying `code`, `details`
/// and `exitCode`.
fn throw_doc(env: &Env, e: DocError) -> Error {
    let msg = e.to_string();
    let built = (|| -> Result<()> {
        let mut obj = env.create_error(Error::new(Status::GenericFailure, msg.clone()))?;
        obj.set("code", e.code.as_str())?;
        obj.set("details", Value::Object(e.details.clone()))?;
        obj.set("exitCode", e.exit_code)?;
        env.throw(obj)
    })();
    match built {
        Ok(()) => Error::new(Status::PendingException, msg),
        Err(_) => Error::new(Status::GenericFailure, msg),
    }
}

/// Run PIM EDN document operation `op` (`pim doc <op>`: `validate`,
/// `instantiate`, `show`, `ready`, `claim`, `close`, `reopen`, `set`,
/// `update`, `edit`, `export`, `format`, `freeze`, `restore`, `app-compile`,
/// `app-export`, and the process-run operations `run-start`, `run-ready`,
/// `run-show`, `run-claim`, `run-complete`, `run-fail`) and return the
/// `data` the CLI's `--json` would print.
/// `args` is strict: positionals by name (`file`, `definition`, `out`,
/// `alias`, `db`, `process`, `run`, `occurrence`), options by CLI long
/// name (`outputs` / `result` also take any JSON value), switches as booleans
/// (`frozen`), repeatable options as arrays; unknown keys throw
/// `[invalid_args]`. Document arguments are paths. `opts` is
/// `{actor?, replica?, cwd?}`; unknown option keys throw `[invalid_args]`.
#[napi(
    ts_args_type = "op: 'validate' | 'instantiate' | 'show' | 'ready' | 'claim' | 'close' | 'reopen' | 'set' | 'update' | 'edit' | 'export' | 'format' | 'freeze' | 'restore' | 'app-compile' | 'app-export' | 'run-start' | 'run-ready' | 'run-show' | 'run-claim' | 'run-complete' | 'run-fail', args?: Record<string, unknown>, opts?: { actor?: string, replica?: string, cwd?: string }",
    ts_return_type = "any"
)]
pub fn doc(env: Env, op: String, args: Option<Value>, opts: Option<Value>) -> Result<Value> {
    facade::doc_value(
        &op,
        args.unwrap_or(Value::Null),
        opts.unwrap_or(Value::Null),
    )
    .map_err(|e| throw_doc(&env, e))
}

/// This binding build's identity: the linked native engine, the owner
/// identity it requires, its native library path and SHA-256, the bundled
/// owner's verification outcome and the supported owner platforms.
#[napi(ts_return_type = "any")]
pub fn native_identity() -> Value {
    facade::bundle::native_identity(None)
}

/// The versioned capability manifest (ADR 0020); `args` =
/// `{"require-contract"?: N, "require"?: string[]}` throws
/// `[unsupported] contract_unsupported: ...` when not offered.
#[napi(
    ts_args_type = "args?: Record<string, unknown>",
    ts_return_type = "any"
)]
pub fn capabilities(args: Option<Value>) -> Result<Value> {
    facade::capabilities(args.unwrap_or(Value::Null)).map_err(to_napi)
}
