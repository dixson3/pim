//! The napi-rs classes exported to JavaScript: [`Pim`] (the envelope
//! mirror over `pim-app`) and [`PimStore`] (the original low-level API).
//!
//! Both are thin: every method forwards to [`crate::facade`] and maps a
//! `pim_core::Error` to a JS `Error` whose message is `[code] message`.
//!
//! [`doc`] (a module function, no store) runs a PIM EDN document operation
//! through [`crate::facade::doc`]. Its errors are JS `Error`s whose message
//! is `[code] message`, with `code` (the envelope code), `details` (the
//! CLI envelope's `details`) and `exitCode` set on them.

use napi::Env;
use napi::bindgen_prelude::{Error, Result, Status};
use napi_derive::napi;
use serde_json::Value;

use crate::facade::{self, DocError, Facade, OpenOpts};

fn to_napi(e: pim_core::Error) -> Error {
    let status = match e {
        pim_core::Error::InvalidArgs(_) | pim_core::Error::AppSpecViolation { .. } => {
            Status::InvalidArg
        }
        _ => Status::GenericFailure,
    };
    Error::new(status, format!("[{}] {e}", e.code()))
}

/// A pim store backed by SQLite (`pim-sqlite`).
#[napi]
pub struct PimStore {
    inner: Facade,
}

#[napi]
impl PimStore {
    /// Open (or create) a store at `path` (`":memory:"` for in-memory).
    /// `replica` and `namespace` default to `"local"`.
    #[napi(factory)]
    pub fn open(path: String, replica: Option<String>, namespace: Option<String>) -> Result<Self> {
        let inner =
            Facade::open(&path, replica.as_deref(), namespace.as_deref()).map_err(to_napi)?;
        Ok(PimStore { inner })
    }

    /// The default namespace of this handle.
    #[napi(getter)]
    pub fn namespace(&self) -> String {
        self.inner.namespace().to_owned()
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

    /// Query nodes: `{kind?, status?, label?, ids?, limit?}` -> Node[].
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
    /// Working directory (discovery, relative paths, gate commands).
    pub cwd: Option<String>,
    /// Replica id stamped on new iotas.
    pub replica: Option<String>,
    /// Create the store if it is missing (else a missing store is `not_found`).
    pub create: Option<bool>,
}

impl From<OpenOptions> for OpenOpts {
    fn from(o: OpenOptions) -> Self {
        OpenOpts {
            actor: o.actor,
            raw: o.raw.unwrap_or(false),
            cwd: o.cwd.map(Into::into),
            replica: o.replica,
            create: o.create.unwrap_or(false),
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
}

#[napi]
impl Pim {
    /// Open `store` (`sqlite:PATH` or `git:PATH`; `""` = discover from
    /// `cwd`) on `namespace` (default: the store's default namespace).
    #[napi(factory)]
    pub fn open(
        store: String,
        namespace: Option<String>,
        opts: Option<OpenOptions>,
    ) -> Result<Self> {
        let opts = opts.unwrap_or_default().into();
        let inner = facade::Pim::open(&store, namespace.as_deref(), opts).map_err(to_napi)?;
        Ok(Pim { inner })
    }

    /// The store URI (the envelope `store` field).
    #[napi(getter)]
    pub fn store_uri(&self) -> String {
        self.inner.store_uri().to_owned()
    }

    /// `pim init --app <app>` in `dir`: import the app, bind the handle's
    /// namespace and make it the default; writes `dir/.pim/pim.toml`.
    /// `args` = `{force?: boolean, by?: string}`.
    #[napi(ts_args_type = "dir: string, app: string, args?: { force?: boolean, by?: string }")]
    pub fn init(&mut self, dir: String, app: String, args: Option<Value>) -> Result<Value> {
        self.inner
            .init(&dir, &app, args.unwrap_or(Value::Null))
            .map_err(to_napi)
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
        self.inner
            .run(&command, &args, by.as_deref())
            .map_err(to_napi)
    }

    /// Run registry builtin `id` as the bound app enables it (its row's
    /// `defaults` apply); a builtin the app does not enable throws
    /// `[invalid_args]`, as the CLI does.
    #[napi(
        ts_args_type = "id: 'readiness' | 'gate.resolve' | 'gate.show' | 'process', args?: Record<string, string | boolean>"
    )]
    pub fn builtin(&mut self, id: String, args: Option<Value>) -> Result<Value> {
        let args = facade::coerce_args(args.unwrap_or(Value::Null)).map_err(to_napi)?;
        self.inner.builtin(&id, &args).map_err(to_napi)
    }
}

impl Pim {
    fn verb(&mut self, name: &str, args: Value) -> Result<Value> {
        self.inner.verb(name, args).map_err(to_napi)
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
