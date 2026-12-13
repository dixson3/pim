//! The argument types of the typed entries: the structs the CLI parses
//! (clap) and the bindings decode from JSON (serde), re-exported from
//! `pim-app` unchanged. [`parse_ops`] is the CLI's pure batch parser (text
//! to operations); it opens no store.
//!
//! Copyright (c) 2026 James Dixson (dixson3). MIT License.

pub use pim_app::OpenMode;
pub use pim_app::app::{
    AppArgs, AppCommand, AppShowArgs, BindArgs, NamespaceArgs, NamespaceCommand,
};
pub use pim_app::batch::{BatchArgs, BatchOp, parse_ops};
pub use pim_app::capabilities::CapabilitiesArgs;
pub use pim_app::closeguard::{GuardArgs, GuardCommand};
pub use pim_app::compress::CompressArgs;
pub use pim_app::dag::{CommentArgs, EdgeArgs, EdgeCommand, LabelArgs, LabelCommand};
pub use pim_app::doccmd::{DocArgs, DocCommand};
pub use pim_app::document::DocumentError;
pub use pim_app::init::InitArgs;
pub use pim_app::mount::{MountArgs, MountsArgs};
pub use pim_app::node::{NodeArgs, NodeCommand};
pub use pim_app::prime::PrimeArgs;
pub use pim_app::ref_cmd::{RefArgs, RefCommand, RefShowArgs};
pub use pim_app::store::GlobalArgs;

// ---- pure helpers for building and checking a command tree -----------------

pub use pim_app::ArgDef;
pub use pim_app::builtins::GENERIC_VERBS;
pub use pim_app::collect_args;
pub use pim_core::appspec::commands::CommandSpec;

/// A registry builtin as a front end describes it on its command line:
/// its id, one-line description and fixed arguments. Descriptive only:
/// running a builtin goes through [`crate::Pim::builtin`] or an app
/// command row ([`crate::Pim::run`]).
#[derive(Debug, Clone)]
pub struct BuiltinInfo {
    /// Registry id (`readiness`, `gate.resolve`, ...).
    pub id: &'static str,
    /// One-line description.
    pub about: &'static str,
    /// The fixed arguments.
    pub args: Vec<ArgDef>,
}

fn info(b: &dyn pim_app::builtins::Builtin) -> BuiltinInfo {
    BuiltinInfo {
        id: b.id(),
        about: b.about(),
        args: b.args(),
    }
}

/// The registry builtin `id`, if there is one.
pub fn builtin_info(id: &str) -> Option<BuiltinInfo> {
    pim_app::builtins::lookup(id).map(info)
}

/// Every registry builtin.
pub fn builtin_registry() -> Vec<BuiltinInfo> {
    pim_app::builtins::registry()
        .iter()
        .map(|b| info(*b))
        .collect()
}
