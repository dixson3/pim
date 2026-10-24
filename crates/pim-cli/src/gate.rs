//! `pim gate resolve|show`: transitional shim over the `gate.resolve` and
//! `gate.show` builtins ([`crate::builtins`]); removed once the verbs are
//! exposed only through an AppSpec's `[[commands]]` (plan-004 Issue 2.2).

use std::path::{Path, PathBuf};

use clap::{Args, Subcommand};
use pim_core::Result;
use serde_json::Value;

use crate::builtins::gate_resolve::{self, ResolveOpts};
use crate::builtins::{Invocation, gate_show};
use crate::store::GlobalArgs;

/// `pim gate` arguments.
#[derive(Debug, Args)]
pub struct GateArgs {
    #[command(subcommand)]
    command: GateCommand,
}

#[derive(Debug, Subcommand)]
enum GateCommand {
    /// Resolve (or run) a gate's conditions; closes it when satisfied.
    Resolve(ResolveArgs),
    /// Show a gate's evaluated state.
    Show(ShowArgs),
}

#[derive(Debug, Args)]
struct ResolveArgs {
    /// Gate node id (full hex or a unique prefix).
    gate: String,
    /// Condition id to resolve / run.
    #[arg(long)]
    condition: Option<String>,
    /// Record a failure (rejection) instead of a pass.
    #[arg(long, conflicts_with = "run")]
    reject: bool,
    /// Run the gate's command conditions.
    #[arg(long)]
    run: bool,
    /// Note stored with the result.
    #[arg(long)]
    reason: Option<String>,
    /// Acting actor (default: $PIM_ACTOR, then $USER, then `cli`).
    #[arg(long)]
    by: Option<String>,
    /// Working directory for command conditions.
    #[arg(long)]
    cwd: Option<PathBuf>,
}

#[derive(Debug, Args)]
struct ShowArgs {
    /// Gate node id (full hex or a unique prefix).
    gate: String,
}

/// Run a `pim gate` subcommand: returns the JSON `data` payload and its
/// human rendering.
pub fn run(args: &GateArgs, global: &GlobalArgs, cwd: &Path) -> Result<(Value, String)> {
    let inv = Invocation { global, cwd };
    match &args.command {
        GateCommand::Resolve(r) => gate_resolve::run(
            &inv,
            &ResolveOpts {
                gate: r.gate.clone(),
                condition: r.condition.clone(),
                reject: r.reject,
                run: r.run,
                reason: r.reason.clone(),
                by: r.by.clone(),
                cwd: r.cwd.clone(),
            },
        ),
        GateCommand::Show(a) => gate_show::run(&inv, &a.gate),
    }
}
