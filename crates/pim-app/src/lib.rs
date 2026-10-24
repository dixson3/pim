//! `pim-app`: the application layer behind the `pim` command line and the
//! language bindings.
//!
//! Store/namespace/app resolution ([`store`], [`config`]), the generic verbs
//! ([`node`], [`dag`], [`app`], [`ref_cmd`], [`formula`], [`init`],
//! [`prime`]), the `[[commands]]` runner ([`appcmd`]), the builtin registry
//! ([`builtins`]) and the JSON envelope ([`envelope`]). Every verb returns
//! `Result<(Value, String)>`: the envelope `data` payload and its human
//! rendering. Printing and process exit stay in the front end.

pub mod app;
pub mod appcmd;
pub mod builtins;
pub mod config;
pub mod dag;
pub mod envelope;
pub mod formula;
pub mod init;
pub mod node;
pub mod prime;
pub mod ref_cmd;
pub mod store;
