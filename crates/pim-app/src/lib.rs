//! `pim-app`: the application layer behind the `pim` command line and the
//! language bindings.
//!
//! Store/namespace/app resolution ([`store`], [`config`]), the `edn:PATH`
//! file store ([`edn`]), the generic verbs
//! ([`node`], [`dag`], [`app`], [`ref_cmd`], [`init`],
//! [`prime`]), the `[[commands]]` runner ([`appcmd`]), the builtin registry
//! ([`builtins`]) and the JSON envelope ([`envelope`]). Every verb returns
//! `Result<(Value, String)>`: the envelope `data` payload and its human
//! rendering. Printing and process exit stay in the front end.
//!
//! Plain-data entry points (for the bindings): [`open`] a [`Context`], then
//! call a generic verb's `run_in` (`node::run_in`, `dag::run_edge_in`,
//! `dag::run_label_in`, `dag::run_comment_in`, `ref_cmd::run_in`,
//! `app::run_in`, `app::run_namespace_in`, `init::run_in`) with its argument
//! struct deserialized by [`args::from_value`], an app command by name with
//! [`appcmd::run_command`], or a builtin by registry id with
//! [`builtins::run_builtin`].
//!
//! Process activation for the shipped `process` app ([`process`], behind
//! the `process` builtin) is a separate algorithm from AppSpec dependency
//! readiness ([`builtins::readiness`]).

pub mod app;
pub mod appcmd;
pub mod args;
pub mod batch;
pub mod builtins;
pub mod capabilities;
pub mod closeguard;
pub mod compress;
pub mod config;
pub mod context;
pub mod dag;
pub mod doccmd;
pub mod document;
pub mod edn;
pub mod envelope;
pub mod graph;
pub mod init;
pub mod invoke;
#[cfg(feature = "ladybug")]
pub mod ladybug;
pub mod mount;
pub mod node;
pub mod prime;
pub mod process;
pub mod redact;
pub mod ref_cmd;
pub mod repeat;
pub mod store;

pub use args::{ArgDef, collect_args, from_value};
pub use context::{Context, clear_last_receipt, open, take_last_receipt};
pub use store::{GateCommandPolicy, OpenMode, StoreLocator};
