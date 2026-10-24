//! `pim ready`: transitional shim over the `readiness` builtin
//! ([`crate::builtins::readiness`]); removed once the verb is exposed only
//! through an AppSpec's `[[commands]]` (plan-004 Issue 2.2).

use std::path::Path;

use clap::Args;
use pim_core::Result;
use serde_json::Value;

use crate::builtins::{Invocation, readiness};
use crate::store::GlobalArgs;

/// `pim ready` arguments.
#[derive(Debug, Args)]
pub struct ReadyArgs {
    /// Also list blocked nodes and what blocks them.
    #[arg(long)]
    explain: bool,
}

/// Run `pim ready`: returns the JSON `data` payload and its human rendering.
pub fn run(args: &ReadyArgs, global: &GlobalArgs, cwd: &Path) -> Result<(Value, String)> {
    readiness::run(&Invocation { global, cwd }, args.explain)
}
