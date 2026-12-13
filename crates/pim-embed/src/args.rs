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
