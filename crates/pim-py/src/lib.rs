//! pim-py: the native half (`pim._native`) of the Python binding.
//!
//! Deliberately thin: every call takes and returns JSON text, using the wire
//! shapes of `pim_node::facade` (shared with the Node binding). The Python
//! package (`python/pim`) parses that JSON into pydantic v2 models generated
//! from [`model_json_schema`], i.e. from pim-core's `schemars` derive. No
//! pyo3 type is shared with pydantic-core (plan risk R6: pydantic-core pins
//! a different pyo3), so the two never need to agree on a pyo3 version.

use std::sync::Mutex;

use pim_core::{Edge, ExternalRef, Node};
use pim_node::Facade;
use pyo3::create_exception;
use pyo3::exceptions::{PyException, PyValueError};
use pyo3::prelude::*;
use serde_json::Value;

create_exception!(
    _native,
    PimError,
    PyException,
    "A pim error; the message starts with a stable code, e.g. `[conflict] ...`."
);

fn to_py(e: pim_core::Error) -> PyErr {
    let msg = format!("[{}] {e}", e.code());
    match e {
        pim_core::Error::InvalidArgs(_) | pim_core::Error::AppSpecViolation { .. } => {
            PyValueError::new_err(msg)
        }
        _ => PimError::new_err(msg),
    }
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

/// A SQLite-backed pim store. JSON in, JSON out.
#[pyclass(module = "pim._native")]
struct Store {
    inner: Mutex<Facade>,
}

impl Store {
    fn with<T>(&self, f: impl FnOnce(&mut Facade) -> pim_core::Result<T>) -> PyResult<T> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| PimError::new_err("[internal_error] store mutex poisoned"))?;
        f(&mut guard).map_err(to_py)
    }
}

#[pymethods]
impl Store {
    /// Open (or create) a store at `path` (`":memory:"` for in-memory).
    #[new]
    #[pyo3(signature = (path, replica=None, namespace=None))]
    fn new(path: &str, replica: Option<&str>, namespace: Option<&str>) -> PyResult<Self> {
        let inner = Facade::open(path, replica, namespace).map_err(to_py)?;
        Ok(Store {
            inner: Mutex::new(inner),
        })
    }

    /// The default namespace.
    #[getter]
    fn namespace(&self) -> PyResult<String> {
        self.with(|f| Ok(f.namespace().to_owned()))
    }

    /// Apply a JSON array of mutations atomically; returns the report JSON.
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
    m.add_function(wrap_pyfunction!(model_json_schema, m)?)?;
    m.add("PimError", m.py().get_type::<PimError>())?;
    m.add("SCHEMA_VERSION", pim_core::SCHEMA_VERSION)?;
    Ok(())
}
