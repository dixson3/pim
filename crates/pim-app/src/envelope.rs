//! The grite JSON envelope emitted by every `--json` invocation.
//!
//! Success: `{"schema_version":1,"ok":true,"data":{...}}`
//! Error:   `{"schema_version":1,"ok":false,"error":{"code":"...","message":"...","details":{}}}`

use pim_core::{Error, SCHEMA_VERSION};
use serde::Serialize;
use serde_json::{Map, Value};

/// Error payload inside an error envelope.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ErrorBody {
    pub code: String,
    pub message: String,
    pub details: Map<String, Value>,
}

/// JSON envelope for CLI output.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(untagged)]
pub enum Envelope {
    Success {
        schema_version: u32,
        ok: bool,
        data: Value,
        /// The durable command receipt of a mutating command on a
        /// journal-authority store ([`receipt_json`]); absent for reads,
        /// stores without a command journal and transport backends.
        #[serde(skip_serializing_if = "Option::is_none")]
        command: Option<Value>,
    },
    Error {
        schema_version: u32,
        ok: bool,
        error: ErrorBody,
        /// Process exit code. Not serialized; derived from the code by
        /// default, but a core error may override it (e.g. an environment
        /// git error maps to 5 while a plain git error maps to 1).
        #[serde(skip)]
        exit_code: i32,
    },
}

impl Envelope {
    /// Build a success envelope around `data`.
    pub fn success(data: impl Serialize) -> Self {
        Envelope::Success {
            schema_version: SCHEMA_VERSION,
            ok: true,
            data: serde_json::to_value(data).unwrap_or(Value::Null),
            command: None,
        }
    }

    /// Attach the durable receipt of the command this invocation committed
    /// (if any) to a success envelope.
    pub fn with_receipt(mut self, receipt: Option<pim_core::authority::CommandReceipt>) -> Self {
        if let (Envelope::Success { command, .. }, Some(r)) = (&mut self, receipt) {
            *command = Some(receipt_json(&r));
        }
        self
    }

    /// Build an error envelope from a stable code, message, and details.
    pub fn error(code: &str, message: impl Into<String>, details: Map<String, Value>) -> Self {
        Envelope::Error {
            schema_version: SCHEMA_VERSION,
            ok: false,
            error: ErrorBody {
                code: code.to_string(),
                message: message.into(),
                details,
            },
            exit_code: exit_code_for(code),
        }
    }

    /// Build an error envelope from a core error, honouring its exit code.
    /// Typed command outcomes and freshness results keep their structure in
    /// `details` ([`error_details`]); they are never collapsed to a string.
    pub fn from_error(err: &Error) -> Self {
        let mut env = Envelope::error(err.code(), err.to_string(), error_details(err));
        if let Envelope::Error { exit_code, .. } = &mut env {
            *exit_code = err.exit_code();
        }
        env
    }

    /// Whether this envelope reports success.
    pub fn is_ok(&self) -> bool {
        matches!(self, Envelope::Success { .. })
    }

    /// Error code, if this is an error envelope.
    pub fn code(&self) -> Option<&str> {
        match self {
            Envelope::Success { .. } => None,
            Envelope::Error { error, .. } => Some(error.code.as_str()),
        }
    }

    /// Process exit code for this envelope.
    ///
    /// 0 success; 2 invalid_args / appspec_violation; 3 not_found; 4 conflict; 5 environment
    /// error (db_busy, not a git repo, missing config); 1 any other failure.
    pub fn exit_code(&self) -> i32 {
        match self {
            Envelope::Success { .. } => 0,
            Envelope::Error { exit_code, .. } => *exit_code,
        }
    }

    /// Serialize to a single-line JSON string.
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("envelope is always serializable")
    }
}

/// `details` member naming the contract reason of a refusal.
pub const CONTRACT_CODE: &str = "contract_code";

/// `details.reason` of a gate command refused by the handle's policy
/// ([`Error::GateCommandRefused`]).
pub const GATE_COMMAND_REFUSED: &str = "gate_command_refused";

/// Structured `details` of a core error.
///
/// * a command outcome (`command_rejected`, `authority_outcome_unknown`,
///   `committed_pending`): `{"command_status": <rejected |
///   authority_outcome_unknown | committed_pending>, "command": <the
///   complete typed outcome: rejection, unresolved publication, or the
///   durable receipt with its head and the native applied head>}`.
///   `committed_pending` is a **committed** command whose native
///   materialization has not completed; `authority_outcome_unknown` is
///   neither a rejection nor a success.
/// * `not_current`: `{"journal_head": n, "applied_head": m}`.
/// * `db_busy` from an `edn:` store lock wait ([`Error::LockWait`]):
///   `{"waited_ms": n, "lock_timeout_ms": m}`, the time this call waited
///   for the store's locks and the wait in force. Every other `db_busy`
///   has no details.
/// * a refusal under a consumer contract ([`Error::Contract`]; the attempt
///   contract of ADR 0020): `{"contract_code": <reason>}` added to the
///   details of the refusal it tags.
/// * a refused gate command ([`Error::GateCommandRefused`], code
///   `unsupported`): `{"reason": "gate_command_refused", "gate": <full hex
///   id>, "alias": <the gate's alias or null>, "commands": [{"condition",
///   "command", "cwd"}, ...]}`, one entry per command condition that would
///   have run; `cwd` is absolute.
/// * anything else: empty.
pub fn error_details(err: &Error) -> Map<String, Value> {
    let mut m = Map::new();
    match err {
        Error::Contract {
            contract_code,
            error,
        } => {
            m = error_details(error);
            m.insert(CONTRACT_CODE.into(), Value::from(*contract_code));
        }
        Error::CommandOutcome(o) => {
            m.insert("command_status".into(), Value::from(o.code()));
            m.insert(
                "command".into(),
                serde_json::to_value(o.as_ref()).unwrap_or(Value::Null),
            );
        }
        Error::LockWait {
            waited_ms,
            lock_timeout_ms,
            ..
        } => {
            m.insert("waited_ms".into(), Value::from(*waited_ms));
            m.insert("lock_timeout_ms".into(), Value::from(*lock_timeout_ms));
        }
        Error::NotCurrent { journal, applied } => {
            m.insert("journal_head".into(), Value::from(*journal));
            m.insert("applied_head".into(), Value::from(*applied));
        }
        Error::GateCommandRefused(r) => {
            m.insert("reason".into(), Value::from(GATE_COMMAND_REFUSED));
            m.insert("gate".into(), Value::from(r.gate.to_hex()));
            m.insert(
                "alias".into(),
                r.alias.clone().map_or(Value::Null, Value::from),
            );
            m.insert(
                "commands".into(),
                serde_json::to_value(&r.commands).unwrap_or(Value::Null),
            );
        }
        _ => {}
    }
    m
}

/// The success-envelope `command` member for a durable command receipt:
/// `{"status": "committed_applied", "journal_id", "command_id", "head":
/// {sequence, id}, "request", "event_count"}`.
pub fn receipt_json(r: &pim_core::authority::CommandReceipt) -> Value {
    serde_json::json!({
        "status": "committed_applied",
        "journal_id": r.journal_id,
        "command_id": r.command_id,
        "head": {"sequence": r.head.sequence, "id": r.head.id},
        "request": r.request,
        "event_count": r.event_count,
    })
}

/// Map a stable error code to a process exit code.
pub fn exit_code_for(code: &str) -> i32 {
    match code {
        "invalid_args" => 2,
        "appspec_violation" => 2,
        "not_found" => 3,
        "conflict" => 4,
        "db_busy" => 5,
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Stable error codes understood by front ends.
    const ERROR_CODES: &[&str] = &[
        "invalid_args",
        "appspec_violation",
        "not_found",
        "conflict",
        "db_busy",
        "io_error",
        "git_error",
        "wal_error",
        "internal_error",
        "unsupported",
    ];

    #[test]
    fn success_envelope_serializes_with_ok_true() {
        let env = Envelope::success(json!({"answer": 42}));
        let v: Value = serde_json::from_str(&env.to_json()).unwrap();
        assert_eq!(v["schema_version"], json!(1));
        assert_eq!(v["ok"], json!(true));
        assert_eq!(v["data"]["answer"], json!(42));
        assert!(v.get("error").is_none());
        assert_eq!(env.exit_code(), 0);
    }

    #[test]
    fn error_envelope_shape() {
        let env = Envelope::error("not_found", "no such thing", Map::new());
        let v: Value = serde_json::from_str(&env.to_json()).unwrap();
        assert_eq!(v["schema_version"], json!(1));
        assert_eq!(v["ok"], json!(false));
        assert_eq!(v["error"]["code"], json!("not_found"));
        assert_eq!(v["error"]["message"], json!("no such thing"));
        assert_eq!(v["error"]["details"], json!({}));
        assert!(v.get("data").is_none());
    }

    #[test]
    fn error_codes_map_to_exit_codes() {
        let expected = [
            ("invalid_args", 2),
            ("appspec_violation", 2),
            ("not_found", 3),
            ("conflict", 4),
            ("db_busy", 5),
            ("io_error", 1),
            ("git_error", 1),
            ("wal_error", 1),
            ("internal_error", 1),
            ("unsupported", 1),
        ];
        assert_eq!(expected.len(), ERROR_CODES.len());
        for (code, exit) in expected {
            assert!(ERROR_CODES.contains(&code), "{code} is a stable code");
            let env = Envelope::error(code, "m", Map::new());
            assert_eq!(env.exit_code(), exit, "exit code for {code}");
        }
    }

    #[test]
    fn core_errors_round_trip_through_envelope() {
        let cases = [
            Error::InvalidArgs("a".into()),
            Error::appspec("unknown_kind", "a"),
            Error::NotFound("a".into()),
            Error::Conflict("a".into()),
            Error::DbBusy("a".into()),
            Error::Io(std::io::Error::other("a")),
            Error::git("a"),
            Error::git_environment("not a git repo"),
            Error::Wal("a".into()),
            Error::Internal("a".into()),
            Error::Unsupported("a".into()),
        ];
        for err in cases {
            let env = Envelope::from_error(&err);
            assert_eq!(env.code(), Some(err.code()));
            assert_eq!(env.exit_code(), err.exit_code());
            assert!(ERROR_CODES.contains(&err.code()));
            let v: Value = serde_json::from_str(&env.to_json()).unwrap();
            assert!(v.get("exit_code").is_none(), "exit_code is not serialized");
        }
        assert_eq!(
            Envelope::from_error(&Error::git_environment("x")).exit_code(),
            5
        );
    }

    #[test]
    fn a_contract_refusal_adds_only_its_code_to_the_envelope() {
        let plain = Envelope::from_error(&Error::Conflict("stale_attempt: a".into()));
        let tagged = Envelope::from_error(
            &Error::Conflict("stale_attempt: a".into()).with_contract_code("stale_attempt"),
        );
        let (p, t): (Value, Value) = (
            serde_json::from_str(&plain.to_json()).unwrap(),
            serde_json::from_str(&tagged.to_json()).unwrap(),
        );
        assert_eq!(
            p["error"]["details"],
            json!({}),
            "message text is not a tag"
        );
        assert_eq!(
            t["error"]["details"],
            json!({"contract_code": "stale_attempt"})
        );
        assert_eq!(p["error"]["code"], t["error"]["code"]);
        assert_eq!(p["error"]["message"], t["error"]["message"]);
        assert_eq!(plain.exit_code(), tagged.exit_code());
        // Other structured details survive the tag.
        let nc = Error::NotCurrent {
            journal: 4,
            applied: 2,
        }
        .with_contract_code("x");
        assert_eq!(
            Value::Object(error_details(&nc)),
            json!({"journal_head": 4, "applied_head": 2, "contract_code": "x"})
        );
    }

    #[test]
    fn a_lock_wait_reports_its_numbers_and_other_db_busy_none() {
        let wait = Error::LockWait {
            message: "s.edn is in use".into(),
            waited_ms: 210,
            lock_timeout_ms: 200,
        };
        let env = Envelope::from_error(&wait);
        let v: Value = serde_json::from_str(&env.to_json()).unwrap();
        assert_eq!(v["error"]["code"], "db_busy");
        assert_eq!(env.exit_code(), 5);
        assert_eq!(
            v["error"]["details"],
            json!({"waited_ms": 210, "lock_timeout_ms": 200})
        );
        assert!(error_details(&Error::DbBusy("owner busy".into())).is_empty());
    }
}
