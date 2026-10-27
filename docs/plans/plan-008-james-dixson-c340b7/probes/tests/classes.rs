//! plan-008 Issue 2.3: OPTIONAL progress classes, two candidates kept
//! SEPARATE in results.
//!
//! * `C-derived` (layer `candidate-model`, result ids `R-C-D-...`): class =
//!   pure function of authoritative app state through a mapping table
//!   declared with the spec (CM-1 / CM-2); nothing stored -
//!   `classes/c_derived.rs`.
//! * `C-register` (layer `candidate-model`, result ids `R-C-R-...`): class =
//!   an independently mutable register written through real `Store::apply`
//!   calls in scratch stores, with guarded / coupled / unguarded writes -
//!   `classes/c_register.rs`.
//!
//! C is a cross-cutting OPTIONAL dimension, not a fourth visibility
//! mechanism: visibility / participation answers come from a named BASE
//! candidate of Issues 2.1 / 2.2, included UNCHANGED by `#[path]` (V-rich
//! `views_only/model.rs`; P / D `participation/{p_model,d_model,cand}.rs`
//! with their neutral `participation/common.rs` and fixture
//! `participation/fixture.rs`). Representative V/P/D cases are chosen per
//! scenario (no cartesian product); every such result names its base in
//! `observed.detail.base`. pim ships NO class and NO class event: a green
//! result is a statement about the model, never about shipped pim.
//!
//! Run: `bash docs/plans/plan-008-james-dixson-c340b7/probes/run.sh --only classes`.
//!
//! MIT, James Dixson.

#[path = "classes/c_derived.rs"]
mod c_derived;
#[path = "classes/c_register.rs"]
mod c_register;
#[path = "participation/cand.rs"]
mod cand;
#[path = "participation/common.rs"]
mod common;
#[path = "participation/d_model.rs"]
mod d_model;
#[path = "participation/fixture.rs"]
mod fixture;
#[path = "classes/layer.rs"]
mod layer;
#[path = "participation/p_model.rs"]
mod p_model;
#[path = "classes/scen_a.rs"]
mod scen_a;
#[path = "classes/scen_b.rs"]
mod scen_b;
#[path = "views_only/model.rs"]
mod v_model;

use layer::CC;
use pim_plan008_probes::Suite;

const CMD: &str = "probes/run.sh --only classes";

/// Negative controls attached to checks of C-derived: one or more per
/// semantic family the coverage matrix marks tested for it.
const CONTROLS_D: &[&str] = &[
    "NC-01-1", "NC-01-2", "NC-06-1", "NC-07-1", "NC-08-1", "NC-09-1", "NC-09-2", "NC-10-1",
    "NC-11-1", "NC-12-1", "NC-13-1", "NC-15-1", "NC-16-1", "NC-17-1", "NC-18-1",
];
/// Same for C-register (F-04 tested, F-15 not-applicable).
const CONTROLS_R: &[&str] = &[
    "NC-01-1", "NC-01-2", "NC-04-1", "NC-06-1", "NC-07-1", "NC-08-1", "NC-09-1", "NC-09-2",
    "NC-10-1", "NC-11-1", "NC-12-1", "NC-13-1", "NC-16-1", "NC-17-1", "NC-18-1",
];

type CaseFn = fn(&mut Suite, CC);

/// (case, function, run for C-derived, run for C-register) following the
/// coverage matrix: F-04 (S-10..S-12) is not-applicable for C-derived,
/// F-15 (S-44..S-47) is not-applicable for C-register.
fn cases() -> Vec<(&'static str, CaseFn, bool, bool)> {
    use scen_a::*;
    use scen_b::*;
    vec![
        ("S-01", s01, true, true),
        ("S-02", s02, true, true),
        ("S-03", s03, true, true),
        ("S-10", s10, false, true),
        ("S-11", s11, false, true),
        ("S-12", s12, false, true),
        ("S-16", s16, true, true),
        ("S-17", s17, true, true),
        ("S-18", s18, true, true),
        ("S-19", s19, true, true),
        ("S-20", s20, true, true),
        ("S-21", s21, true, true),
        ("S-22", s22, true, true),
        ("S-23", s23, true, true),
        ("S-24", s24, true, true),
        ("S-25", s25, true, true),
        ("S-26", s26, true, true),
        ("S-27", s27, true, true),
        ("S-28", s28, true, true),
        ("S-29", s29, true, true),
        ("S-30", s30, true, true),
        ("S-31", s31, true, true),
        ("S-32", s32, true, true),
        ("S-33", s33, true, true),
        ("S-34", s34, true, true),
        ("S-35", s35, true, true),
        ("S-36", s36, true, true),
        ("S-37", s37, true, true),
        ("S-38", s38, true, true),
        ("S-39", s39, true, true),
        ("S-40", s40, true, true),
        ("S-40/git", s40_git, true, true),
        ("S-41", s41, true, true),
        ("S-44", s44, true, false),
        ("S-45", s45, true, false),
        ("S-46", s46, true, false),
        ("S-47", s47, true, false),
        ("S-48", s48, true, true),
        ("S-49", s49, true, true),
        ("S-50", s50, true, true),
        ("S-51", s51, true, true),
        ("S-52", s52, true, true),
        ("S-53", s53, true, true),
        ("S-54", s54, true, true),
        ("S-55", s55, true, true),
        ("S-56", s56, true, true),
        ("S-57", s57, true, true),
        ("S-58", s58, true, true),
    ]
}

#[test]
fn classes() {
    let mut sd = Suite::new("classes", "C-D", "2.3", "C-derived", "candidate-model", CMD);
    for (name, f, d, _) in cases() {
        if d {
            sd.case(name, |su| f(su, CC::Derived));
        }
    }
    let mut sr = Suite::new(
        "classes",
        "C-R",
        "2.3",
        "C-register",
        "candidate-model",
        CMD,
    );
    for (name, f, _, r) in cases() {
        if r {
            sr.case(name, |su| f(su, CC::Register));
        }
    }
    // Under a negative control only the targeted scenario runs; a control
    // whose scenario one candidate does not cover (NC-04-1: C-register
    // only; NC-15-1: C-derived only) leaves that candidate's suite empty,
    // which is expected there and not a harness error.
    let nc = pim_plan008_probes::negative_control();
    let skip_d = nc.as_deref() == Some("NC-04-1");
    let skip_r = nc.as_deref() == Some("NC-15-1");
    if !skip_d {
        sd.finish(CONTROLS_D);
    }
    if !skip_r {
        sr.finish(CONTROLS_R);
    }
}
