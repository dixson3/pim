//! Value encoding between PIM types and native column values.
//!
//! Lossless by construction: PIM property/edge values are stored as the
//! canonical JSON text of the exact `serde_json::Value` (the workspace
//! enables `float_roundtrip`, so floats round-trip bit-exactly and integers
//! keep their `u64`/`i64` representation); lamports are native `UINT64`
//! (never narrowed to `INT64`); ids are lowercase hex.

use lbug::{LogicalType, Value};
use pim_core::model::canonical_json;
use pim_core::{Iota, Stamp};

use crate::error::{Error, Result};

/// Canonical JSON text (sorted keys, no whitespace).
pub fn json_text(v: &serde_json::Value) -> String {
    let mut s = String::new();
    canonical_json(v, &mut s);
    s
}

/// Parse stored JSON text.
pub fn parse_json(s: &str) -> Result<serde_json::Value> {
    serde_json::from_str(s).map_err(|e| Error::Decode(format!("stored JSON: {e}")))
}

/// Canonical payload of an original event: every field (including `at`),
/// sorted keys. This is the event's stored, authoritative form.
pub fn event_payload(iota: &Iota) -> String {
    let v = serde_json::to_value(iota).expect("iota is always serializable");
    json_text(&v)
}

/// Decode an original event payload with the closed (strict) journal shape.
pub fn decode_event(payload: &str) -> Result<Iota> {
    serde_json::from_str(payload).map_err(|e| Error::Decode(format!("event payload: {e}")))
}

/// Unambiguous composite key: compact JSON array of the parts.
pub fn key(parts: &[&str]) -> String {
    serde_json::to_string(parts).expect("strings serialize")
}

/// Event identity key `[ns, lamport, replica]`.
pub fn event_key(iota: &Iota) -> String {
    serde_json::to_string(&(iota.ns.as_str(), iota.lamport, iota.replica.as_str()))
        .expect("serializable")
}

pub fn s(v: impl Into<String>) -> Value {
    Value::String(v.into())
}

pub fn opt_s(v: Option<impl Into<String>>) -> Value {
    match v {
        Some(v) => Value::String(v.into()),
        None => Value::Null(LogicalType::String),
    }
}

pub fn u(v: u64) -> Value {
    Value::UInt64(v)
}

pub fn opt_u(v: Option<u64>) -> Value {
    match v {
        Some(v) => Value::UInt64(v),
        None => Value::Null(LogicalType::UInt64),
    }
}

pub fn i(v: i64) -> Value {
    Value::Int64(v)
}

pub fn opt_i(v: Option<i64>) -> Value {
    match v {
        Some(v) => Value::Int64(v),
        None => Value::Null(LogicalType::Int64),
    }
}

pub fn b(v: bool) -> Value {
    Value::Bool(v)
}

/// Stamp as `(lamport, replica)` params.
pub fn stamp_params(st: Option<&Stamp>) -> (Value, Value) {
    (
        opt_u(st.map(|s| s.lamport)),
        opt_s(st.map(|s| s.replica.as_str().to_string())),
    )
}

// ---- row decoding -------------------------------------------------------

fn bad(what: &str, v: &Value) -> Error {
    Error::Decode(format!("{what}: unexpected native value {v:?}"))
}

pub fn get_s(row: &[Value], i: usize, what: &str) -> Result<String> {
    match row.get(i) {
        Some(Value::String(s)) => Ok(s.clone()),
        Some(v) => Err(bad(what, v)),
        None => Err(Error::Decode(format!("{what}: missing column {i}"))),
    }
}

pub fn get_opt_s(row: &[Value], i: usize, what: &str) -> Result<Option<String>> {
    match row.get(i) {
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(Value::Null(_)) => Ok(None),
        Some(v) => Err(bad(what, v)),
        None => Err(Error::Decode(format!("{what}: missing column {i}"))),
    }
}

pub fn get_u(row: &[Value], i: usize, what: &str) -> Result<u64> {
    match row.get(i) {
        Some(Value::UInt64(n)) => Ok(*n),
        Some(v) => Err(bad(what, v)),
        None => Err(Error::Decode(format!("{what}: missing column {i}"))),
    }
}

pub fn get_opt_u(row: &[Value], i: usize, what: &str) -> Result<Option<u64>> {
    match row.get(i) {
        Some(Value::UInt64(n)) => Ok(Some(*n)),
        Some(Value::Null(_)) => Ok(None),
        Some(v) => Err(bad(what, v)),
        None => Err(Error::Decode(format!("{what}: missing column {i}"))),
    }
}

pub fn get_i(row: &[Value], i: usize, what: &str) -> Result<i64> {
    match row.get(i) {
        Some(Value::Int64(n)) => Ok(*n),
        Some(v) => Err(bad(what, v)),
        None => Err(Error::Decode(format!("{what}: missing column {i}"))),
    }
}

pub fn get_opt_i(row: &[Value], i: usize, what: &str) -> Result<Option<i64>> {
    match row.get(i) {
        Some(Value::Int64(n)) => Ok(Some(*n)),
        Some(Value::Null(_)) => Ok(None),
        Some(v) => Err(bad(what, v)),
        None => Err(Error::Decode(format!("{what}: missing column {i}"))),
    }
}

pub fn get_b(row: &[Value], i: usize, what: &str) -> Result<bool> {
    match row.get(i) {
        Some(Value::Bool(b)) => Ok(*b),
        Some(v) => Err(bad(what, v)),
        None => Err(Error::Decode(format!("{what}: missing column {i}"))),
    }
}

/// A stamp from `(lamport, replica)` columns; both NULL = none, one NULL =
/// damaged row.
pub fn get_stamp(row: &[Value], li: usize, ri: usize, what: &str) -> Result<Option<Stamp>> {
    match (get_opt_u(row, li, what)?, get_opt_s(row, ri, what)?) {
        (Some(lamport), Some(replica)) => Ok(Some(Stamp {
            lamport,
            replica: pim_core::ReplicaId::new(replica),
        })),
        (None, None) => Ok(None),
        _ => Err(Error::Decode(format!("{what}: half-null stamp"))),
    }
}

pub fn req_stamp(row: &[Value], li: usize, ri: usize, what: &str) -> Result<Stamp> {
    get_stamp(row, li, ri, what)?.ok_or_else(|| Error::Decode(format!("{what}: missing stamp")))
}
