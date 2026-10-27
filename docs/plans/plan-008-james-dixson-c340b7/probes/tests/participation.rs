//! plan-008 Issue 2.2: participation candidates, kept SEPARATE in results.
//!
//! * `P` (layer `candidate-model`, result ids `R-PD-P-...`): independent
//!   reversible Included/Excluded registers for nodes and edges, opt-in
//!   coupling, agent-local narrowing - `participation/p_model.rs`.
//! * `D` (layer `candidate-model`, result ids `R-PD-D-...`): participation
//!   derived from AppSpec-declared mappings plus an explicit override
//!   policy and rebinding - `participation/d_model.rs`.
//!
//! pim ships NO participation: every register, override, mapping, coupling
//! verb and narrowing file is a MODEL written in this bundle and exercised
//! through real `Store::apply` writes in scratch stores. A green result is a
//! statement about the model, never about shipped pim.
//!
//! Shared: fixtures (`participation/fixture.rs`, copied from
//! `views_only/fixture.rs`), neutral helpers (`participation/common.rs`:
//! state snapshot, POL view clauses, readiness explanation over the shipped
//! `readiness_with`), the scenario drivers (`scen_a.rs`, `scen_b.rs`) and
//! the report format. NOT shared: participation storage, precedence,
//! derivation, coupling and listing composition (execution brief rule 5).
//! Readiness is always the shipped `readiness_with`; participation never
//! feeds it.
//!
//! Run: `bash docs/plans/plan-008-james-dixson-c340b7/probes/run.sh --only participation`.
//!
//! MIT, James Dixson.

#[path = "participation/cand.rs"]
mod cand;
#[path = "participation/common.rs"]
mod common;
#[path = "participation/d_model.rs"]
mod d_model;
#[path = "participation/fixture.rs"]
mod fixture;
#[path = "participation/p_model.rs"]
mod p_model;
#[path = "participation/scen_a.rs"]
mod scen_a;
#[path = "participation/scen_b.rs"]
mod scen_b;

use cand::Cand;
use pim_plan008_probes::Suite;

const CMD: &str = "probes/run.sh --only participation";

/// Negative controls carried by checks of EACH candidate: one or more per
/// semantic family F-01..F-18 (NC-00-1 targets F-00, not-applicable).
const CONTROLS: &[&str] = &[
    "NC-01-1", "NC-01-2", "NC-02-1", "NC-03-1", "NC-03-2", "NC-04-1", "NC-05-1", "NC-06-1",
    "NC-07-1", "NC-08-1", "NC-09-1", "NC-09-2", "NC-10-1", "NC-11-1", "NC-12-1", "NC-13-1",
    "NC-14-1", "NC-15-1", "NC-16-1", "NC-17-1", "NC-18-1",
];

type CaseFn = fn(&mut Suite, Cand);

fn cases() -> Vec<(&'static str, CaseFn)> {
    use scen_a::*;
    use scen_b::*;
    vec![
        ("S-01", s01),
        ("S-02", s02),
        ("S-03", s03),
        ("S-04", s04),
        ("S-05", s05),
        ("S-06", s06),
        ("S-07", s07),
        ("S-08", s08),
        ("S-09", s09),
        ("S-10", s10),
        ("S-11", s11),
        ("S-12", s12),
        ("S-13", s13),
        ("S-14", s14),
        ("S-15", s15),
        ("S-16", s16),
        ("S-17", s17),
        ("S-18", s18),
        ("S-19", s19),
        ("S-20", s20),
        ("S-21", s21),
        ("S-22", s22),
        ("S-23", s23),
        ("S-24", s24),
        ("S-25", s25),
        ("S-26", s26),
        ("S-27", s27),
        ("S-28", s28),
        ("S-29", s29),
        ("S-30", s30),
        ("S-31", s31),
        ("S-32", s32),
        ("S-33", s33),
        ("S-34", s34),
        ("S-35", s35),
        ("S-36", s36),
        ("S-37", s37),
        ("S-38", s38),
        ("S-39", s39),
        ("S-40", s40),
        ("S-40/git", s40_git),
        ("S-41", s41),
        ("S-42", s42),
        ("S-43", s43),
        ("S-44", s44),
        ("S-45", s45),
        ("S-46", s46),
        ("S-47", s47),
        ("S-48", s48),
        ("S-49", s49),
        ("S-50", s50),
        ("S-51", s51),
        ("S-52", s52),
        ("S-53", s53),
        ("S-54", s54),
        ("S-55", s55),
        ("S-56", s56),
        ("S-57", s57),
        ("S-58", s58),
    ]
}

#[test]
fn participation() {
    let mut sp = Suite::new("participation", "PD-P", "2.2", "P", "candidate-model", CMD);
    for (name, f) in cases() {
        sp.case(name, |su| f(su, Cand::P));
    }
    let mut sd = Suite::new("participation", "PD-D", "2.2", "D", "candidate-model", CMD);
    for (name, f) in cases() {
        sd.case(name, |su| f(su, Cand::D));
    }
    sp.finish(CONTROLS);
    sd.finish(CONTROLS);
}
