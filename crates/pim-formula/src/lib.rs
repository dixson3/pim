//! pim-formula — Formula TOML v1: DAG templates that are hydrated with
//! variables and poured into a pim store (the model is beads' `bd mol pour`).
//!
//! This crate is the parser, validator, hydrator and pour: [`pour`]
//! materializes a hydrated formula into a `pim_core::Store` in one
//! transactional `apply` (see the `pour` module docs).
//!
//! # Grammar (beads subset)
//!
//! ```toml
//! formula = "name"            # required
//! description = "..."
//! version = 1
//! type = "workflow"
//!
//! [vars]
//! mode = "standard"           # shorthand: literal default
//! [vars.topic]                # table form
//! description = "..."
//! required = true
//! enum = ["a", "b"]           # alias: values
//! default = "a"
//!
//! [[steps]]
//! id = "plan"                 # globally unique, children included
//! title = "Plan {{topic}}"    # {{var}} in title/description/labels/metadata
//! type = "task"               # default task
//! needs = ["other"]           # alias: depends_on
//! condition = "mode == \"deep\""
//! [steps.gate]
//! type = "human"              # human|auto|command|timer|external
//! [steps.loop]
//! count = 3                   # or range = [1, 3]; var = "i"
//! [[steps.children]]
//! id = "child"
//! title = "..."
//! ```
//!
//! Anything else in the beads grammar (`extends`, `template`, `compose`,
//! `advice`, `pointcuts`, `phase`, `pour`, `intent`, step `notes`,
//! `assignee`, `waits_for`, `expand`, `expand_vars`, `on_complete`, gate
//! `id`/`repo`, loop `body`/`until`/`max`, var `pattern`) is reported in
//! [`Parsed::warnings`] and otherwise ignored.
//!
//! See the `hydrate` module docs for loop and condition semantics and the
//! places they diverge from beads.

mod error;
mod find;
mod hydrate;
mod model;
mod parse;
mod pour;
mod subst;
mod validate;

pub use error::{Error, Result};
pub use hydrate::eval_condition;
pub use model::{FlatStep, Formula, GATE_TYPES, GateSpec, LoopSpec, Parsed, Step, VarDef};
pub use pour::{PourOptions, PourPlan, PourResult, pour};
pub use subst::substitute;
