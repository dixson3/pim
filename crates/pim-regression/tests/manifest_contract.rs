//! Issue 2.1 / SC2: strict admission rejects every malformed, duplicate,
//! dangling, mis-pinned or escaping input BEFORE any store side effect, and
//! the runner owns and removes its scratch on success and on failure.

use std::path::Path;
use std::process::Command;

use pim_regression::loader::{Corpus, sha256_hex};
use pim_regression::{RunOptions, bootstrap};
use serde_json::{Value, json};

fn fixture() -> Value {
    json!({
        "schema": "pim-regression-fixture/v1",
        "family": "T1",
        "description": "two-way nonblocking relation in an unbound namespace",
        "replica": "fixture",
        "actor": "alice",
        "namespaces": [{"name": "rel", "app": null}],
        "steps": [
            {"do": "verb", "id": "a", "ns": "rel", "verb": "node_create", "args": {"kind": "thing", "prop-str": ["title=a"]}, "label": "a"},
            {"do": "verb", "id": "b", "ns": "rel", "verb": "node_create", "args": {"kind": "thing", "prop-str": ["title=b"]}, "label": "b"},
            {"do": "verb", "id": "ab", "ns": "rel", "verb": "edge_add", "args": {"from": "$a", "to": "$b", "type": "related"}, "edge_label": "ab"}
        ]
    })
}

fn oracle() -> Value {
    json!({
        "schema": "pim-regression-oracle/v1",
        "family": "T1",
        "normalization": ["wall-clock fields omitted"],
        "assertions": [{
            "id": "T1.a1", "set": "main", "authority": "shipped-calibration", "source": ["test"],
            "description": "edge present", "check": {"op": "len", "path": "nodes.a.edges_out", "value": 1}, "expect": "pass"
        }]
    })
}

/// Write a tiny corpus with correct pins; `edit` may tamper before pinning.
fn corpus(dir: &Path, edit: impl FnOnce(&mut Value, &mut Value, &mut Value)) {
    let mut fx = fixture();
    let mut or = oracle();
    let mut cells = json!([
        {"id": "T1/sqlite/live", "family": "T1", "set": "main", "backend": "sqlite", "surface": "library", "stage": "live", "mandatory": true, "plan": "evaluate"},
        {"id": "T1/git/rebuild", "family": "T1", "set": "main", "backend": "git", "surface": "library", "stage": "rebuild", "mandatory": true, "plan": "evaluate"}
    ]);
    edit(&mut fx, &mut or, &mut cells);
    std::fs::create_dir_all(dir.join("fixtures")).unwrap();
    std::fs::create_dir_all(dir.join("oracles")).unwrap();
    let fx_text = serde_json::to_string_pretty(&fx).unwrap();
    let or_text = serde_json::to_string_pretty(&or).unwrap();
    std::fs::write(dir.join("fixtures/T1.json"), &fx_text).unwrap();
    std::fs::write(dir.join("oracles/T1.json"), &or_text).unwrap();
    std::fs::write(dir.join("source-index.json"), "{}").unwrap();
    let manifest = json!({
        "schema": "pim-regression-manifest/v1",
        "corpus": "test",
        "source_index": {"path": "source-index.json", "sha256": sha256_hex(b"{}")},
        "families": [{
            "id": "T1", "class": "executable", "title": "t", "sources": ["test"],
            "fixture": {"path": "fixtures/T1.json", "sha256": sha256_hex(fx_text.as_bytes())},
            "oracle": {"path": "oracles/T1.json", "sha256": sha256_hex(or_text.as_bytes())}
        }],
        "cells": cells,
        "profiles": [{"name": "p", "description": "d", "cells": ["T1/sqlite/live"]}]
    });
    std::fs::write(dir.join("manifest.json"), serde_json::to_string_pretty(&manifest).unwrap()).unwrap();
}

fn kind_of(dir: &Path) -> &'static str {
    Corpus::load(dir).map(|_| "ok").unwrap_or_else(|e| e.kind)
}

fn rewrite_manifest(dir: &Path, f: impl FnOnce(&mut Value)) {
    let p = dir.join("manifest.json");
    let mut m: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
    f(&mut m);
    std::fs::write(p, serde_json::to_string(&m).unwrap()).unwrap();
}

#[test]
fn manifest_valid_corpus_is_admitted() {
    let d = tempfile::tempdir().unwrap();
    corpus(d.path(), |_, _, _| {});
    let c = Corpus::load(d.path()).unwrap();
    assert_eq!(c.manifest.cells.len(), 2);
    assert_eq!(c.corpus_digest.len(), 64);
}

#[test]
fn manifest_rejects_unknown_fields_and_versions() {
    let cases: Vec<(&str, Box<dyn Fn(&mut Value, &mut Value, &mut Value)>)> = vec![
        ("fixture field", Box::new(|f, _, _| f["surprise"] = json!(1))),
        ("step field", Box::new(|f, _, _| f["steps"][0]["surprise"] = json!(1))),
        ("oracle field", Box::new(|_, o, _| o["assertions"][0]["surprise"] = json!(1))),
        ("check op", Box::new(|_, o, _| o["assertions"][0]["check"]["op"] = json!("regex"))),
        ("step kind", Box::new(|f, _, _| f["steps"][0]["do"] = json!("raw_inject"))),
        ("cell field", Box::new(|_, _, c| c[0]["surprise"] = json!(1))),
    ];
    for (name, edit) in cases {
        let d = tempfile::tempdir().unwrap();
        corpus(d.path(), |f, o, c| edit(f, o, c));
        assert_eq!(kind_of(d.path()), "malformed", "{name}");
    }
    let d = tempfile::tempdir().unwrap();
    corpus(d.path(), |f, _, _| f["schema"] = json!("pim-regression-fixture/v2"));
    assert_eq!(kind_of(d.path()), "unknown_version");
    let d = tempfile::tempdir().unwrap();
    corpus(d.path(), |_, _, _| {});
    rewrite_manifest(d.path(), |m| m["schema"] = json!("pim-regression-manifest/v9"));
    assert_eq!(kind_of(d.path()), "unknown_version");
}

#[test]
fn manifest_rejects_duplicate_keys_ids_labels_and_cells() {
    let d = tempfile::tempdir().unwrap();
    corpus(d.path(), |_, _, _| {});
    let p = d.path().join("manifest.json");
    let text = std::fs::read_to_string(&p).unwrap().replacen("\"corpus\": \"test\",", "\"corpus\": \"test\", \"corpus\": \"x\",", 1);
    std::fs::write(&p, text).unwrap();
    assert_eq!(kind_of(d.path()), "malformed", "duplicate JSON key");

    let cases: Vec<Box<dyn Fn(&mut Value, &mut Value, &mut Value)>> = vec![
        Box::new(|f, _, _| f["steps"][1]["id"] = json!("a")),
        Box::new(|f, _, _| f["steps"][1]["label"] = json!("a")),
        Box::new(|_, _, c| {
            let dup = c[0].clone();
            c.as_array_mut().unwrap().push(dup)
        }),
        Box::new(|f, _, _| f["namespaces"].as_array_mut().unwrap().push(json!({"name": "rel", "app": null}))),
    ];
    for edit in cases {
        let d = tempfile::tempdir().unwrap();
        corpus(d.path(), |f, o, c| edit(f, o, c));
        assert_eq!(kind_of(d.path()), "duplicate");
    }
}

#[test]
fn manifest_rejects_dangling_and_malformed_references() {
    let dangling: Vec<Box<dyn Fn(&mut Value, &mut Value, &mut Value)>> = vec![
        Box::new(|f, _, _| f["steps"][2]["args"]["to"] = json!("$nobody")),
        Box::new(|f, _, _| f["steps"][2]["ns"] = json!("elsewhere")),
        Box::new(|_, _, c| c[0]["family"] = json!("T9")),
    ];
    for edit in dangling {
        let d = tempfile::tempdir().unwrap();
        corpus(d.path(), |f, o, c| edit(f, o, c));
        assert_eq!(kind_of(d.path()), "dangling");
    }
    let malformed: Vec<Box<dyn Fn(&mut Value, &mut Value, &mut Value)>> = vec![
        Box::new(|f, _, _| f["namespaces"][0]["app"] = json!("ontology")),
        Box::new(|f, _, _| f["namespaces"][0]["name"] = json!("_config")),
        Box::new(|_, _, c| {
            c[0]["plan"] = json!("not-run");
            c[0]["reason"] = json!("keep bootstrap green")
        }),
        Box::new(|_, _, c| c[1]["plan"] = json!("not-run")),
        Box::new(|_, _, c| c[0]["stage"] = json!("sync:everything")),
        Box::new(|f, _, _| {
            f["reopen_probes"] = json!([{"do": "verb", "id": "p", "ns": "rel", "verb": "node_create", "args": {"kind": "x"}}])
        }),
        Box::new(|_, o, _| {
            o["assertions"][0]["expect"] = json!("defect");
        }),
        Box::new(|f, _, _| f["steps"][0]["verb"] = json!("node_teleport")),
    ];
    for (i, edit) in malformed.into_iter().enumerate() {
        let d = tempfile::tempdir().unwrap();
        corpus(d.path(), |f, o, c| edit(f, o, c));
        assert_eq!(kind_of(d.path()), "malformed", "case {i}");
    }
    let d = tempfile::tempdir().unwrap();
    corpus(d.path(), |_, _, _| {});
    rewrite_manifest(d.path(), |m| m["profiles"][0]["cells"] = json!(["T1/sqlite/live", "T1/sqlite/live"]));
    assert_eq!(kind_of(d.path()), "duplicate");
    let d = tempfile::tempdir().unwrap();
    corpus(d.path(), |_, _, _| {});
    rewrite_manifest(d.path(), |m| m["profiles"][0]["cells"] = json!(["T1/none"]));
    assert_eq!(kind_of(d.path()), "dangling");
}

#[test]
fn manifest_rejects_stale_pins_and_unsafe_paths() {
    let d = tempfile::tempdir().unwrap();
    corpus(d.path(), |_, _, _| {});
    // Silent oracle rebasing: edit the oracle without re-pinning.
    let p = d.path().join("oracles/T1.json");
    let text = std::fs::read_to_string(&p).unwrap().replace("\"value\": 1", "\"value\": 2");
    std::fs::write(&p, text).unwrap();
    assert_eq!(kind_of(d.path()), "digest_mismatch");

    for bad in ["../outside.json", "/etc/passwd", "fixtures/../../x.json"] {
        let d = tempfile::tempdir().unwrap();
        corpus(d.path(), |_, _, _| {});
        rewrite_manifest(d.path(), |m| m["families"][0]["fixture"]["path"] = json!(bad));
        assert_eq!(kind_of(d.path()), "unsafe_path", "{bad}");
    }
    #[cfg(unix)]
    {
        let outside = tempfile::tempdir().unwrap();
        let d = tempfile::tempdir().unwrap();
        corpus(d.path(), |_, _, _| {});
        std::fs::rename(d.path().join("fixtures/T1.json"), outside.path().join("T1.json")).unwrap();
        std::os::unix::fs::symlink(outside.path().join("T1.json"), d.path().join("fixtures/T1.json")).unwrap();
        assert_eq!(kind_of(d.path()), "unsafe_path", "symlink escape");
    }
}

fn entries(p: &Path) -> usize {
    std::fs::read_dir(p).unwrap().count()
}

#[test]
fn manifest_refusal_creates_no_store_or_scratch() {
    let parent = tempfile::tempdir().unwrap();
    for edit in [
        Box::new(|f: &mut Value, _: &mut Value, _: &mut Value| f["steps"][0]["surprise"] = json!(1)) as Box<dyn Fn(&mut Value, &mut Value, &mut Value)>,
        Box::new(|f: &mut Value, _: &mut Value, _: &mut Value| f["steps"][2]["args"]["to"] = json!("$nobody")),
    ] {
        let d = tempfile::tempdir().unwrap();
        corpus(d.path(), |f, o, c| edit(f, o, c));
        let opts = RunOptions {
            code_revision: "test".into(),
            scratch_parent: Some(parent.path().to_path_buf()),
            ..RunOptions::default()
        };
        assert!(bootstrap(d.path(), &opts).is_err());
        assert_eq!(entries(parent.path()), 0, "refused corpus created nothing");
        assert!(!d.path().join("store.db").exists());
    }
}

#[test]
fn manifest_scratch_is_removed_on_success_and_on_setup_failure() {
    let parent = tempfile::tempdir().unwrap();
    let d = tempfile::tempdir().unwrap();
    corpus(d.path(), |_, _, _| {});
    let opts = RunOptions {
        code_revision: "test".into(),
        scratch_parent: Some(parent.path().to_path_buf()),
        ..RunOptions::default()
    };
    let r = bootstrap(d.path(), &opts).unwrap();
    assert_eq!(r.cells.len(), 2);
    assert!(r.cells.iter().all(|c| c.semantic_status == pim_regression::result::SemanticStatus::ShippedPass), "{:#?}", r.cells);
    assert_eq!(entries(parent.path()), 0, "scratch removed after success");

    // An adapter failure (a step declared to create a node appends none) is
    // a setup error (exit 2), never a semantic result; scratch is removed.
    let d = tempfile::tempdir().unwrap();
    corpus(d.path(), |f, _, _| f["steps"][2]["label"] = json!("zz"));
    let r = bootstrap(d.path(), &opts).unwrap();
    assert_eq!(r.bootstrap.exit, 2, "{:?}", r.bootstrap);
    assert!(
        r.cells.iter().all(|c| c.execution_outcome == pim_regression::result::ExecutionOutcome::SetupError),
        "an adapter failure is a setup error, never a semantic result"
    );
    assert_eq!(entries(parent.path()), 0, "scratch removed after failure");
}

#[test]
fn manifest_cli_refuses_store_destinations_and_unknown_options() {
    let bin = env!("CARGO_BIN_EXE_pim-regression");
    for args in [
        vec!["bootstrap", "--store", "sqlite:/tmp/x.db"],
        vec!["bootstrap", "--corpus"],
        vec!["certify", "--target", "x"],
        vec!["frobnicate"],
        vec![],
    ] {
        let out = Command::new(bin).args(&args).env_clear().output().unwrap();
        assert_eq!(out.status.code(), Some(2), "{args:?}");
    }
}

/// The committed H0 corpus is admitted and carries the finite floor of
/// design/corpus-contract.md exactly (21 families, 48 seed stage cells).
#[test]
fn manifest_committed_corpus_meets_the_finite_floor() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/regression");
    let c = Corpus::load(&root).unwrap_or_else(|e| panic!("committed corpus refused: {e}"));
    let floor = [
        "I1", "I2", "G1", "P1", "P2", "X1", "N1", "F1", "G2", "X2", "D14", "D15", "D16", "D17", "D18", "D19", "D20",
        "D21", "D22", "A8", "A9",
    ];
    for f in floor {
        assert!(c.family(f).is_some(), "family {f} missing");
    }
    for n in 14..=22 {
        assert_eq!(c.family(&format!("D{n}")).unwrap().owner.as_deref(), Some(format!("#{n}").as_str()));
    }
    let seed = ["I1", "I2", "G1", "P1", "P2", "X1", "N1", "F1"];
    let seed_cells = c
        .manifest
        .cells
        .iter()
        .filter(|x| seed.contains(&x.family.as_str()) && x.surface == "library" && ["live", "reopen", "rebuild"].contains(&x.stage.as_str()))
        .filter(|x| x.mandatory)
        .count();
    assert_eq!(seed_cells, 48, "8 cases x 2 backends x 3 stages");
    for (fam, n) in [("P2", 4), ("X1", 4)] {
        let sched = c.manifest.cells.iter().filter(|x| x.family == fam && x.stage.starts_with("sync:")).count();
        assert_eq!(sched, n, "{fam} schedules");
    }
    let cli = c.manifest.cells.iter().filter(|x| x.surface == "cli" && x.mandatory).count();
    assert_eq!(cli, 6, "I1/G1/P1 x 2 backends");
    // Required post-reopen assertions are present in BOTH I1 reopen cells:
    // effective binding, invalid writes rejected, zero mutation.
    let (i1, _) = &c.oracles["I1"];
    for b in ["sqlite", "git"] {
        let spec = c.manifest.cells.iter().find(|x| x.id == format!("I1.main/{b}/library/reopen")).unwrap();
        let ids: Vec<&str> = i1
            .assertions
            .iter()
            .filter(|a| a.set == spec.set && pim_regression::loader::applies(a, &spec.stage, &spec.backend, &spec.surface))
            .map(|a| a.id.as_str())
            .collect();
        for want in ["I1.effective-spec", "I1.invalid-kind-rejected", "I1.invalid-status-rejected", "I1.probes-change-nothing", "I1.closed"] {
            assert!(ids.contains(&want), "{want} missing from I1 {b} reopen: {ids:?}");
        }
    }
    for x in &c.manifest.cells {
        if x.mandatory {
            assert_eq!(x.plan, pim_regression::fixture::CellPlan::Evaluate, "{}", x.id);
        }
    }
}

/// A required cell whose only assertions are scoped to live-only
/// observations cannot pass empty: admission refuses it.
#[test]
fn manifest_reopen_cell_cannot_pass_with_zero_assertions() {
    let d = tempfile::tempdir().unwrap();
    corpus(d.path(), |_, o, c| {
        o["assertions"][0]["at"] = json!("ab");
        c[1]["stage"] = json!("reopen");
    });
    let e = Corpus::load(d.path()).unwrap_err();
    assert_eq!(e.kind, "malformed");
    assert!(e.message.contains("no assertion applies"), "{e}");
    // Listing the stage explicitly makes it applicable again.
    let d = tempfile::tempdir().unwrap();
    corpus(d.path(), |_, o, c| {
        o["assertions"][0]["check"] = json!({"op": "exists", "path": "nodes"});
        o["assertions"][0]["stages"] = json!(["live", "reopen"]);
        c[1]["stage"] = json!("reopen");
    });
    assert_eq!(kind_of(d.path()), "ok");
}
