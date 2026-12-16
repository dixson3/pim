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
use std::collections::BTreeMap;

use pim_embed::{self as facade, DocError, Facade, LockBudget, OpenOpts};

fn to_napi(e: pim_core::Error) -> Error {
    let status = match e.untagged() {
        pim_core::Error::InvalidArgs(_) | pim_core::Error::AppSpecViolation { .. } => {
            Status::InvalidArg
        }
        _ => Status::GenericFailure,
    };
    Error::new(status, format!("[{}] {e}", e.code()))
}

/// The text a redacting `compress` writes in place of a named literal.
#[napi]
pub const REDACTION_MARKER: &str = facade::REDACTION_MARKER;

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
    #[napi(ts_return_type = "ApplyResult")]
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
    #[napi(ts_return_type = "NodeRecord | null")]
    pub fn get(&self, id: String) -> Result<Option<Value>> {
        self.inner.get(&id).map_err(to_napi)
    }

    /// Query nodes: `{kind?, status?, label?, ids?, props?, limit?}` -> Node[],
    /// in id order. Every given key must match; any other key is refused
    /// (`invalid_args`) and `null` means absent. Every `props` entry must
    /// equal the stored property by JSON equality with no coercion (`1` does
    /// not match `"1"`); `null` matches a property that is unset or null.
    #[napi(ts_return_type = "NodeRecord[]")]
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
    /// `edn:` stores only: the longest one call waits for the store's
    /// locks, in whole milliseconds, summed over the call's acquisitions
    /// (default: `PIM_EDN_LOCK_TIMEOUT_MS`, else 10000; 0 = one attempt).
    /// A negative or fractional value throws `[invalid_args]`.
    pub lock_timeout_ms: Option<f64>,
}

/// A JS number as whole non-negative milliseconds, else `invalid_args`.
/// napi would truncate or wrap an integer type, so the number is checked here.
fn whole_ms(what: &str, v: f64) -> pim_core::Result<u64> {
    if v.is_finite() && v >= 0.0 && v.fract() == 0.0 && v <= 9_007_199_254_740_991.0 {
        Ok(v as u64)
    } else {
        Err(pim_core::Error::InvalidArgs(format!(
            "{what}: expected a whole non-negative number of milliseconds, got {v}"
        )))
    }
}

/// The lock wait of one call from its `opts` (`{lockTimeoutMs?}`, the
/// per-call options of `run`, `builtin`, `verb` and `readSession`): a
/// wait for this call only, in whole milliseconds; the handle's
/// `lockTimeoutMs` is unchanged for later calls. An unknown key throws
/// `[invalid_args]`.
fn call_bound(method: &'static str, opts: Option<Value>) -> pim_core::Result<Option<u64>> {
    let o = HelperOpts::new(method, opts, &["lockTimeoutMs"])?;
    match o.get("lockTimeoutMs") {
        None => Ok(None),
        Some(Value::Number(n)) => n
            .as_f64()
            .map(|f| whole_ms(&format!("{method}: option 'lockTimeoutMs'"), f))
            .transpose(),
        Some(other) => Err(o.invalid("lockTimeoutMs", "a number", other)),
    }
}

impl TryFrom<OpenOptions> for OpenOpts {
    type Error = pim_core::Error;
    fn try_from(o: OpenOptions) -> pim_core::Result<Self> {
        Ok(OpenOpts {
            actor: o.actor,
            raw: o.raw.unwrap_or(false),
            cwd: o.cwd.map(Into::into),
            replica: o.replica,
            create: o.create.unwrap_or(false),
            sidecar_log: o.sidecar_log.unwrap_or(false),
            compress_on_close: o.compress_on_close.unwrap_or(false),
            lock_timeout_ms: o
                .lock_timeout_ms
                .map(|v| whole_ms("open option 'lockTimeoutMs'", v))
                .transpose()?,
            gate_commands: o.gate_commands.unwrap_or(false),
            gate_runner: None,
            owner_dir: None,
            owner: None,
        })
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
        let opts = OpenOpts::try_from(opts.unwrap_or_default()).map_err(to_napi)?;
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
    /// `opts.lockTimeoutMs` bounds this call's lock waits only.
    #[napi(
        js_name = "readSession",
        ts_args_type = "opts?: { lockTimeoutMs?: number }"
    )]
    pub fn read_session_js(&mut self, opts: Option<Value>) -> Result<ReadSession> {
        let r = call_bound("readSession", opts).and_then(|bound| {
            let _budget = LockBudget::enter(bound);
            self.inner.read_session()
        });
        self.done(r).map(|inner| ReadSession { inner })
    }

    /// The durable receipt of the last mutating command this handle
    /// committed on a journal-authority store: `{status:
    /// "committed_applied", journal_id, command_id, head: {sequence, id},
    /// request, event_count}`, or `null` when the last call committed
    /// nothing (a read, a failure, a store without a command journal).
    #[napi(ts_return_type = "CommandReceipt | null")]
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
    #[napi(ts_return_type = "ErrorNode | null")]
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

    /// `pim compress`: fold the journal of an `edn:` store into its
    /// snapshot. `'redact-value'` (a list of literals) and
    /// `'redact-values-file'` (the path of a file with one literal per
    /// line) also replace each named literal with `REDACTION_MARKER`;
    /// the file keeps the literal out of this process's arguments.
    #[napi(
        ts_args_type = "args?: { path?: string, log?: 'inline' | 'sidecar', 'redact-value'?: string[], 'redact-values-file'?: string }"
    )]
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
    #[napi(ts_return_type = "NodeResult")]
    pub fn node_create(&mut self, args: Value) -> Result<Value> {
        self.call_verb("node_create", args)
    }

    /// `pim node show`: `{id}`.
    #[napi(ts_return_type = "NodeResult")]
    pub fn node_show(&mut self, args: Value) -> Result<Value> {
        self.call_verb("node_show", args)
    }

    /// `pim node update`: `{id, set?, "set-str"?, status?, "add-label"?, "rm-label"?, by?}`.
    #[napi(ts_return_type = "NodeResult")]
    pub fn node_update(&mut self, args: Value) -> Result<Value> {
        self.call_verb("node_update", args)
    }

    /// `pim node close`: `{id, reason?, by?}`.
    #[napi(ts_return_type = "NodeResult")]
    pub fn node_close(&mut self, args: Value) -> Result<Value> {
        self.call_verb("node_close", args)
    }

    /// `pim node reopen`: `{id, by?}`.
    #[napi(ts_return_type = "NodeResult")]
    pub fn node_reopen(&mut self, args: Value) -> Result<Value> {
        self.call_verb("node_reopen", args)
    }

    /// `pim node rm`: `{id, yes: true, by?}`.
    #[napi(ts_return_type = "NodeResult")]
    pub fn node_rm(&mut self, args: Value) -> Result<Value> {
        self.call_verb("node_rm", args)
    }

    /// `pim node list`: `{kind?, status?, label?, stamp?, open?, closed?, limit?}`.
    #[napi(ts_return_type = "NodeListResult")]
    pub fn node_list(&mut self, args: Option<Value>) -> Result<Value> {
        self.call_verb("node_list", args.unwrap_or(Value::Null))
    }

    /// `pim edge add`: `{from, to, type, prop?, "to-namespace"?, by?}`.
    #[napi(ts_return_type = "EdgeAddResult")]
    pub fn edge_add(&mut self, args: Value) -> Result<Value> {
        self.call_verb("edge_add", args)
    }

    /// `pim edge rm`: `{from, edge, by?}`.
    #[napi(ts_return_type = "EdgeRmResult")]
    pub fn edge_rm(&mut self, args: Value) -> Result<Value> {
        self.call_verb("edge_rm", args)
    }

    /// `pim edge list`: `{id, incoming?}`.
    #[napi(ts_return_type = "EdgeListResult")]
    pub fn edge_list(&mut self, args: Value) -> Result<Value> {
        self.call_verb("edge_list", args)
    }

    /// `pim label add`: `{id, label, by?}`.
    #[napi(ts_return_type = "PlainNodeResult")]
    pub fn label_add(&mut self, args: Value) -> Result<Value> {
        self.call_verb("label_add", args)
    }

    /// `pim label rm`: `{id, label, by?}`.
    #[napi(ts_return_type = "PlainNodeResult")]
    pub fn label_rm(&mut self, args: Value) -> Result<Value> {
        self.call_verb("label_rm", args)
    }

    /// `pim comment`: `{id, text, by?}`.
    #[napi(ts_return_type = "PlainNodeResult")]
    pub fn comment(&mut self, args: Value) -> Result<Value> {
        self.call_verb("comment", args)
    }

    /// `pim ref add`: `{node, kind, target, role?, by?}`.
    #[napi(ts_return_type = "RefResult")]
    pub fn ref_add(&mut self, args: Value) -> Result<Value> {
        self.call_verb("ref_add", args)
    }

    /// `pim ref list`: `{node}`.
    #[napi(ts_return_type = "RefResult")]
    pub fn ref_list(&mut self, args: Value) -> Result<Value> {
        self.call_verb("ref_list", args)
    }

    /// `pim app bind`: `{ns, app, force?, by?}`.
    #[napi]
    pub fn app_bind(&mut self, args: Value) -> Result<Value> {
        self.call_verb("app_bind", args)
    }

    /// `pim app show`: `{app}`.
    #[napi]
    pub fn app_show(&mut self, args: Value) -> Result<Value> {
        self.call_verb("app_show", args)
    }

    /// `pim namespace list`.
    #[napi]
    pub fn namespace_list(&mut self) -> Result<Value> {
        self.call_verb("namespace_list", Value::Null)
    }

    /// `pim node guard enable`: `{id, by?}` (ADR 0019).
    #[napi]
    pub fn guard_enable(&mut self, args: Value) -> Result<Value> {
        self.call_verb("guard_enable", args)
    }

    /// `pim node guard seal`: `{id, hook?: string[], none?, by?}`.
    #[napi]
    pub fn guard_seal(&mut self, args: Value) -> Result<Value> {
        self.call_verb("guard_seal", args)
    }

    /// `pim node guard show`: `{id}`.
    #[napi]
    pub fn guard_show(&mut self, args: Value) -> Result<Value> {
        self.call_verb("guard_show", args)
    }

    /// Run the bound app's command `command` (a `[[commands]]` template or
    /// builtin row), e.g. `run("create", {title: "t"})`. Switches are
    /// `true`/`false` (or `"true"`/`"false"`), absent = the row default.
    /// `opts.lockTimeoutMs` bounds this call's lock waits only.
    #[napi(
        js_name = "run",
        ts_args_type = "command: string, args?: Record<string, string | boolean>, by?: string, opts?: { lockTimeoutMs?: number }"
    )]
    pub fn run_js(
        &mut self,
        command: String,
        args: Option<Value>,
        by: Option<String>,
        opts: Option<Value>,
    ) -> Result<Value> {
        let r = call_bound("run", opts)
            .and_then(|bound| Ok((bound, facade::coerce_args(args.unwrap_or(Value::Null))?)))
            .and_then(|(bound, args)| {
                let _budget = LockBudget::enter(bound);
                self.inner.run(&command, &args, by.as_deref())
            })
            .map(|o| o.data);
        self.done(r)
    }

    /// Run registry builtin `id` as the bound app enables it (its row's
    /// `defaults` apply); a builtin the app does not enable throws
    /// `[invalid_args]`, as the CLI does.
    #[napi(
        js_name = "builtin",
        ts_args_type = "id: 'readiness' | 'gate.resolve' | 'gate.show' | 'process', args?: Record<string, string | boolean>, opts?: { lockTimeoutMs?: number }"
    )]
    pub fn builtin_js(
        &mut self,
        id: String,
        args: Option<Value>,
        opts: Option<Value>,
    ) -> Result<Value> {
        let r = call_bound("builtin", opts)
            .and_then(|bound| Ok((bound, facade::coerce_args(args.unwrap_or(Value::Null))?)))
            .and_then(|(bound, args)| {
                let _budget = LockBudget::enter(bound);
                self.inner.builtin(&id, &args)
            })
            .map(|o| o.data);
        self.done(r)
    }

    /// The namespace this handle was opened on, or `null` when none was
    /// given (Python `Pim.namespace`).
    #[napi(getter)]
    pub fn namespace(&self) -> Option<String> {
        self.inner.namespace().map(str::to_owned)
    }

    /// Run generic verb `name` (one of the snake_case verb names:
    /// `node_create`, `graph_mount`, ...) with its argument object, whose
    /// keys are the CLI long names. An unknown verb name throws
    /// `[invalid_args]` (Python `Pim.verb`). `opts.lockTimeoutMs` bounds
    /// this call's lock waits only.
    #[napi(
        js_name = "verb",
        ts_args_type = "name: string, args?: Record<string, unknown>, opts?: { lockTimeoutMs?: number }"
    )]
    pub fn verb_js(
        &mut self,
        name: String,
        args: Option<Value>,
        opts: Option<Value>,
    ) -> Result<Value> {
        let r = call_bound("verb", opts).and_then(|bound| {
            let _budget = LockBudget::enter(bound);
            self.inner
                .verb(&name, args.unwrap_or(Value::Null))
                .map(|o| o.data)
        });
        self.done(r)
    }

    /// `pim graph mount FILE [--as NAME]`: `{file, as?, by?}`; `file` is a
    /// path or `file:` DSN relative to `cwd`. Returns `status` ("mounted" or
    /// "existing"), `name`, `sha256`, `namespace` and `nodes`.
    #[napi(ts_args_type = "args: { file: string, as?: string, by?: string }")]
    pub fn graph_mount(&mut self, args: Value) -> Result<Value> {
        self.call_verb("graph_mount", args)
    }

    /// `pim graph mounts [--in NS]`: every mount with its namespace, name and
    /// digest, read live from the store.
    #[napi(ts_args_type = "args?: { in?: string }")]
    pub fn graph_mounts(&mut self, args: Option<Value>) -> Result<Value> {
        self.call_verb("graph_mounts", args.unwrap_or(Value::Null))
    }

    /// `run complete OCCURRENCE --attempt ID`: submit an attempt-identified
    /// success (ADR 0020); returns `ack` and `replayed` (Python
    /// `run_complete`). `outputs` must be an object.
    #[napi(
        ts_args_type = "occurrence: string, opts: { attempt: string, outputs?: Record<string, unknown>, result?: unknown, resultSha256?: string, by?: string }"
    )]
    pub fn run_complete(&mut self, occurrence: String, opts: Option<Value>) -> Result<Value> {
        let prepared = (|| {
            let o = HelperOpts::new(
                "runComplete",
                opts,
                &["attempt", "outputs", "result", "resultSha256", "by"],
            )?;
            let mut args = run_op_args("complete", occurrence);
            args.insert("attempt".into(), o.required("attempt")?);
            if let Some(v) = o.object_json("outputs")? {
                args.insert("outputs".into(), v);
            }
            if let Some(v) = o.json("result") {
                args.insert("result".into(), v);
            }
            if let Some(v) = o.string("resultSha256")? {
                args.insert("result-sha256".into(), v);
            }
            Ok((args, o.string("by")?))
        })();
        self.run_process(prepared)
    }

    /// `run fail OCCURRENCE --attempt ID [--reason R]`: submit an
    /// attempt-identified failure (Python `run_fail`).
    #[napi(
        ts_args_type = "occurrence: string, opts: { attempt: string, reason?: string, resultSha256?: string, by?: string }"
    )]
    pub fn run_fail(&mut self, occurrence: String, opts: Option<Value>) -> Result<Value> {
        let prepared = (|| {
            let o = HelperOpts::new(
                "runFail",
                opts,
                &["attempt", "reason", "resultSha256", "by"],
            )?;
            let mut args = run_op_args("fail", occurrence);
            args.insert("attempt".into(), o.required("attempt")?);
            if let Some(v) = o.string("reason")? {
                args.insert("reason".into(), v);
            }
            if let Some(v) = o.string("resultSha256")? {
                args.insert("result-sha256".into(), v);
            }
            Ok((args, o.string("by")?))
        })();
        self.run_process(prepared)
    }

    /// `run invoke PROCESS --owner OWNER --hook HOOK`: ensure the one run of
    /// (plan, owner, hook, generation) in this handle's namespace; returns
    /// `status` ("created" or "existing"), `run`, `binding` and `run_view`
    /// (Python `invoke`). `params` must be an object.
    #[napi(
        ts_args_type = "process: string, opts: { owner: string, hook: string, ownerNamespace?: string, plan?: string, generation?: number, params?: Record<string, unknown>, digest?: string, retry?: boolean, expectAttempt?: number, by?: string }"
    )]
    pub fn invoke(&mut self, process: String, opts: Option<Value>) -> Result<Value> {
        let prepared = (|| {
            let o = HelperOpts::new(
                "invoke",
                opts,
                &[
                    "owner",
                    "hook",
                    "ownerNamespace",
                    "plan",
                    "generation",
                    "params",
                    "digest",
                    "retry",
                    "expectAttempt",
                    "by",
                ],
            )?;
            let mut args = run_op_args("invoke", process);
            args.insert("owner".into(), o.required("owner")?);
            args.insert("hook".into(), o.required("hook")?);
            if let Some(v) = o.string("ownerNamespace")? {
                args.insert("owner-namespace".into(), v);
            }
            if let Some(v) = o.string("plan")? {
                args.insert("plan".into(), v);
            }
            if let Some(v) = o.integer("generation")? {
                args.insert("generation".into(), v);
            }
            if let Some(v) = o.object_json("params")? {
                args.insert("params".into(), v);
            }
            if let Some(v) = o.string("digest")? {
                args.insert("digest".into(), v);
            }
            if o.flag("retry")? {
                args.insert("retry".into(), "true".into());
            }
            if let Some(v) = o.integer("expectAttempt")? {
                args.insert("expect-attempt".into(), v);
            }
            Ok((args, o.string("by")?))
        })();
        self.run_process(prepared)
    }

    /// The run's outcome record: the `outcome` field of `run show RUN`
    /// (Python `run_outcome`).
    #[napi]
    pub fn run_outcome(&mut self, run: String) -> Result<Value> {
        let data = self.run_process(Ok((run_op_args("show", run), None)))?;
        Ok(data.get("outcome").cloned().unwrap_or(Value::Null))
    }

    /// `run cancel RUN [--reason R]`: end a running run with outcome
    /// `cancelled` (Python `cancel_run`).
    #[napi(ts_args_type = "run: string, opts?: { reason?: string, by?: string }")]
    pub fn cancel_run(&mut self, run: String, opts: Option<Value>) -> Result<Value> {
        let prepared = (|| {
            let o = HelperOpts::new("cancelRun", opts, &["reason", "by"])?;
            let mut args = run_op_args("cancel", run);
            if let Some(v) = o.string("reason")? {
                args.insert("reason".into(), v);
            }
            Ok((args, o.string("by")?))
        })();
        self.run_process(prepared)
    }

    /// `run repeat PROCESS --owner OWNER --hook HOOK --subject REV`: report
    /// the latest subject revision and advance the bounded review series
    /// (ADR 0018; Python `repeat`). `params` must be an object.
    #[napi(
        ts_args_type = "process: string, opts: { owner: string, hook: string, subject: string, ownerNamespace?: string, plan?: string, maxRounds?: number, independent?: boolean, params?: Record<string, unknown>, by?: string }"
    )]
    pub fn repeat(&mut self, process: String, opts: Option<Value>) -> Result<Value> {
        let prepared = (|| {
            let o = HelperOpts::new(
                "repeat",
                opts,
                &[
                    "owner",
                    "hook",
                    "subject",
                    "ownerNamespace",
                    "plan",
                    "maxRounds",
                    "independent",
                    "params",
                    "by",
                ],
            )?;
            let mut args = run_op_args("repeat", process);
            args.insert("owner".into(), o.required("owner")?);
            args.insert("hook".into(), o.required("hook")?);
            args.insert("subject".into(), o.required("subject")?);
            if let Some(v) = o.string("ownerNamespace")? {
                args.insert("owner-namespace".into(), v);
            }
            if let Some(v) = o.string("plan")? {
                args.insert("plan".into(), v);
            }
            if let Some(v) = o.integer("maxRounds")? {
                args.insert("max-rounds".into(), v);
            }
            if o.flag("independent")? {
                args.insert("independent".into(), "true".into());
            }
            if let Some(v) = o.object_json("params")? {
                args.insert("params".into(), v);
            }
            Ok((args, o.string("by")?))
        })();
        self.run_process(prepared)
    }

    /// `run rounds OWNER --hook HOOK [--plan PLAN]`: the review series of the
    /// owner's current generation in one plan (Python `rounds`).
    #[napi(
        ts_args_type = "owner: string, opts: { hook: string, ownerNamespace?: string, plan?: string }"
    )]
    pub fn rounds(&mut self, owner: String, opts: Option<Value>) -> Result<Value> {
        let prepared = (|| {
            let o = HelperOpts::new("rounds", opts, &["hook", "ownerNamespace", "plan"])?;
            let mut args = run_op_args("rounds", owner);
            args.insert("hook".into(), o.required("hook")?);
            if let Some(v) = o.string("ownerNamespace")? {
                args.insert("owner-namespace".into(), v);
            }
            if let Some(v) = o.string("plan")? {
                args.insert("plan".into(), v);
            }
            Ok((args, None))
        })();
        self.run_process(prepared)
    }

    /// `run invocations OWNER`: the owner's invocations (Python `invocations`).
    #[napi(ts_args_type = "owner: string, opts?: { ownerNamespace?: string }")]
    pub fn invocations(&mut self, owner: String, opts: Option<Value>) -> Result<Value> {
        let prepared = (|| {
            let o = HelperOpts::new("invocations", opts, &["ownerNamespace"])?;
            let mut args = run_op_args("invocations", owner);
            if let Some(v) = o.string("ownerNamespace")? {
                args.insert("owner-namespace".into(), v);
            }
            Ok((args, None))
        })();
        self.run_process(prepared)
    }

    /// The open store's identity and head (no CLI command). On `edn:` (and
    /// `offline:` over an EDN file) `head` is the chain's hash string and
    /// `seq` the last committed command's number, as in `readSession().cursor`;
    /// `journal_id` is the chain's genesis head. On `ladybug:` and
    /// `ladybug-memory:` `head` is `{sequence, id}`, as in `lastCommand()`,
    /// and `seq` equals `head.sequence`. Over an `offline:` journal export
    /// directory every field but `backend` is `null`. A read: it writes
    /// nothing, issues no receipt and, like every call, clears `lastCommand()`.
    #[napi(ts_return_type = "StoreIdentity")]
    pub fn store_identity(&mut self) -> Result<Value> {
        let r = self.inner.store_identity();
        self.done(r)
    }

    /// `pim app import FILE [--name N]`: `{file, name?, by?}`, `file`
    /// relative to `cwd`. Unlike the CLI, the handle does not create a
    /// missing store here: open it with `create` for a new one.
    #[napi(ts_args_type = "args: { file: string, name?: string, by?: string }")]
    pub fn app_import(&mut self, args: Value) -> Result<Value> {
        let r = self.inner.app_import(args).map(|o| o.data);
        self.done(r)
    }

    /// `pim app export APP [-o OUTPUT]`: `{app, output?}`.
    #[napi(ts_args_type = "args: { app: string, output?: string }")]
    pub fn app_export(&mut self, args: Value) -> Result<Value> {
        let r = self.inner.app_export(args).map(|o| o.data);
        self.done(r)
    }

    /// `pim app list`.
    #[napi]
    pub fn app_list(&mut self) -> Result<Value> {
        let r = self.inner.app_list(Value::Null).map(|o| o.data);
        self.done(r)
    }

    /// `pim app unbind NS`: `{ns, by?}`.
    #[napi(ts_args_type = "args: { ns: string, by?: string }")]
    pub fn app_unbind(&mut self, args: Value) -> Result<Value> {
        let r = self.inner.app_unbind(args).map(|o| o.data);
        self.done(r)
    }

    /// `pim namespace create NS`: `{ns, by?}`.
    #[napi(ts_args_type = "args: { ns: string, by?: string }")]
    pub fn namespace_create(&mut self, args: Value) -> Result<Value> {
        let r = self.inner.namespace_create(args).map(|o| o.data);
        self.done(r)
    }

    /// `pim namespace default [NS]`: `{ns?, by?}`; without `ns`, report
    /// the default.
    #[napi(ts_args_type = "args?: { ns?: string, by?: string }")]
    pub fn namespace_default(&mut self, args: Option<Value>) -> Result<Value> {
        let r = self
            .inner
            .namespace_default(args.unwrap_or(Value::Null))
            .map(|o| o.data);
        self.done(r)
    }

    /// `pim ref rm NODE REFERENCE`: `{node, reference, by?}`.
    #[napi(
        ts_args_type = "args: { node: string, reference: string, by?: string }",
        ts_return_type = "RefResult"
    )]
    pub fn ref_rm(&mut self, args: Value) -> Result<Value> {
        let r = self.inner.ref_rm(args).map(|o| o.data);
        self.done(r)
    }

    /// `run caller RUN`: the run's invocation binding (`binding` is `null`
    /// for a run started without one; Python `invocation_caller`).
    #[napi]
    pub fn invocation_caller(&mut self, run: String) -> Result<Value> {
        self.run_process(Ok((run_op_args("caller", run), None)))
    }
}

/// The arguments of the bound app's `run` command for `op` on `target`.
fn run_op_args(op: &str, target: String) -> BTreeMap<String, String> {
    BTreeMap::from([
        ("op".to_owned(), op.to_owned()),
        ("target".to_owned(), target),
    ])
}

/// The options object of a process helper. `null` or absent is `{}`; a key
/// with a `null` value is absent (Python `None`). An unknown key is refused
/// with `invalid_args`, as Python refuses an unknown keyword argument.
struct HelperOpts {
    method: &'static str,
    map: serde_json::Map<String, Value>,
}

impl HelperOpts {
    fn new(method: &'static str, opts: Option<Value>, allowed: &[&str]) -> pim_core::Result<Self> {
        let map = match opts.unwrap_or(Value::Null) {
            Value::Null => serde_json::Map::new(),
            Value::Object(map) => map,
            other => {
                return Err(pim_core::Error::InvalidArgs(format!(
                    "{method}: options must be an object, got {other}"
                )));
            }
        };
        if let Some(k) = map.keys().find(|k| !allowed.contains(&k.as_str())) {
            return Err(pim_core::Error::InvalidArgs(format!(
                "{method}: unknown option '{k}' (expected one of: {})",
                allowed.join(", ")
            )));
        }
        Ok(HelperOpts { method, map })
    }

    fn get(&self, key: &str) -> Option<&Value> {
        self.map.get(key).filter(|v| !v.is_null())
    }

    fn invalid(&self, key: &str, what: &str, got: &Value) -> pim_core::Error {
        pim_core::Error::InvalidArgs(format!(
            "{}: option '{key}' must be {what}, got {got}",
            self.method
        ))
    }

    fn string(&self, key: &str) -> pim_core::Result<Option<String>> {
        match self.get(key) {
            None => Ok(None),
            Some(Value::String(s)) => Ok(Some(s.clone())),
            Some(other) => Err(self.invalid(key, "a string", other)),
        }
    }

    fn required(&self, key: &str) -> pim_core::Result<String> {
        self.string(key)?.ok_or_else(|| {
            pim_core::Error::InvalidArgs(format!(
                "{}: missing required option '{key}'",
                self.method
            ))
        })
    }

    /// An integer option, as its decimal text (Python `str(n)`).
    fn integer(&self, key: &str) -> pim_core::Result<Option<String>> {
        match self.get(key) {
            None => Ok(None),
            Some(Value::Number(n)) => {
                if let Some(i) = n.as_i64() {
                    Ok(Some(i.to_string()))
                } else if let Some(u) = n.as_u64() {
                    Ok(Some(u.to_string()))
                } else {
                    match n.as_f64() {
                        Some(f) if f.is_finite() && f.fract() == 0.0 && f.abs() < 9.0e15 => {
                            Ok(Some((f as i64).to_string()))
                        }
                        _ => Err(self.invalid(key, "an integer", &Value::Number(n.clone()))),
                    }
                }
            }
            Some(other) => Err(self.invalid(key, "an integer", other)),
        }
    }

    fn flag(&self, key: &str) -> pim_core::Result<bool> {
        match self.get(key) {
            None => Ok(false),
            Some(Value::Bool(b)) => Ok(*b),
            Some(other) => Err(self.invalid(key, "a boolean", other)),
        }
    }

    /// An object option as JSON text (Python `json.dumps(dict(v))`).
    fn object_json(&self, key: &str) -> pim_core::Result<Option<String>> {
        match self.get(key) {
            None => Ok(None),
            Some(v @ Value::Object(_)) => Ok(Some(v.to_string())),
            Some(other) => Err(self.invalid(key, "an object", other)),
        }
    }

    /// Any JSON value as JSON text (Python `json.dumps(v)`).
    fn json(&self, key: &str) -> Option<String> {
        self.get(key).map(Value::to_string)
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
        ts_args_type = "args?: { kind?: string, status?: string, label?: string[], prop?: string[], 'prop-str'?: string[], stamp?: string, open?: boolean, closed?: boolean, limit?: number, namespace?: string }",
        ts_return_type = "NodeListResult"
    )]
    pub fn node_list(&self, args: Option<Value>) -> Result<Value> {
        self.execute("node_list", args)
    }

    #[napi(
        ts_args_type = "args: { id: string, namespace?: string }",
        ts_return_type = "NodeResult"
    )]
    pub fn node_show(&self, args: Value) -> Result<Value> {
        self.execute("node_show", Some(args))
    }

    #[napi(
        ts_args_type = "args: { node: string, namespace?: string }",
        ts_return_type = "RefResult"
    )]
    pub fn ref_list(&self, args: Value) -> Result<Value> {
        self.execute("ref_list", Some(args))
    }

    #[napi(
        ts_args_type = "args: { node: string, reference: string, namespace?: string }",
        ts_return_type = "RefRecord"
    )]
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

    #[napi(
        ts_args_type = "args?: { explain?: boolean | string, namespace?: string }",
        ts_return_type = "ReadinessResult"
    )]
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

/// The Rust signatures of the generic entries, without per-call options
/// (Rust callers and tests); JavaScript calls the `*_js` methods.
impl Pim {
    pub fn read_session(&mut self) -> Result<ReadSession> {
        self.read_session_js(None)
    }

    pub fn run(
        &mut self,
        command: String,
        args: Option<Value>,
        by: Option<String>,
    ) -> Result<Value> {
        self.run_js(command, args, by, None)
    }

    pub fn builtin(&mut self, id: String, args: Option<Value>) -> Result<Value> {
        self.builtin_js(id, args, None)
    }

    pub fn verb(&mut self, name: String, args: Option<Value>) -> Result<Value> {
        self.verb_js(name, args, None)
    }
}

impl Pim {
    fn call_verb(&mut self, name: &str, args: Value) -> Result<Value> {
        let r = self.inner.verb(name, args).map(|o| o.data);
        self.done(r)
    }

    /// Run the bound app's `run` command with prepared arguments and actor,
    /// recording an argument error as the last error like any other failure.
    fn run_process(
        &mut self,
        prepared: pim_core::Result<(BTreeMap<String, String>, Option<String>)>,
    ) -> Result<Value> {
        let r = prepared
            .and_then(|(args, by)| self.inner.run("run", &args, by.as_deref()))
            .map(|o| o.data);
        self.done(r)
    }

    /// Record the outcome of a call: a failure keeps its structured
    /// envelope error ([`Pim::last_error`]) and throws `[code] message`.
    /// A failure also clears [`Pim::last_command`]: the facade clears it on
    /// every call, and this covers a failure before the facade call
    /// (argument coercion, helper options).
    fn done<T>(&mut self, r: pim_core::Result<T>) -> Result<T> {
        match r {
            Ok(v) => {
                self.last_error = None;
                Ok(v)
            }
            Err(e) => {
                self.inner.clear_last_command();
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

/// `pim status`: `{version, schema_version}`. `version` is this package's
/// version (`@dixson3/pim-node`'s `package.json` version, which is the
/// crate version it is built from). Reads no store.
#[napi(ts_return_type = "StatusResult")]
pub fn status() -> Value {
    facade::status(env!("CARGO_PKG_VERSION")).data
}

/// `pim prime`: the agent primer for the store `opts` selects (`version`
/// is this package's version, as for [`status`]). Errors throw an `Error`
/// carrying `code`, `details` and `exitCode`.
#[napi(
    ts_args_type = "opts?: { store?: string, namespace?: string, app?: string, replica?: string, raw?: boolean, 'sidecar-log'?: boolean, 'compress-on-close'?: boolean, 'lock-timeout-ms'?: number, actor?: string, cwd?: string }",
    ts_return_type = "any"
)]
pub fn prime(env: Env, opts: Option<Value>) -> Result<Value> {
    facade::prime_value(
        Value::Null,
        opts.unwrap_or(Value::Null),
        env!("CARGO_PKG_VERSION"),
    )
    .map(|o| o.data)
    .map_err(|e| throw_doc(&env, DocError::from(e)))
}

/// `pim graph export FILE_DSN`: write the store `opts` selects to the new
/// EDN file `fileDsn` (`file:PATH`, relative to `cwd`; an existing file is
/// refused as `conflict`). Errors throw an `Error` carrying `code`,
/// `details` and `exitCode`.
#[napi(
    ts_args_type = "fileDsn: string, opts?: { store?: string, namespace?: string, app?: string, replica?: string, raw?: boolean, 'sidecar-log'?: boolean, 'compress-on-close'?: boolean, 'lock-timeout-ms'?: number, actor?: string, cwd?: string }",
    ts_return_type = "any"
)]
pub fn graph_export(env: Env, file_dsn: String, opts: Option<Value>) -> Result<Value> {
    facade::graph_export_value(&file_dsn, opts.unwrap_or(Value::Null))
        .map(|o| o.data)
        .map_err(|e| throw_doc(&env, DocError::from(e)))
}

/// `pim graph import FILE_DSN`: restore the EDN archive `fileDsn` to the
/// store `opts` selects, preserving its identity and command chain.
#[napi(
    ts_args_type = "fileDsn: string, opts?: { store?: string, namespace?: string, app?: string, replica?: string, raw?: boolean, 'sidecar-log'?: boolean, 'compress-on-close'?: boolean, 'lock-timeout-ms'?: number, actor?: string, cwd?: string }",
    ts_return_type = "any"
)]
pub fn graph_import(env: Env, file_dsn: String, opts: Option<Value>) -> Result<Value> {
    facade::graph_import_value(&file_dsn, opts.unwrap_or(Value::Null))
        .map(|o| o.data)
        .map_err(|e| throw_doc(&env, DocError::from(e)))
}

/// `pim graph import --fork FILE_DSN`: the same graph state in the store
/// `opts` selects, under a fresh store identity.
#[napi(
    ts_args_type = "fileDsn: string, opts?: { store?: string, namespace?: string, app?: string, replica?: string, raw?: boolean, 'sidecar-log'?: boolean, 'compress-on-close'?: boolean, 'lock-timeout-ms'?: number, actor?: string, cwd?: string }",
    ts_return_type = "any"
)]
pub fn graph_fork(env: Env, file_dsn: String, opts: Option<Value>) -> Result<Value> {
    facade::graph_fork_value(&file_dsn, opts.unwrap_or(Value::Null))
        .map(|o| o.data)
        .map_err(|e| throw_doc(&env, DocError::from(e)))
}

/// The digest pim records for a submitted result (ADR 0020): `kind`
/// `"complete"` (with `outputs` / `result`) or `"fail"` (with `reason`).
/// Pass it as `resultSha256` to have pim refuse a submission that does not
/// match (Python `result_digest`). `outputs` must be an object or `null`.
#[napi(
    ts_args_type = "kind: 'complete' | 'fail', outputs?: Record<string, unknown> | null, result?: unknown, reason?: string | null"
)]
pub fn result_digest(
    kind: String,
    outputs: Option<Value>,
    result: Option<Value>,
    reason: Option<String>,
) -> Result<String> {
    let outputs = outputs.unwrap_or(Value::Null);
    if !matches!(outputs, Value::Null | Value::Object(_)) {
        return Err(to_napi(pim_core::Error::InvalidArgs(format!(
            "resultDigest: outputs must be an object, got {outputs}"
        ))));
    }
    Ok(facade::result_digest(
        &kind,
        outputs,
        result.unwrap_or(Value::Null),
        reason.as_deref(),
    ))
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
