//! `pim owner ...`: the per-store LadybugDB owner subcommands.
//!
//! Copyright (c) 2026 James Dixson (dixson3). MIT License.
//!
//! The owner subcommands take a LadybugDB store directory (`--store-dir`)
//! or project discovery, not a store URI. [`owner`] runs one and returns
//! what the CLI prints and how it exits: the envelope (translated from the
//! owner's own envelope), the human text, the process exit code, and
//! whether the output is JSON regardless of `--json`.
//!
//! Covered by data comparison with the `pim` executable
//! (crates/pim-cli/tests/embed_graph_owner.rs): `init`, `start`, `status`,
//! `stop`, `locate`, `identity`. Passed through without a data comparison:
//!
//! * `serve` runs the owner process itself until it is stopped; clients
//!   start it as a child, and its output is the owner protocol's start
//!   report, not command data.
//! * `client` is an interactive diagnostic session against a running owner.
//! * `maintenance` (`verify`, `rebuild`, `hold`) blocks or rewrites a store
//!   under the exclusive maintenance lock; `hold` holds it for a duration
//!   by design.
//! * `reconcile` needs a store whose directory was moved after its identity
//!   was claimed.
//! * `manifest` reports the SHA-256 of the executable that runs it, which
//!   differs between the `pim` executable and any embedder.
//! * `backup` and `restore-backup` write and read a full authority backup
//!   under the maintenance lock; their data is file paths and the backed-up
//!   chain.
//!
//! Each runs the same `pim_owner::cli::run` call the CLI makes today.

use pim_app::envelope::Envelope;
use serde_json::Map;

pub use pim_owner::cli::{LocatorArgs, OwnerCmd};
pub use pim_owner::client::OwnerCommand;

/// What [`owner`] returns: what the CLI prints and its exit code.
#[derive(Debug, Clone)]
pub struct OwnerOutput {
    /// The envelope the CLI prints with `--json` (success with the owner's
    /// `data`, or the owner's error code and message).
    pub envelope: Envelope,
    /// The text the CLI prints without `--json`: the `data` as pretty JSON,
    /// or the error message.
    pub human: String,
    /// The process exit code. `serve` keeps the owner protocol's codes
    /// (3 = already owned) that auto-starting clients rely on.
    pub exit_code: i32,
    /// `serve` always reports JSON (its parent may parse it).
    pub always_json: bool,
}

/// Run owner subcommand `cmd`. `owner_cmd` is the owner executable the
/// subcommand starts when it needs an owner (the CLI: its own executable,
/// `<exe> owner serve`).
pub fn owner(cmd: &OwnerCmd, owner_cmd: &OwnerCommand) -> OwnerOutput {
    let out = pim_owner::cli::run(cmd, owner_cmd);
    let serve = matches!(cmd, OwnerCmd::Serve(_));
    let ok = out.envelope["ok"] == serde_json::Value::Bool(true);
    let message = || {
        out.envelope["error"]["message"]
            .as_str()
            .unwrap_or("")
            .to_string()
    };
    let envelope = if ok {
        Envelope::success(out.envelope["data"].clone())
    } else {
        let code = out.envelope["error"]["code"]
            .as_str()
            .unwrap_or("internal_error");
        let mut env = Envelope::error(code, message(), Map::new());
        if serve && let Envelope::Error { exit_code, .. } = &mut env {
            *exit_code = out.exit;
        }
        env
    };
    let human = if ok {
        serde_json::to_string_pretty(&out.envelope["data"]).unwrap_or_default()
    } else {
        message()
    };
    OwnerOutput {
        exit_code: envelope.exit_code(),
        envelope,
        human,
        always_json: serve,
    }
}
