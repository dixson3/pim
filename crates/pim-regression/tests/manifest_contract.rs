//! Issue 2.1 / SC2: strict admission rejects every malformed, duplicate,
//! dangling, mis-pinned or escaping input BEFORE any store side effect, and
//! the runner owns and removes its scratch on success and on failure.

use std::path::Path;
use std::process::Command;

use pim_regression::loader::{Corpus, sha256_hex};
use pim_regression::{RunOptions, bootstrap};
use serde_json::{Value, json};

/// A mutation applied to (manifest, oracle, fixture) JSON copies before re-loading.
type Tamper = Box<dyn Fn(&mut Value, &mut Value, &mut Value)>;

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
        {"id": "T1.main/sqlite/library/live", "family": "T1", "set": "main", "backend": "sqlite", "surface": "library", "stage": "live", "mandatory": true, "plan": "evaluate"},
        {"id": "T1.main/git/library/live", "family": "T1", "set": "main", "backend": "git", "surface": "library", "stage": "live", "mandatory": true, "plan": "evaluate"},
        {"id": "T1.main/git/library/rebuild", "family": "T1", "set": "main", "backend": "git", "surface": "library", "stage": "rebuild", "mandatory": true, "plan": "evaluate"}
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
        "profiles": [{"name": "p", "description": "d", "cells": ["T1.main/sqlite/library/live"]}]
    });
    std::fs::write(
        dir.join("manifest.json"),
        serde_json::to_string_pretty(&manifest).unwrap(),
    )
    .unwrap();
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
    assert_eq!(c.manifest.cells.len(), 3);
    assert_eq!(c.corpus_digest.len(), 64);
}

#[test]
fn manifest_rejects_unknown_fields_and_versions() {
    let cases: Vec<(&str, Tamper)> = vec![
        (
            "fixture field",
            Box::new(|f, _, _| f["surprise"] = json!(1)),
        ),
        (
            "step field",
            Box::new(|f, _, _| f["steps"][0]["surprise"] = json!(1)),
        ),
        (
            "oracle field",
            Box::new(|_, o, _| o["assertions"][0]["surprise"] = json!(1)),
        ),
        (
            "check op",
            Box::new(|_, o, _| o["assertions"][0]["check"]["op"] = json!("regex")),
        ),
        (
            "step kind",
            Box::new(|f, _, _| f["steps"][0]["do"] = json!("raw_inject")),
        ),
        (
            "cell field",
            Box::new(|_, _, c| c[0]["surprise"] = json!(1)),
        ),
    ];
    for (name, edit) in cases {
        let d = tempfile::tempdir().unwrap();
        corpus(d.path(), |f, o, c| edit(f, o, c));
        assert_eq!(kind_of(d.path()), "malformed", "{name}");
    }
    let d = tempfile::tempdir().unwrap();
    corpus(d.path(), |f, _, _| {
        f["schema"] = json!("pim-regression-fixture/v2")
    });
    assert_eq!(kind_of(d.path()), "unknown_version");
    let d = tempfile::tempdir().unwrap();
    corpus(d.path(), |_, _, _| {});
    rewrite_manifest(d.path(), |m| {
        m["schema"] = json!("pim-regression-manifest/v9")
    });
    assert_eq!(kind_of(d.path()), "unknown_version");
}

#[test]
fn manifest_rejects_duplicate_keys_ids_labels_and_cells() {
    let d = tempfile::tempdir().unwrap();
    corpus(d.path(), |_, _, _| {});
    let p = d.path().join("manifest.json");
    let text = std::fs::read_to_string(&p).unwrap().replacen(
        "\"corpus\": \"test\",",
        "\"corpus\": \"test\", \"corpus\": \"x\",",
        1,
    );
    std::fs::write(&p, text).unwrap();
    assert_eq!(kind_of(d.path()), "malformed", "duplicate JSON key");

    let cases: Vec<Tamper> = vec![
        Box::new(|f, _, _| f["steps"][1]["id"] = json!("a")),
        Box::new(|f, _, _| f["steps"][1]["label"] = json!("a")),
        Box::new(|_, _, c| {
            let dup = c[0].clone();
            c.as_array_mut().unwrap().push(dup)
        }),
        Box::new(|f, _, _| {
            f["namespaces"]
                .as_array_mut()
                .unwrap()
                .push(json!({"name": "rel", "app": null}))
        }),
    ];
    for edit in cases {
        let d = tempfile::tempdir().unwrap();
        corpus(d.path(), |f, o, c| edit(f, o, c));
        assert_eq!(kind_of(d.path()), "duplicate");
    }
}

#[test]
fn manifest_rejects_dangling_and_malformed_references() {
    let dangling: Vec<Tamper> = vec![
        Box::new(|f, _, _| f["steps"][2]["args"]["to"] = json!("$nobody")),
        Box::new(|f, _, _| f["steps"][2]["ns"] = json!("elsewhere")),
        Box::new(|_, _, c| c[0]["family"] = json!("T9")),
    ];
    for edit in dangling {
        let d = tempfile::tempdir().unwrap();
        corpus(d.path(), |f, o, c| edit(f, o, c));
        assert_eq!(kind_of(d.path()), "dangling");
    }
    let malformed: Vec<Tamper> = vec![
        Box::new(|f, _, _| f["namespaces"][0]["app"] = json!("ontology")),
        Box::new(|f, _, _| f["namespaces"][0]["name"] = json!("_config")),
        Box::new(|_, _, c| {
            c[0]["plan"] = json!("not-run");
            c[0]["reason"] = json!("keep bootstrap green")
        }),
        Box::new(|_, _, c| c[1]["plan"] = json!("not-run")),
        Box::new(|_, _, c| c[0]["stage"] = json!("sync:everything")),
        Box::new(
            |f, _, _| f["reopen_probes"] = json!([{"do": "verb", "id": "p", "ns": "rel", "verb": "node_create", "args": {"kind": "x"}}]),
        ),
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
    rewrite_manifest(d.path(), |m| {
        m["profiles"][0]["cells"] =
            json!(["T1.main/sqlite/library/live", "T1.main/sqlite/library/live"])
    });
    assert_eq!(kind_of(d.path()), "duplicate");
    let d = tempfile::tempdir().unwrap();
    corpus(d.path(), |_, _, _| {});
    rewrite_manifest(d.path(), |m| {
        m["profiles"][0]["cells"] = json!(["T1.main/none/library/x"])
    });
    assert_eq!(kind_of(d.path()), "dangling");
    // A rebuild cell without its live cell cannot be judged for stage
    // equivalence (the test corpus names cells by its own convention).
    let d = tempfile::tempdir().unwrap();
    corpus(d.path(), |_, _, c| {
        c.as_array_mut().unwrap().remove(1);
    });
    assert_eq!(kind_of(d.path()), "dangling");
    // Cell identity is canonical, derived from its fields.
    let d = tempfile::tempdir().unwrap();
    corpus(d.path(), |_, _, c| c[0]["id"] = json!("T1/sqlite/live"));
    assert_eq!(kind_of(d.path()), "malformed");
}

#[test]
fn manifest_rejects_stale_pins_and_unsafe_paths() {
    let d = tempfile::tempdir().unwrap();
    corpus(d.path(), |_, _, _| {});
    // Silent oracle rebasing: edit the oracle without re-pinning.
    let p = d.path().join("oracles/T1.json");
    let text = std::fs::read_to_string(&p)
        .unwrap()
        .replace("\"value\": 1", "\"value\": 2");
    std::fs::write(&p, text).unwrap();
    assert_eq!(kind_of(d.path()), "digest_mismatch");

    for bad in ["../outside.json", "/etc/passwd", "fixtures/../../x.json"] {
        let d = tempfile::tempdir().unwrap();
        corpus(d.path(), |_, _, _| {});
        rewrite_manifest(d.path(), |m| {
            m["families"][0]["fixture"]["path"] = json!(bad)
        });
        assert_eq!(kind_of(d.path()), "unsafe_path", "{bad}");
    }
    #[cfg(unix)]
    {
        let outside = tempfile::tempdir().unwrap();
        let d = tempfile::tempdir().unwrap();
        corpus(d.path(), |_, _, _| {});
        std::fs::rename(
            d.path().join("fixtures/T1.json"),
            outside.path().join("T1.json"),
        )
        .unwrap();
        std::os::unix::fs::symlink(
            outside.path().join("T1.json"),
            d.path().join("fixtures/T1.json"),
        )
        .unwrap();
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
        Box::new(|f: &mut Value, _: &mut Value, _: &mut Value| f["steps"][0]["surprise"] = json!(1))
            as Box<dyn Fn(&mut Value, &mut Value, &mut Value)>,
        Box::new(|f: &mut Value, _: &mut Value, _: &mut Value| {
            f["steps"][2]["args"]["to"] = json!("$nobody")
        }),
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
    if !pim_regression::isolation::reexec_hermetic(
        "manifest_scratch_is_removed_on_success_and_on_setup_failure",
    ) {
        return;
    }
    let parent = tempfile::tempdir().unwrap();
    let d = tempfile::tempdir().unwrap();
    corpus(d.path(), |_, _, _| {});
    let opts = RunOptions {
        code_revision: "test".into(),
        scratch_parent: Some(parent.path().to_path_buf()),
        ..RunOptions::default()
    };
    let r = bootstrap(d.path(), &opts).unwrap();
    assert_eq!(r.cells.len(), 3);
    assert!(
        r.cells
            .iter()
            .all(|c| c.semantic_status == pim_regression::result::SemanticStatus::ShippedPass),
        "{:#?}",
        r.cells
    );
    assert_eq!(entries(parent.path()), 0, "scratch removed after success");

    // An adapter failure (a step declared to create a node appends none) is
    // a setup error (exit 2), never a semantic result; scratch is removed.
    let d = tempfile::tempdir().unwrap();
    corpus(d.path(), |f, _, _| f["steps"][2]["label"] = json!("zz"));
    let r = bootstrap(d.path(), &opts).unwrap();
    assert_eq!(r.bootstrap.exit, 2, "{:?}", r.bootstrap);
    assert!(
        r.cells
            .iter()
            .all(|c| c.execution_outcome == pim_regression::result::ExecutionOutcome::SetupError),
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
        "I1", "I2", "G1", "P1", "P2", "X1", "N1", "F1", "G2", "X2", "D14", "D15", "D16", "D17",
        "D18", "D19", "D20", "D21", "D22", "A8", "A9",
    ];
    for f in floor {
        assert!(c.family(f).is_some(), "family {f} missing");
    }
    for n in 14..=22 {
        assert_eq!(
            c.family(&format!("D{n}")).unwrap().owner.as_deref(),
            Some(format!("#{n}").as_str())
        );
    }
    let seed = ["I1", "I2", "G1", "P1", "P2", "X1", "N1", "F1"];
    let seed_cells = c
        .manifest
        .cells
        .iter()
        .filter(|x| {
            seed.contains(&x.family.as_str())
                && x.surface == "library"
                && ["live", "reopen", "rebuild"].contains(&x.stage.as_str())
        })
        .filter(|x| x.mandatory)
        .count();
    assert_eq!(seed_cells, 48, "8 cases x 2 backends x 3 stages");
    for (fam, n) in [("P2", 4), ("X1", 4)] {
        let sched = c
            .manifest
            .cells
            .iter()
            .filter(|x| x.family == fam && x.stage.starts_with("sync:"))
            .count();
        assert_eq!(sched, n, "{fam} schedules");
    }
    let cli = c
        .manifest
        .cells
        .iter()
        .filter(|x| x.surface == "cli" && x.mandatory)
        .count();
    assert_eq!(cli, 6, "I1/G1/P1 x 2 backends");
    // Required post-reopen assertions are present in BOTH I1 reopen cells:
    // effective binding, invalid writes rejected, zero mutation.
    let (i1, _) = &c.oracles["I1"];
    for b in ["sqlite", "git"] {
        let spec = c
            .manifest
            .cells
            .iter()
            .find(|x| x.id == format!("I1.main/{b}/library/reopen"))
            .unwrap();
        let ids: Vec<&str> = i1
            .assertions
            .iter()
            .filter(|a| {
                a.set == spec.set
                    && pim_regression::loader::applies(a, &spec.stage, &spec.backend, &spec.surface)
            })
            .map(|a| a.id.as_str())
            .collect();
        for want in [
            "I1.effective-spec",
            "I1.invalid-kind-rejected",
            "I1.invalid-status-rejected",
            "I1.probes-change-nothing",
            "I1.closed",
        ] {
            assert!(
                ids.contains(&want),
                "{want} missing from I1 {b} reopen: {ids:?}"
            );
        }
    }
    for x in &c.manifest.cells {
        if x.mandatory {
            assert_eq!(
                x.plan,
                pim_regression::fixture::CellPlan::Evaluate,
                "{}",
                x.id
            );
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
        c[2]["stage"] = json!("reopen");
        c[2]["id"] = json!("T1.main/git/library/reopen");
    });
    let e = Corpus::load(d.path()).unwrap_err();
    assert_eq!(e.kind, "malformed");
    assert!(e.message.contains("no assertion applies"), "{e}");
    // Listing the stage explicitly makes it applicable again.
    let d = tempfile::tempdir().unwrap();
    corpus(d.path(), |_, o, c| {
        o["assertions"][0]["check"] = json!({"op": "exists", "path": "nodes"});
        o["assertions"][0]["stages"] = json!(["live", "reopen"]);
        c[2]["stage"] = json!("reopen");
        c[2]["id"] = json!("T1.main/git/library/reopen");
    });
    assert_eq!(kind_of(d.path()), "ok");
}

/// Copy the committed corpus into `dir` (every pinned file).
fn copy_committed(dir: &Path) {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/regression");
    for sub in ["", "fixtures", "oracles", "streams"] {
        std::fs::create_dir_all(dir.join(sub)).unwrap();
        for e in std::fs::read_dir(src.join(sub)).unwrap() {
            let e = e.unwrap();
            if e.file_type().unwrap().is_file() {
                std::fs::copy(e.path(), dir.join(sub).join(e.file_name())).unwrap();
            }
        }
    }
}

/// Re-pin a stream file in the copied manifest (so admission, not the
/// stale-digest check, is what is exercised).
fn repin(dir: &Path, rel: &str) {
    let digest = sha256_hex(&std::fs::read(dir.join(rel)).unwrap());
    rewrite_manifest(dir, |m| {
        for s in m["streams"].as_array_mut().unwrap() {
            for k in ["iotas", "labels"] {
                if s[k]["path"] == rel {
                    s[k]["sha256"] = json!(digest);
                }
            }
        }
    });
}

/// Review H3: a correctly re-pinned malformed captured stream is refused
/// at admission — before any scratch or store exists — never replayed in
/// part.
#[test]
fn manifest_rejects_repinned_malformed_streams_before_any_store() {
    type Edit = Box<dyn Fn(&mut Vec<String>, &mut Value)>;
    let cases: Vec<(&str, &str, Edit)> = vec![
        (
            "unknown field",
            "malformed",
            Box::new(|l, _| {
                let mut v: Value = serde_json::from_str(&l[0]).unwrap();
                v["unknown_review_field"] = json!(1);
                l[0] = serde_json::to_string(&v).unwrap();
            }),
        ),
        (
            "does not hash to its id",
            "malformed",
            Box::new(|l, _| {
                let mut v: Value = serde_json::from_str(&l[0]).unwrap();
                v["target"] = json!("ab".repeat(32));
                l[0] = serde_json::to_string(&v).unwrap();
            }),
        ),
        (
            "duplicate stamp",
            "duplicate",
            Box::new(|l, _| {
                let first = l[0].clone();
                l.push(first);
            }),
        ),
        (
            "not JSON",
            "malformed",
            Box::new(|l, _| l[3] = "{not json".into()),
        ),
        (
            "label to an id the stream never creates",
            "dangling",
            Box::new(|_, lab| lab["P1"]["nodes"]["c1"] = json!("00".repeat(32))),
        ),
        (
            "unknown label key",
            "malformed",
            Box::new(|_, lab| lab["P1"]["surprise"] = json!({})),
        ),
        (
            "labels missing a family",
            "malformed",
            Box::new(|_, lab| {
                lab.as_object_mut().unwrap().remove("X1");
            }),
        ),
    ];
    for (name, kind, edit) in cases {
        let d = tempfile::tempdir().unwrap();
        copy_committed(d.path());
        let ip = d.path().join("streams/pxx-valid.jsonl");
        let lp = d.path().join("streams/pxx-valid.labels.json");
        let mut lines: Vec<String> = std::fs::read_to_string(&ip)
            .unwrap()
            .lines()
            .map(str::to_string)
            .collect();
        let mut labels: Value =
            serde_json::from_str(&std::fs::read_to_string(&lp).unwrap()).unwrap();
        edit(&mut lines, &mut labels);
        std::fs::write(&ip, lines.join("\n") + "\n").unwrap();
        std::fs::write(&lp, serde_json::to_string_pretty(&labels).unwrap()).unwrap();
        repin(d.path(), "streams/pxx-valid.jsonl");
        repin(d.path(), "streams/pxx-valid.labels.json");
        assert_eq!(
            kind_of(d.path()),
            kind,
            "{name}: {:?}",
            Corpus::load(d.path()).err()
        );
        let parent = tempfile::tempdir().unwrap();
        let opts = RunOptions {
            code_revision: "test".into(),
            scratch_parent: Some(parent.path().to_path_buf()),
            ..RunOptions::default()
        };
        assert!(
            bootstrap(d.path(), &opts).is_err(),
            "{name}: bootstrap must refuse"
        );
        assert_eq!(
            entries(parent.path()),
            0,
            "{name}: no scratch/store was created"
        );
    }
    // The unmodified copy is admitted (the edits, not the copy, are refused).
    let d = tempfile::tempdir().unwrap();
    copy_committed(d.path());
    assert_eq!(kind_of(d.path()), "ok");
}

/// Review H2: ambient Git repository/object/alternate/config/trace
/// overrides are refused before anything runs; an external sentinel
/// directory stays untouched.
#[test]
fn manifest_ambient_git_overrides_are_refused_and_write_nothing_outside() {
    let bin = env!("CARGO_BIN_EXE_pim-regression");
    let corpus_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/regression");
    let sentinel = tempfile::tempdir().unwrap();
    let s = sentinel.path();
    let out_dir = tempfile::tempdir().unwrap();
    let report = out_dir.path().join("report.json");
    let cases: Vec<(&str, String)> = vec![
        ("GIT_OBJECT_DIRECTORY", s.display().to_string()),
        ("GIT_DIR", s.display().to_string()),
        ("GIT_ALTERNATE_OBJECT_DIRECTORIES", s.display().to_string()),
        ("GIT_COMMON_DIR", s.display().to_string()),
        ("GIT_INDEX_FILE", s.join("index").display().to_string()),
        ("GIT_CONFIG_PARAMETERS", "'core.hooksPath'='/tmp'".into()),
        ("GIT_CONFIG_COUNT", "1".into()),
        (
            "GIT_CONFIG_GLOBAL",
            s.join("gitconfig").display().to_string(),
        ),
        ("GIT_TRACE", s.join("trace").display().to_string()),
        ("GIT_TRACE_PACKET", s.join("packet").display().to_string()),
    ];
    for (k, v) in cases {
        let out = Command::new(bin)
            .args(["bootstrap", "--corpus"])
            .arg(&corpus_dir)
            .arg("--report")
            .arg(&report)
            .args(["--code-revision", "test"])
            .env(k, &v)
            .output()
            .unwrap();
        assert_eq!(
            out.status.code(),
            Some(2),
            "{k}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            String::from_utf8_lossy(&out.stderr).contains(k),
            "{k} named in the refusal"
        );
        assert_eq!(
            entries(s),
            0,
            "{k}: nothing written to the external sentinel"
        );
        assert!(!report.exists(), "{k}: no report written");
    }
    // The allowlisted hermetic values are accepted (the refusal is specific).
    assert!(
        pim_regression::isolation::ALLOWED
            .iter()
            .any(|(k, v)| *k == "GIT_CONFIG_GLOBAL" && *v == Some("/dev/null"))
    );
}

// ---- round 2, H2: ambient Git CONFIG (not only variables) -----------------

const HOOKS: &[&str] = &[
    "pre-push",
    "pre-receive",
    "post-receive",
    "update",
    "post-update",
    "reference-transaction",
];

/// A fresh HOME whose ~/.gitconfig points core.hooksPath at hooks that
/// append to files in `sentinel` (both owned by this test, never the
/// operator's).
fn evil_home(root: &Path, sentinel: &Path) -> std::path::PathBuf {
    let home = root.join("home");
    let hooks = root.join("hooks");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&hooks).unwrap();
    for h in HOOKS {
        let p = hooks.join(h);
        std::fs::write(
            &p,
            format!(
                "#!/bin/sh\necho \"$0 $*\" >> '{}/{h}'\nexit 0\n",
                sentinel.display()
            ),
        )
        .unwrap();
        #[cfg(unix)]
        std::fs::set_permissions(&p, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    }
    std::fs::write(
        home.join(".gitconfig"),
        format!("[core]\n\thooksPath = {}\n", hooks.display()),
    )
    .unwrap();
    home
}

fn clean_env(c: &mut Command, home: &Path) {
    c.env_clear().env("HOME", home);
    if let Some(p) = std::env::var_os("PATH") {
        c.env("PATH", p);
    }
}

/// Control: the probe is live — an UNCONFINED push fires the hooks.
#[test]
fn manifest_gitconfig_hook_probe_is_live_when_unconfined() {
    let root = tempfile::tempdir().unwrap();
    let sentinel = root.path().join("sentinel");
    std::fs::create_dir_all(&sentinel).unwrap();
    let home = evil_home(root.path(), &sentinel);
    let git = |args: &[&str]| {
        let mut c = Command::new("git");
        clean_env(&mut c, &home);
        let ok = c.args(args).output().unwrap().status.success();
        assert!(ok, "git {args:?}");
    };
    let remote = root.path().join("remote.git");
    let work = root.path().join("work");
    git(&["init", "-q", "--bare", remote.to_str().unwrap()]);
    git(&["init", "-q", work.to_str().unwrap()]);
    git(&[
        "-C",
        work.to_str().unwrap(),
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@invalid",
        "commit",
        "-q",
        "--allow-empty",
        "-m",
        "x",
    ]);
    git(&[
        "-C",
        work.to_str().unwrap(),
        "push",
        "-q",
        remote.to_str().unwrap(),
        "HEAD:refs/heads/x",
    ]);
    assert!(
        entries(&sentinel) > 0,
        "the ~/.gitconfig hook probe must fire when unconfined"
    );
}

/// Child bodies (no-ops unless spawned by the probe test below).
#[test]
fn isolation_child_unconfined() {
    if std::env::var("PIM_REGRESSION_PROBE").as_deref() != Ok("unconfined") {
        return;
    }
    let c = Corpus::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/regression"))
        .unwrap();
    let s = pim_regression::scratch::Scratch::new(None).unwrap();
    let recs = pim_regression::run_cells_where(&c, &s, &RunOptions::default(), |x| {
        x.stage == "sync:rejected-push-retry"
    });
    assert_eq!(recs.len(), 2);
    for r in &recs {
        assert_eq!(
            r.execution_outcome,
            pim_regression::result::ExecutionOutcome::SetupError
        );
        assert!(
            r.reason.as_deref().unwrap().contains("unconfined"),
            "{:?}",
            r.reason
        );
    }
    let d = tempfile::tempdir().unwrap();
    corpus(d.path(), |_, _, _| {});
    let e = bootstrap(d.path(), &RunOptions::default()).expect_err("bootstrap refuses unconfined");
    assert!(e.contains("unconfined"), "{e}");
}

#[test]
fn isolation_child_hermetic() {
    if std::env::var("PIM_REGRESSION_PROBE").as_deref() != Ok("hermetic") {
        return;
    }
    let c = Corpus::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/regression"))
        .unwrap();
    let s = pim_regression::scratch::Scratch::new(None).unwrap();
    let recs = pim_regression::run_cells_where(&c, &s, &RunOptions::default(), |x| {
        x.stage == "sync:rejected-push-retry"
    });
    assert_eq!(recs.len(), 2);
    for r in &recs {
        assert_eq!(
            r.execution_outcome,
            pim_regression::result::ExecutionOutcome::Evaluated,
            "{:?}",
            r.reason
        );
        assert!(r.expectation_match);
        assert_eq!(
            r.evidence["observation"]["sync"]["hermetic_git_config"],
            true
        );
        assert_eq!(
            r.evidence["observation"]["sync"]["rejected_push"], true,
            "a real push ran"
        );
    }
}

/// Review round 2, H2: with ~/.gitconfig hooks armed, NO entrypoint lets a
/// backend Git process run them: the library refuses unconfined runs, the
/// hermetic library path and the binary run real pushes, and the external
/// sentinel stays empty throughout.
#[test]
fn manifest_gitconfig_hooks_never_fire_on_any_entrypoint() {
    let root = tempfile::tempdir().unwrap();
    let sentinel = root.path().join("sentinel");
    std::fs::create_dir_all(&sentinel).unwrap();
    let home = evil_home(root.path(), &sentinel);
    let me = std::env::current_exe().unwrap();
    for (probe, hermetic) in [("unconfined", false), ("hermetic", true)] {
        let mut c = Command::new(&me);
        clean_env(&mut c, &home);
        c.args([
            &format!("isolation_child_{probe}"),
            "--exact",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(pim_regression::isolation::CHILD_MARKER, "1")
        .env("PIM_REGRESSION_PROBE", probe);
        if hermetic {
            c.env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_CONFIG_GLOBAL", "/dev/null");
        }
        let out = c.output().unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            out.status.success() && text.contains("1 passed"),
            "{probe} child:\n{text}"
        );
        assert_eq!(entries(&sentinel), 0, "{probe}: no hook fired");
    }
    // The binary: GIT_CONFIG_* unset, armed HOME. It sets hermetic config
    // itself; its sync cells run real pushes; nothing fires.
    let report = root.path().join("report.json");
    let mut c = Command::new(env!("CARGO_BIN_EXE_pim-regression"));
    clean_env(&mut c, &home);
    let out = c
        .args(["bootstrap", "--corpus"])
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/regression"))
        .arg("--report")
        .arg(&report)
        .args(["--code-revision", "probe"])
        .output()
        .unwrap();
    assert!(
        report.exists(),
        "binary ran: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let r: Value = serde_json::from_str(&std::fs::read_to_string(&report).unwrap()).unwrap();
    let synced = r["cells"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| {
            c["stage"].as_str().unwrap().starts_with("sync:")
                && c["execution_outcome"] == "evaluated"
        })
        .count();
    assert_eq!(synced, 8, "every sync cell ran under the binary");
    assert_eq!(entries(&sentinel), 0, "binary: no hook fired");
}
