//! Every engine against the shared fixtures. Run with `--all-features`.

use std::collections::BTreeSet;

use pim_rules_probe::{
    RULES, base_facts, engines, expected_derived, expressible, probes, run_engine, run_toml,
};

fn expected(rule: Option<&str>) -> BTreeSet<String> {
    rule.into_iter().map(str::to_string).collect()
}

/// The TOML validator matches every fixture for the rules it can express
/// and *accepts* every fixture for the rules it cannot (R4 gap, pinned).
#[test]
fn rules_probe_toml_validator() {
    let can = expressible("toml");
    for p in probes() {
        let got = run_toml(&p);
        match p.expect {
            Some(r) if !can.contains(r) => {
                assert!(
                    got.is_empty(),
                    "{}: toml should miss {r}, got {got:?}",
                    p.name
                )
            }
            e => assert_eq!(got, expected(e), "{}", p.name),
        }
    }
}

#[test]
fn rules_probe_engines_match_every_fixture() {
    let engines = engines();
    assert!(
        !engines.is_empty() || cfg!(not(any(feature = "ascent", feature = "rhai"))),
        "no engines built"
    );
    for engine in &engines {
        let can = expressible(engine.name());
        assert_eq!(
            can.len(),
            RULES.len(),
            "{} expresses every rule",
            engine.name()
        );
        // The base graph is clean.
        assert!(
            engine.violations(&base_facts()).is_empty(),
            "{}: {:?}",
            engine.name(),
            engine.violations(&base_facts())
        );
        for p in probes() {
            assert_eq!(
                run_engine(engine.as_ref(), &p),
                expected(p.expect),
                "{}: {}",
                engine.name(),
                p.name
            );
        }
        // P9: derived values.
        assert_eq!(
            engine.derive(&base_facts()),
            expected_derived(),
            "{}",
            engine.name()
        );
    }
}

#[test]
fn rules_probe_every_rule_has_a_fixture() {
    let mut covered: BTreeSet<&str> = probes().iter().filter_map(|p| p.expect).collect();
    covered.insert("P9"); // derivation, checked via expected_derived
    let all: BTreeSet<&str> = RULES.iter().map(|r| r.0).collect();
    assert_eq!(covered, all);
}

#[cfg(feature = "rhai")]
#[test]
fn rules_probe_rhai_rules_change_without_rebuild() {
    use pim_rules_probe::rhai_engine::{RhaiEngine, SCRIPT};
    // Loosen P8's threshold at runtime: 0.5 support now suffices.
    let text = std::fs::read_to_string(SCRIPT)
        .unwrap()
        .replace("s < 700", "s < 500");
    let loose = RhaiEngine::from_source(&text).unwrap();
    let p = probes()
        .into_iter()
        .find(|p| p.name == "weak support then accept (0.5 < 0.7)")
        .unwrap();
    assert!(run_engine(&loose, &p).is_empty());
    assert_eq!(run_engine(&RhaiEngine::new(), &p), expected(Some("P8")));
}
