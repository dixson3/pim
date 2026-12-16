//! pim-py: the native half (`pim._native`) of the Python binding.
//!
//! Deliberately thin: every call takes and returns JSON text, using the wire
//! shapes of `pim_embed` (shared with the Node binding). The Python
//! package (`python/pim`) parses that JSON into pydantic v2 models generated
//! from [`model_json_schema`], i.e. from pim-core's `schemars` derive. No
//! pyo3 type is shared with pydantic-core (plan risk R6: pydantic-core pins
//! a different pyo3), so the two never need to agree on a pyo3 version.
//!
//! Native handles:
//!
//! * [`Pim`] — the envelope mirror over `pim_embed::Pim` (plan-005
//!   Epic 3): generic verbs, app commands and builtins against `ladybug:`
//!   `ladybug-memory:` and `edn:` stores (and read-only `offline:` inspection), each
//!   returning the CLI's `--json` `data` as JSON text.
//! * [`ReadSession`] — a committed EDN view shared across read operations.
//! * [`Store`] — the original low-level API over `pim_embed::Facade`.
//!
//! Plus the module function [`doc`]: PIM EDN document operations over
//! `pim_embed::doc` (no store handle), errors raised as
//! `PimError(code, message, details, exit_code)`.
//!
//! Errors are raised as the Python package's `pim.PimError(code, message, details, exit_code)`
//! (registered at import via `_set_error_type`); `Store` keeps raising
//! `ValueError` for `invalid_args` / `app_spec_violation`.

use std::sync::Mutex;

use pim_core::{Edge, ExternalRef, Node};
use pim_embed::Facade;
use pim_embed::{DOC_OPS, DocError, LockBudget, OpenOpts, Pim as FacadePim, VERBS, coerce_args};
use pyo3::create_exception;
use pyo3::exceptions::{PyException, PyValueError};
use pyo3::prelude::*;
use pyo3::sync::PyOnceLock;
use pyo3::types::{PyBool, PyInt, PyType};
use serde_json::Value;

create_exception!(
    _native,
    PimError,
    PyException,
    "A pim error; the message starts with a stable code, e.g. `[conflict] ...`."
);

/// The Python-level `pim.PimError(code, message, details, exit_code)` class, once registered.
static ERROR_TYPE: PyOnceLock<Py<PyType>> = PyOnceLock::new();

/// Register the exception class pim errors are raised as; it is called
/// `cls(code, message)`. Without it, errors are `_native.PimError`.
#[pyfunction]
fn _set_error_type(py: Python<'_>, cls: Bound<'_, PyType>) -> PyResult<()> {
    let _ = ERROR_TYPE.set(py, cls.unbind());
    Ok(())
}

/// A pim error as the registered `PimError(code, message, None, exit_code)`.
fn pim_err(code: &str, message: String, exit_code: i32) -> PyErr {
    Python::attach(|py| match ERROR_TYPE.get(py) {
        Some(ty) => PyErr::from_type(
            ty.bind(py).clone(),
            (code.to_owned(), message, py.None(), exit_code),
        ),
        None => PimError::new_err(format!("[{code}] {message}")),
    })
}

/// A document error as `PimError(code, message, details, exit_code)`
/// (`details` = the CLI envelope's `details` as a dict, `exit_code` = the
/// CLI's process exit code).
fn doc_err(e: DocError) -> PyErr {
    Python::attach(|py| {
        let Some(ty) = ERROR_TYPE.get(py) else {
            return PimError::new_err(e.to_string());
        };
        let details = Value::Object(e.details).to_string();
        match py
            .import("json")
            .and_then(|json| json.call_method1("loads", (details,)))
        {
            Ok(d) => PyErr::from_type(
                ty.bind(py).clone(),
                (e.code, e.message, d.unbind(), e.exit_code),
            ),
            Err(err) => err,
        }
    })
}

/// `pim_core::Error` -> `PimError(code, message, details, exit_code)`.
/// `details` is the CLI envelope's `details` dict: typed command outcomes
/// (`command_rejected`, `authority_outcome_unknown`, `committed_pending`)
/// carry `command_status` and the complete typed outcome in `command`;
/// `not_current` carries `journal_head` / `applied_head`. They are never
/// collapsed to a string.
fn to_pim_err(e: pim_core::Error) -> PyErr {
    doc_err(DocError::from(e))
}

/// The low-level `Store` mapping: argument errors stay `ValueError`.
fn to_py(e: pim_core::Error) -> PyErr {
    match e.untagged() {
        pim_core::Error::InvalidArgs(_) | pim_core::Error::AppSpecViolation { .. } => {
            PyValueError::new_err(format!("[{}] {e}", e.code()))
        }
        _ => to_pim_err(e),
    }
}

/// Parse a JSON argument (`None` = `null`); a parse failure is `invalid_args`.
fn parse_arg(json: Option<&str>, what: &str) -> PyResult<Value> {
    match json {
        None => Ok(Value::Null),
        Some(j) => {
            serde_json::from_str(j).map_err(|e| pim_err("invalid_args", format!("{what}: {e}"), 2))
        }
    }
}

/// A per-call lock wait (`lock_timeout_ms`): `None`, or a whole
/// non-negative `int` of milliseconds. Anything else (a negative or
/// fractional value, a `bool`, a string) is `invalid_args`.
fn lock_bound(value: Option<&Bound<'_, PyAny>>) -> PyResult<Option<u64>> {
    let Some(v) = value.filter(|v| !v.is_none()) else {
        return Ok(None);
    };
    if v.is_instance_of::<PyInt>()
        && !v.is_instance_of::<PyBool>()
        && let Ok(ms) = v.extract::<u64>()
    {
        return Ok(Some(ms));
    }
    let shown = v.repr().map(|r| r.to_string()).unwrap_or_default();
    Err(pim_err(
        "invalid_args",
        format!(
            "lock_timeout_ms: expected a whole non-negative number of milliseconds, got {shown}"
        ),
        2,
    ))
}

fn parse(json: &str, what: &str) -> PyResult<Value> {
    serde_json::from_str(json).map_err(|e| PyValueError::new_err(format!("{what}: {e}")))
}

fn opt_parse(json: Option<&str>, what: &str) -> PyResult<Option<Value>> {
    json.map(|j| parse(j, what)).transpose()
}

fn dump(v: &Value) -> String {
    v.to_string()
}

/// The low-level store handle (LadybugDB): `":memory:"` is owned by this
/// handle; a directory path (or `ladybug:DIR`) is a persistent store reached
/// through its owner (the wheel's bundled, verified `pim-owner`). JSON in,
/// JSON out.
#[pyclass(module = "pim._native")]
struct Store {
    inner: Mutex<Facade>,
}

impl Store {
    fn with<T>(&self, f: impl FnOnce(&mut Facade) -> pim_core::Result<T>) -> PyResult<T> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| pim_err("internal_error", "store mutex poisoned".into(), 1))?;
        f(&mut guard).map_err(to_py)
    }
}

#[pymethods]
impl Store {
    /// Open (or create) a store at `path` (`":memory:"` for in-memory, a
    /// directory or `ladybug:DIR` for a persistent owner-served store).
    #[new]
    #[pyo3(signature = (path, replica=None, namespace=None))]
    fn new(path: &str, replica: Option<&str>, namespace: Option<&str>) -> PyResult<Self> {
        let inner = Facade::open(path, replica, namespace).map_err(to_py)?;
        Ok(Store {
            inner: Mutex::new(inner),
        })
    }

    fn close(&self) -> PyResult<()> {
        self.with(|f| {
            f.close();
            Ok(())
        })
    }

    /// The default namespace.
    #[getter]
    fn namespace(&self) -> PyResult<String> {
        self.with(|f| Ok(f.namespace().to_owned()))
    }

    /// Backend name (`ladybug`).
    #[getter]
    fn backend(&self) -> PyResult<String> {
        self.with(|f| Ok(f.backend().to_owned()))
    }

    /// Apply a JSON array of mutations atomically; returns the report JSON.
    /// The envelope is checked (only `op`, `target` and `by`; see the
    /// facade's wire format), but this low-level facade bypasses the app
    /// layer: process run state written through it is not guarded.
    #[pyo3(signature = (mutations_json, namespace=None))]
    fn apply(&self, mutations_json: &str, namespace: Option<&str>) -> PyResult<String> {
        let muts = parse(mutations_json, "mutations")?;
        self.with(|f| f.apply(&muts, namespace)).map(|v| dump(&v))
    }

    /// Create one node; returns its 64-hex id.
    #[pyo3(signature = (kind, props_json=None, namespace=None))]
    fn create(
        &self,
        kind: &str,
        props_json: Option<&str>,
        namespace: Option<&str>,
    ) -> PyResult<String> {
        let props = opt_parse(props_json, "props")?;
        self.with(|f| f.create(kind, props.as_ref(), namespace))
    }

    /// Node JSON for `id`, or `None`.
    fn get(&self, id: &str) -> PyResult<Option<String>> {
        self.with(|f| f.get(id)).map(|o| o.map(|v| dump(&v)))
    }

    /// JSON array of nodes matching the query object JSON.
    #[pyo3(signature = (query_json=None, namespace=None))]
    fn query(&self, query_json: Option<&str>, namespace: Option<&str>) -> PyResult<String> {
        let q = opt_parse(query_json, "query")?;
        self.with(|f| f.query(q.as_ref(), namespace))
            .map(|v| dump(&v))
    }
}

/// An open pim store handle over `pim-app` (`pim_embed::Pim`).
/// JSON text in, JSON text out; the Python `pim.Pim` wraps it.
#[pyclass(module = "pim._native", name = "Pim")]
struct Pim {
    inner: Mutex<FacadePim>,
}

impl Pim {
    /// Run `f` on the handle with the GIL released (gate commands may run
    /// shell processes).
    fn with<T: Send>(
        &self,
        py: Python<'_>,
        f: impl FnOnce(&mut FacadePim) -> pim_core::Result<T> + Send,
    ) -> PyResult<T> {
        let res = py.detach(|| {
            let mut guard = self.inner.lock().map_err(|_| None)?;
            f(&mut guard).map_err(Some)
        });
        res.map_err(|e| match e {
            Some(e) => to_pim_err(e),
            None => pim_err("internal_error", "pim handle mutex poisoned".into(), 1),
        })
    }

    /// A call's arguments, parsed before the call reaches the handle. A
    /// parse failure clears the handle's last receipt, as every handle call
    /// does, so the failed call leaves no `last_command()`.
    fn args<T>(&self, parsed: PyResult<T>) -> PyResult<T> {
        if parsed.is_err()
            && let Ok(mut p) = self.inner.lock()
        {
            p.clear_last_command();
        }
        parsed
    }
}

#[pymethods]
impl Pim {
    /// Open `store` (`ladybug:DIR` = persistent, owner-served;
    /// `ladybug-memory:` = owned by this handle; `edn:PATH` = a store kept
    /// in the EDN file PATH, opened per call;
    /// `offline:PATH` = read-only;
    /// omitted or `""` = discover from `cwd`) on `namespace`. A persistent store
    /// auto-starts the wheel's bundled, verified owner when none is live. `opts_json` is the `OpenOpts` object
    /// (`actor`, `raw`, `cwd`, `replica`, `create`, `lock_timeout_ms`, ...).
    #[new]
    #[pyo3(signature = (store="", namespace=None, opts_json=None))]
    fn new(
        py: Python<'_>,
        store: &str,
        namespace: Option<String>,
        opts_json: Option<&str>,
    ) -> PyResult<Self> {
        let opts =
            OpenOpts::from_value(parse_arg(opts_json, "open options")?).map_err(to_pim_err)?;
        let inner = py
            .detach(|| FacadePim::open(store, namespace.as_deref(), opts))
            .map_err(to_pim_err)?;
        Ok(Pim {
            inner: Mutex::new(inner),
        })
    }

    /// Capture an EDN view. `lock_timeout_ms` bounds this call's lock waits
    /// only ([`LockBudget`]); the handle's setting is unchanged.
    #[pyo3(signature = (*, lock_timeout_ms=None))]
    fn read_session(
        &self,
        py: Python<'_>,
        lock_timeout_ms: Option<Bound<'_, PyAny>>,
    ) -> PyResult<ReadSession> {
        let bound = self.args(lock_bound(lock_timeout_ms.as_ref()))?;
        self.with(py, move |p| {
            let _budget = LockBudget::enter(bound);
            p.read_session()
        })
        .map(ReadSession)
    }

    /// The durable receipt of the last mutating command this handle
    /// committed on a journal-authority store, as JSON text (`{"status":
    /// "committed_applied", "journal_id", "command_id", "head": {"sequence",
    /// "id"}, "request", "event_count"}`), or `None` when the last call
    /// committed nothing (a read, a failure, a store without a command journal).
    fn last_command(&self, py: Python<'_>) -> PyResult<Option<String>> {
        self.with(py, |p| Ok(p.last_command().map(dump)))
    }

    /// The store URI (the envelope `store` field).
    #[getter]
    fn store_uri(&self, py: Python<'_>) -> PyResult<String> {
        self.with(py, |p| Ok(p.store_uri().to_owned()))
    }

    /// The namespace this handle was opened on, if one was given.
    #[getter]
    fn namespace(&self, py: Python<'_>) -> PyResult<Option<String>> {
        self.with(py, |p| Ok(p.namespace().map(str::to_owned)))
    }

    /// `pim init --app <app>` in `dir`; `args_json` = `{force?, by?}`.
    #[pyo3(signature = (dir, app, args_json=None))]
    fn init(
        &self,
        py: Python<'_>,
        dir: String,
        app: String,
        args_json: Option<&str>,
    ) -> PyResult<String> {
        let args = self.args(parse_arg(args_json, "init arguments"))?;
        self.with(py, |p| p.init(&dir, &app, args))
            .map(|o| o.data)
            .map(|v| v.to_string())
    }

    fn batch(&self, py: Python<'_>, ops_json: &str) -> PyResult<String> {
        let ops = self.args(parse_arg(Some(ops_json), "batch operations"))?;
        self.with(py, |p| p.batch(ops))
            .map(|o| o.data)
            .map(|v| v.to_string())
    }

    fn compress(&self, py: Python<'_>, args_json: &str) -> PyResult<String> {
        let args = self.args(parse_arg(Some(args_json), "compress arguments"))?;
        self.with(py, |p| p.compress(args))
            .map(|o| o.data)
            .map(|v| v.to_string())
    }

    /// Generic verb `name` (one of `VERBS`) with its JSON argument object.
    /// `lock_timeout_ms` bounds this call's lock waits only.
    #[pyo3(signature = (name, args_json=None, *, lock_timeout_ms=None))]
    fn verb(
        &self,
        py: Python<'_>,
        name: String,
        args_json: Option<&str>,
        lock_timeout_ms: Option<Bound<'_, PyAny>>,
    ) -> PyResult<String> {
        let bound = self.args(lock_bound(lock_timeout_ms.as_ref()))?;
        let args = self.args(parse_arg(args_json, "verb arguments"))?;
        self.with(py, move |p| {
            let _budget = LockBudget::enter(bound);
            p.verb(&name, args)
        })
        .map(|o| o.data)
        .map(|v| v.to_string())
    }

    /// The bound app's command `command`; `args_json` is an object of
    /// strings and booleans. `lock_timeout_ms` bounds this call's lock
    /// waits only.
    #[pyo3(signature = (command, args_json=None, by=None, *, lock_timeout_ms=None))]
    fn run(
        &self,
        py: Python<'_>,
        command: String,
        args_json: Option<&str>,
        by: Option<String>,
        lock_timeout_ms: Option<Bound<'_, PyAny>>,
    ) -> PyResult<String> {
        let bound = self.args(lock_bound(lock_timeout_ms.as_ref()))?;
        let args = self.args(
            parse_arg(args_json, "command arguments")
                .and_then(|a| coerce_args(a).map_err(to_pim_err)),
        )?;
        self.with(py, move |p| {
            let _budget = LockBudget::enter(bound);
            p.run(&command, &args, by.as_deref())
        })
        .map(|o| o.data)
        .map(|v| v.to_string())
    }

    /// The open store's identity and head as JSON text (`Pim::store_identity`).
    fn store_identity(&self, py: Python<'_>) -> PyResult<String> {
        self.with(py, |p| p.store_identity()).map(|v| v.to_string())
    }

    /// `pim app import`: `{file, name?, by?}`.
    #[pyo3(signature = (args_json=None))]
    fn app_import(&self, py: Python<'_>, args_json: Option<&str>) -> PyResult<String> {
        let args = self.args(parse_arg(args_json, "app import arguments"))?;
        self.with(py, |p| p.app_import(args))
            .map(|o| o.data.to_string())
    }

    /// `pim app export`: `{app, output?}`.
    #[pyo3(signature = (args_json=None))]
    fn app_export(&self, py: Python<'_>, args_json: Option<&str>) -> PyResult<String> {
        let args = self.args(parse_arg(args_json, "app export arguments"))?;
        self.with(py, |p| p.app_export(args))
            .map(|o| o.data.to_string())
    }

    /// `pim app list`.
    fn app_list(&self, py: Python<'_>) -> PyResult<String> {
        self.with(py, |p| p.app_list(Value::Null))
            .map(|o| o.data.to_string())
    }

    /// `pim app unbind`: `{ns, by?}`.
    #[pyo3(signature = (args_json=None))]
    fn app_unbind(&self, py: Python<'_>, args_json: Option<&str>) -> PyResult<String> {
        let args = self.args(parse_arg(args_json, "app unbind arguments"))?;
        self.with(py, |p| p.app_unbind(args))
            .map(|o| o.data.to_string())
    }

    /// `pim namespace create`: `{ns, by?}`.
    #[pyo3(signature = (args_json=None))]
    fn namespace_create(&self, py: Python<'_>, args_json: Option<&str>) -> PyResult<String> {
        let args = self.args(parse_arg(args_json, "namespace create arguments"))?;
        self.with(py, |p| p.namespace_create(args))
            .map(|o| o.data.to_string())
    }

    /// `pim namespace default`: `{ns?, by?}`.
    #[pyo3(signature = (args_json=None))]
    fn namespace_default(&self, py: Python<'_>, args_json: Option<&str>) -> PyResult<String> {
        let args = self.args(parse_arg(args_json, "namespace default arguments"))?;
        self.with(py, |p| p.namespace_default(args))
            .map(|o| o.data.to_string())
    }

    /// `pim ref rm`: `{node, reference, by?}`.
    #[pyo3(signature = (args_json=None))]
    fn ref_rm(&self, py: Python<'_>, args_json: Option<&str>) -> PyResult<String> {
        let args = self.args(parse_arg(args_json, "ref rm arguments"))?;
        self.with(py, |p| p.ref_rm(args))
            .map(|o| o.data.to_string())
    }

    /// Registry builtin `id` as the bound app enables it.
    /// `lock_timeout_ms` bounds this call's lock waits only.
    #[pyo3(signature = (id, args_json=None, *, lock_timeout_ms=None))]
    fn builtin(
        &self,
        py: Python<'_>,
        id: String,
        args_json: Option<&str>,
        lock_timeout_ms: Option<Bound<'_, PyAny>>,
    ) -> PyResult<String> {
        let bound = self.args(lock_bound(lock_timeout_ms.as_ref()))?;
        let args = self.args(
            parse_arg(args_json, "builtin arguments")
                .and_then(|a| coerce_args(a).map_err(to_pim_err)),
        )?;
        self.with(py, move |p| {
            let _budget = LockBudget::enter(bound);
            p.builtin(&id, &args)
        })
        .map(|o| o.data)
        .map(|v| v.to_string())
    }
}

#[pyclass(module = "pim._native")]
struct ReadSession(pim_embed::ReadSession);

#[pymethods]
impl ReadSession {
    fn cursor(&self) -> String {
        self.0.cursor().to_string()
    }

    fn read(&self, py: Python<'_>, verb: &str, args_json: &str) -> PyResult<String> {
        let args = parse_arg(Some(args_json), "read arguments")?;
        py.detach(|| self.0.execute(verb, args))
            .map(|v| v.to_string())
            .map_err(to_pim_err)
    }
}

/// Run PIM EDN document operation `op` (`pim doc <op>`, one of `DOC_OPS`)
/// with its strict JSON argument object; returns the CLI's `--json` `data`
/// as JSON text. `opts_json` is `{actor?, replica?, cwd?}`. Errors raise
/// `PimError(code, message, details, exit_code)`. Document arguments are paths; no
/// store handle is involved.
#[pyfunction]
#[pyo3(signature = (op, args_json=None, opts_json=None))]
fn doc(
    py: Python<'_>,
    op: String,
    args_json: Option<&str>,
    opts_json: Option<&str>,
) -> PyResult<String> {
    let args = parse_arg(args_json, "document arguments")?;
    let opts = parse_arg(opts_json, "document options")?;
    py.detach(|| pim_embed::doc_value(&op, args, opts))
        .map(|v| v.to_string())
        .map_err(doc_err)
}

/// This binding build's identity as JSON text: the linked native engine,
/// the owner identity it requires, the extension's path and SHA-256, the
/// bundled owner's verification outcome and the supported owner platforms.
#[pyfunction]
fn native_identity(py: Python<'_>) -> String {
    py.detach(|| pim_embed::bundle::native_identity(None).to_string())
}

/// The versioned capability manifest (ADR 0020) as JSON text; `args_json`
/// = `{"require-contract"?: N, "require"?: [CAP...]}` raises
/// `PimError("unsupported")` (`contract_unsupported: ...`) when not offered.
#[pyfunction]
#[pyo3(signature = (args_json=None))]
fn capabilities(py: Python<'_>, args_json: Option<&str>) -> PyResult<String> {
    let args = parse_arg(args_json, "capability requirements")?;
    py.detach(|| pim_embed::capabilities(args))
        .map(|v| v.to_string())
        .map_err(to_pim_err)
}

/// `pim status` as JSON text: `{version, schema_version}`, `version` being
/// this package's version (the crate version the wheel is built from).
#[pyfunction]
fn status() -> String {
    pim_embed::status(env!("CARGO_PKG_VERSION"))
        .data
        .to_string()
}

/// `pim prime` for the store `opts_json` (the CLI's global options by flag
/// name, plus `cwd`) selects, with this package's version.
#[pyfunction]
#[pyo3(signature = (opts_json=None))]
fn prime(py: Python<'_>, opts_json: Option<&str>) -> PyResult<String> {
    let opts = parse_arg(opts_json, "store options")?;
    py.detach(|| pim_embed::prime_value(Value::Null, opts, env!("CARGO_PKG_VERSION")))
        .map(|o| o.data.to_string())
        .map_err(to_pim_err)
}

/// `pim graph export FILE_DSN` / `import` / `import --fork` (`op` =
/// `export`, `import`, `fork`) for the store `opts_json` selects.
#[pyfunction]
#[pyo3(signature = (op, file_dsn, opts_json=None))]
fn graph(py: Python<'_>, op: &str, file_dsn: &str, opts_json: Option<&str>) -> PyResult<String> {
    let opts = parse_arg(opts_json, "store options")?;
    let entry = match op {
        "export" => pim_embed::graph_export_value,
        "import" => pim_embed::graph_import_value,
        "fork" => pim_embed::graph_fork_value,
        other => {
            return Err(pim_err(
                "invalid_args",
                format!("unknown graph operation {other:?}"),
                2,
            ));
        }
    };
    py.detach(|| entry(file_dsn, opts))
        .map(|o| o.data.to_string())
        .map_err(to_pim_err)
}

/// The digest of a submitted result (ADR 0020): `kind` is `complete` or
/// `fail`; `outputs_json` / `result_json` are JSON text or None.
#[pyfunction]
#[pyo3(signature = (kind, outputs_json=None, result_json=None, reason=None))]
fn result_digest(
    kind: &str,
    outputs_json: Option<&str>,
    result_json: Option<&str>,
    reason: Option<&str>,
) -> PyResult<String> {
    let outputs = parse_arg(outputs_json, "outputs")?;
    let result = parse_arg(result_json, "result")?;
    Ok(pim_embed::result_digest(kind, outputs, result, reason))
}

/// JSON Schema (draft 2020-12, from pim-core's `schemars` derive) with one
/// `$defs` entry per model type: `Node`, `Edge`, `ExternalRef` and the types
/// they reference. This is the input of `scripts/gen_models.py`.
#[pyfunction]
fn model_json_schema() -> PyResult<String> {
    let mut defs = serde_json::Map::new();
    for (name, schema) in [
        ("Node", schemars::schema_for!(Node)),
        ("Edge", schemars::schema_for!(Edge)),
        ("ExternalRef", schemars::schema_for!(ExternalRef)),
    ] {
        let mut v = serde_json::to_value(&schema)
            .map_err(|e| PimError::new_err(format!("[internal_error] {e}")))?;
        if let Some(obj) = v.as_object_mut() {
            if let Some(Value::Object(sub)) = obj.remove("$defs") {
                defs.extend(sub);
            }
            obj.remove("$schema");
        }
        defs.insert(name.to_owned(), v);
    }
    let root = serde_json::json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": "PimModel",
        "$defs": defs,
    });
    serde_json::to_string_pretty(&root).map_err(|e| PimError::new_err(e.to_string()))
}

#[pymodule]
fn _native(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<Store>()?;
    m.add_class::<Pim>()?;
    m.add_class::<ReadSession>()?;
    m.add_function(wrap_pyfunction!(model_json_schema, m)?)?;
    m.add_function(wrap_pyfunction!(_set_error_type, m)?)?;
    m.add_function(wrap_pyfunction!(doc, m)?)?;
    m.add_function(wrap_pyfunction!(native_identity, m)?)?;
    m.add_function(wrap_pyfunction!(capabilities, m)?)?;
    m.add_function(wrap_pyfunction!(result_digest, m)?)?;
    m.add_function(wrap_pyfunction!(status, m)?)?;
    m.add_function(wrap_pyfunction!(prime, m)?)?;
    m.add_function(wrap_pyfunction!(graph, m)?)?;
    m.add("VERBS", VERBS.to_vec())?;
    m.add("DOC_OPS", DOC_OPS.to_vec())?;
    m.add("PimError", m.py().get_type::<PimError>())?;
    m.add("SCHEMA_VERSION", pim_core::SCHEMA_VERSION)?;
    m.add("REDACTION_MARKER", pim_embed::REDACTION_MARKER)?;
    Ok(())
}
