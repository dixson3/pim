//! plan-008 Issue 2.1: views-only candidates, kept SEPARATE in results.
//!
//! * `V-shipped` (layer `current-library`, result ids `R-V-S-...`):
//!   shipped declarative selection only - see `views_only/shipped.rs`.
//! * `V-rich` (layer `candidate-model`, result ids `R-V-R-...`): a
//!   views-only model with explicitly PROPOSED richer predicates evaluated
//!   as a pure function of authoritative app state read from real scratch
//!   pim stores - see `views_only/model.rs` (the model) and
//!   `views_only/rich.rs` (scenarios).
//!
//! Shared: fixtures (`views_only/fixture.rs`, copied from baseline.rs) and
//! the report format (`pim_plan008_probes`). NOT shared: any selection or
//! satisfaction logic (execution brief rule 5). V-rich never gets its own
//! satisfaction engine: readiness is always the shipped `readiness_with`.
//!
//! Binding rule (brief rule 4): no V selection writes a lifecycle/workflow
//! field or any per-object hide/participation field. Domain transitions a
//! scenario relies on are separately declared domain writes. Plan-006 A1 is
//! not reused.
//!
//! An `unsupported` V-shipped cell with note `library-limitation` records
//! a gap in the SHIPPED API, never a rejection of views-only semantics.
//!
//! Run: `bash docs/plans/plan-008-james-dixson-c340b7/probes/run.sh --only views_only`.
//!
//! MIT, James Dixson.

#[path = "views_only/fixture.rs"]
mod fixture;
#[path = "views_only/model.rs"]
mod model;
#[path = "views_only/rich.rs"]
mod rich;
#[path = "views_only/shipped.rs"]
mod shipped;

use pim_plan008_probes::Suite;

const CMD: &str = "probes/run.sh --only views_only";

/// Negative controls carried by V-shipped checks.
const VS_CONTROLS: &[&str] = &[
    "NC-01-1", "NC-01-2", "NC-02-1", "NC-03-2", "NC-04-1", "NC-05-1", "NC-07-1", "NC-10-1",
    "NC-12-1", "NC-13-1", "NC-15-1", "NC-17-1",
];

/// Negative controls carried by V-rich checks (one or more per semantic
/// family F-01..F-17).
const VR_CONTROLS: &[&str] = &[
    "NC-01-1", "NC-01-2", "NC-02-1", "NC-03-1", "NC-03-2", "NC-04-1", "NC-05-1", "NC-06-1",
    "NC-07-1", "NC-08-1", "NC-09-1", "NC-09-2", "NC-10-1", "NC-11-1", "NC-12-1", "NC-13-1",
    "NC-14-1", "NC-15-1", "NC-16-1", "NC-17-1",
];

type CaseFn = fn(&mut Suite);

#[test]
fn views_only() {
    let mut vs = Suite::new(
        "views_only",
        "V-S",
        "2.1",
        "V-shipped",
        "current-library",
        CMD,
    );
    let shipped_cases: Vec<(&str, CaseFn)> = vec![
        ("S-01", shipped::s01),
        ("S-02", shipped::s02),
        ("S-03", shipped::s03),
        ("S-04", shipped::s04),
        ("S-05", shipped::s05),
        ("S-06", shipped::s06),
        ("S-07", shipped::s07),
        ("S-08", shipped::s08),
        ("S-09", shipped::s09),
        ("S-10", shipped::s10),
        ("S-11", shipped::s11),
        ("S-12", shipped::s12),
        ("S-13", shipped::f05),
        ("S-15", shipped::s15),
        ("S-16", shipped::s16),
        ("S-17", shipped::s17),
        ("S-18", shipped::s18),
        ("S-19", shipped::s19),
        ("S-20", shipped::s20),
        ("S-32", shipped::s32),
        ("S-33", shipped::s33),
        ("S-34", shipped::s34),
        ("S-35", shipped::f11),
        ("S-38", shipped::s38),
        ("S-39", shipped::s39),
        ("S-40", shipped::s40),
        ("S-40/git", shipped::s40_git),
        ("S-41", shipped::s41),
        ("S-42", shipped::s42),
        ("S-43", shipped::s43),
        ("S-44", shipped::s44),
        ("S-45", shipped::s45),
        ("S-46", shipped::s46),
        ("S-47", shipped::s47),
        ("S-48", shipped::s48),
        ("S-49", shipped::s49),
        ("S-50", shipped::s50),
        ("S-51", shipped::s51),
        ("S-52", shipped::s52),
        ("S-53", shipped::s53),
        ("S-54", shipped::s54),
        ("S-55", shipped::s55),
    ];
    for (name, f) in shipped_cases {
        vs.case(name, f);
    }

    let mut vr = Suite::new("views_only", "V-R", "2.1", "V-rich", "candidate-model", CMD);
    let rich_cases: Vec<(&str, CaseFn)> = vec![
        ("S-01", rich::s01),
        ("S-02", rich::s02),
        ("S-03", rich::s03),
        ("S-04", rich::s04),
        ("S-05", rich::s05),
        ("S-06", rich::s06),
        ("S-07", rich::s07),
        ("S-08", rich::s08),
        ("S-09", rich::s09),
        ("S-10", rich::s10),
        ("S-11", rich::s11),
        ("S-12", rich::s12),
        ("S-13", rich::s13),
        ("S-14", rich::s14),
        ("S-15", rich::s15),
        ("S-16", rich::s16),
        ("S-17", rich::s17),
        ("S-18", rich::s18),
        ("S-19", rich::s19),
        ("S-20", rich::s20),
        ("S-21", rich::s21),
        ("S-22", rich::s22),
        ("S-23", rich::s23),
        ("S-24", rich::s24),
        ("S-25", rich::s25),
        ("S-26", rich::s26),
        ("S-27", rich::s27),
        ("S-28", rich::s28),
        ("S-29", rich::s29),
        ("S-30", rich::s30),
        ("S-31", rich::s31),
        ("S-32", rich::s32),
        ("S-33", rich::s33),
        ("S-34", rich::s34),
        ("S-35", rich::s35),
        ("S-36", rich::s36),
        ("S-37", rich::s37),
        ("S-38", rich::s38),
        ("S-39", rich::s39),
        ("S-40", rich::s40),
        ("S-40/git", rich::s40_git),
        ("S-41", rich::s41),
        ("S-42", rich::s42),
        ("S-43", rich::s43),
        ("S-44", rich::s44),
        ("S-45", rich::s45),
        ("S-46", rich::s46),
        ("S-47", rich::s47),
        ("S-48", rich::s48),
        ("S-49", rich::s49),
        ("S-50", rich::s50),
        ("S-51", rich::s51),
        ("S-52", rich::s52),
        ("S-53", rich::s53),
        ("S-54", rich::s54),
        ("S-55", rich::s55),
    ];
    for (name, f) in rich_cases {
        vr.case(name, f);
    }
    vs.finish(VS_CONTROLS);
    vr.finish(VR_CONTROLS);
}
