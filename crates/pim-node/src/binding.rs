//! The napi-rs class exported to JavaScript.

use napi::bindgen_prelude::{Error, Result, Status};
use napi_derive::napi;
use serde_json::Value;

use crate::facade::Facade;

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
