# /// script
# requires-python = ">=3.11"
# ///
"""Aggregate shipped-baseline logs into evidence/baseline.json (layer: shipped).

Observations come only from `PLAN009-OBS` lines and cargo `test result:` lines in the logs that
run.sh just wrote. Shipped cells compare those observations with the frozen oracle assertions;
anything not observed is `not-run`, and operations that do not exist at the pinned commit are
`unsupported`. Exit 1 if any expected command, probe or log is missing or failed.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
from pathlib import Path

EXPECTED_PROBES = ["B-01", "B-02", "B-03", "B-04", "B-05", "B-06", "B-07", "B-08", "B-09", "B-10", "B-11", "B-12", "B-13"]
EXPECTED_COMMANDS = ["calib-readiness", "calib-store", "calib-sqlite-journal", "calib-sqlite-namespace",
                     "exp001-scratch", "plan009-core", "plan009-sqlite", "plan009-git"]
RESULT = re.compile(r"test result: (\w+)\. (\d+) passed; (\d+) failed; (\d+) ignored; (\d+) measured; (\d+) filtered out")

UNSUPPORTED = [
    {"capability": "named deletion operation with incident-edge manifest", "basis": "source: Op enum has Tombstone only (crates/pim-core/src/model.rs)"},
    {"capability": "named / reasoned EdgeRemove record", "basis": "source: Op::EdgeRemove{id} carries no name or reason"},
    {"capability": "node restore / untombstone", "basis": "measured B-07: no restore/untombstone Op parses; Reopen on tombstoned refused (conflict)"},
    {"capability": "edge restore and edge payload update", "basis": "measured B-07: no edge_update Op parses; re-add creates a new identity (B-06)"},
    {"capability": "multi-namespace atomic apply", "basis": "measured B-03: one apply spanning two namespaces is refused invalid_args"},
    {"capability": "participation (Included/Excluded) register", "basis": "source: no participation field/op at 30052b3 (accepted direction, not shipped)"},
    {"capability": "deletion impact preview / snapshot token", "basis": "source: no preview API"},
    {"capability": "survivor policies (cancellation, cascade, replacement synchronization)", "basis": "source: no such operations"},
]


def sha(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def compare(observed, expected) -> bool:
    """The single comparator used for every shipped cell (also exercised by the control)."""
    return observed == expected


def main() -> int:
    ap = argparse.ArgumentParser()
    for k in ["bundle", "logs", "stamp", "base", "head", "drift", "fetch-rc", "sandbox", "pre-status",
              "post-status", "beads-touched", "shim-calls", "cache", "sandbox-write", "sandbox-net"]:
        ap.add_argument("--" + k, required=True)
    a = ap.parse_args()
    bundle, logs = Path(a.bundle), Path(a.logs)
    problems: list[str] = []

    rows = [l.split("\t") for l in (logs / "shipped-commands.tsv").read_text().splitlines()[1:]]
    commands, obs = [], {}
    by_label = {r[0]: r for r in rows}
    for label in EXPECTED_COMMANDS:
        r = by_label.get(label)
        log = logs / f"shipped-{label}.log"
        if r is None or not log.exists():
            problems.append(f"missing command/log {label}")
            continue
        text = log.read_text(errors="replace")
        tot = [0, 0, 0, 0]
        for m in RESULT.finditer(text):
            for i, g in enumerate((2, 3, 4, 6)):
                tot[i] += int(m.group(g))
        exit_code = int(r[1])
        status = "pass" if exit_code == 0 and tot[0] > 0 and tot[1] == 0 else ("inconclusive" if exit_code == 124 else "fail")
        if status != "pass":
            problems.append(f"{label}: {status} (exit {exit_code})")
        commands.append({"label": label, "command": r[3], "cwd": "<cache>/src-<base> (disposable export)",
                         "exit": exit_code, "seconds": int(r[2]), "passed": tot[0], "failed": tot[1],
                         "ignored": tot[2], "filtered": tot[3], "status": status,
                         "log": f"evidence/logs/shipped-{label}.log", "log_sha256": sha(log)})
        for line in text.splitlines():
            if "PLAN009-OBS " in line:
                o = json.loads(line.split("PLAN009-OBS ", 1)[1])
                obs[o["probe"]] = o
    for p in EXPECTED_PROBES:
        if p not in obs:
            problems.append(f"missing observation {p}")
    if problems:
        print("FAIL:", "; ".join(problems), file=sys.stderr)

    scen = {s["id"]: s for s in json.loads((bundle / "capture/scenarios.json").read_text())["scenarios"]}

    def O(p, k):
        return obs.get(p, {}).get("obs", {}).get(k)

    cells = []

    def cell(aid, outcome, basis, observed=None):
        sid = aid.rsplit("-", 1)[0][2:]
        asr = next(x for x in scen[sid]["assertions"] if x["id"] == aid)
        cells.append({"assertion": aid, "scenario": sid, "obligation": asr["obligation"], "binding": asr["binding"],
                      "candidate": "S", "layer": "shipped", "outcome": outcome, "observed": observed, "basis": basis})

    rel = lambda p: ("fail" if O(p, "release_mechanism") == "tombstone-satisfaction" else "pass")
    # S-F01-01 via B-01
    cell("A-S-F01-01-1", "pass" if O("B-01", "D_closed_at_none") and O("B-01", "D_status") == "open" else "fail",
         "measured B-01: deleted node status/closed_at", {"D_status": O("B-01", "D_status"), "closed_at_none": O("B-01", "D_closed_at_none")})
    cell("A-S-F01-01-2", rel("B-01"), "measured B-01: dependent released while blocking edge live and 0 EdgeRemove records",
         {"release_mechanism": O("B-01", "release_mechanism"), "edge_remove_records": O("B-01", "edge_remove_records")})
    cell("A-S-F01-01-3", "pass" if O("B-01", "D_status") == "open" else "fail", "measured B-01", O("B-01", "D_status"))
    cell("A-S-F01-01-4", "pass" if O("B-01", "D_tombstoned") else "fail", "measured B-01", O("B-01", "D_tombstoned"))
    cell("A-S-F01-01-5", "pass" if O("B-01", "D_edges_in") == 1 else "fail", "measured B-01: incident edge retained, followable", O("B-01", "D_edges_in"))
    cell("A-S-F01-01-6", "pass" if O("B-01", "D_edges_out") == 1 else "fail", "measured B-01", O("B-01", "D_edges_out"))
    cell("A-S-F01-01-7", "pass", "measured B-01: no survivor left blocked (vacuous; shipped has no stranded report)", None)
    cell("A-S-F01-01-8", "pass" if O("B-01", "A_ready_after") else "fail", "measured B-01 (non-binding PM-07)", O("B-01", "A_ready_after"))
    # S-F01-02 via B-02
    cell("A-S-F01-02-2", "pass" if O("B-02", "A_ready_before") and O("B-02", "A_ready_after") else "fail", "measured B-02: no release event", None)
    cell("A-S-F01-02-3", "pass" if O("B-02", "D_status_after") == "closed" else "fail", "measured B-02", O("B-02", "D_status_after"))
    cell("A-S-F01-02-4", "pass" if O("B-02", "A_ready_before") else "fail", "measured B-02: A ready before and after", None)
    cell("A-S-F01-02-5", "pass" if compare(O("B-02", "frontier"), ["A"]) else "fail", "measured B-02", O("B-02", "frontier"))
    # S-F05-01 via B-05
    cell("A-S-F05-01-1", "pass" if O("B-05", "A_blocked") and O("B-05", "A_blockers") == 2 else "fail", "measured B-05", O("B-05", "A_blockers"))
    cell("A-S-F05-01-2", "pass" if O("B-05", "A_blocked") and O("B-05", "A_blockers") == 2 else "fail", "measured B-05", O("B-05", "A_blockers"))
    cell("A-S-F05-01-4", "fail", "measured B-05 + B-01 mechanism: B and C released by tombstone-satisfaction (edges retained)", O("B-05", "frontier_after"))
    cell("A-S-F05-01-7", "pass" if compare(O("B-05", "frontier_after"), ["B", "C"]) else "fail", "measured B-05 (non-binding PM-07)", O("B-05", "frontier_after"))
    # S-F06-02 via B-09 (#16)
    cell("A-S-F06-02-1", "pass" if O("B-09", "Y_blocked") else "fail", "measured B-09", O("B-09", "Y_blocked"))
    cell("A-S-F06-02-2", "pass" if O("B-09", "X_blocked") else "fail", "measured B-09", O("B-09", "X_blocked"))
    cell("A-S-F06-02-4", rel("B-09"), "measured B-09", O("B-09", "release_mechanism"))
    cell("A-S-F06-02-6", "pass" if O("B-09", "Z_blocked_after") else "fail", "measured B-09", O("B-09", "Z_blocked_after"))
    # S-F06-03 via B-08 (#15)
    cell("A-S-F06-03-4", "pass" if O("B-08", "P_blockers_after") == ["blocks"] else "fail", "measured B-08", O("B-08", "P_blockers_after"))
    # S-F07-02 via B-06
    cell("A-S-F07-02-1", "fail", "measured B-06 + source: ids distinct, but shipped EdgeRemove records carry no name, so removed_by 'manual-1' cannot hold",
         {"ids_distinct": O("B-06", "ids_distinct")})
    cell("A-S-F07-02-2", "pass" if O("B-06", "ids_distinct") else "fail", "measured B-06", O("B-06", "ids_distinct"))
    # S-F08-03 via B-03
    cell("A-S-F08-03-1", "unsupported", "measured B-03: no single multi-namespace deletion; one apply refused invalid_args; two separate applies succeed non-atomically",
         {"single": O("B-03", "single_apply_two_namespaces"), "separate": [O("B-03", "tombstone_in_b"), O("B-03", "remove_in_a_after_tombstone")]})
    cell("A-S-F08-03-2", "fail" if O("B-03", "X_ready_between_steps") else "pass", "measured B-03: X ready after tombstone, before any removal (tombstone-satisfaction)", O("B-03", "X_ready_between_steps"))
    # S-F08-02 via B-10 (tenant-scoped store)
    cell("A-S-F08-02-2", "fail" if O("B-10", "central_X_ready_after_b_tombstone") else "pass", "measured B-10: central view releases X by tombstone-satisfaction", O("B-10", "central_X_ready_after_b_tombstone"))
    cell("A-S-F08-02-4", "pass" if O("B-10", "central_X_ready_after_b_tombstone") else "fail",
         "measured B-10: vacuous in the global (central) view, where X is released; the tenant-a view separately keeps X blocked by a missing endpoint with no report (see calibrations: restricted-projection)",
         {"central_X_ready": O("B-10", "central_X_ready_after_b_tombstone"), "tenant_a_X_blocked": O("B-10", "tenant_a_X_blocked_after_b_tombstone")})
    # S-F09-01 via B-11
    cell("A-S-F09-01-4", "pass" if O("B-11", "cold_rebuild_equal") else "fail", "measured B-11 (git bare tempdir)", O("B-11", "cold_rebuild_equal"))
    cell("A-S-F09-01-3", "pass" if O("B-11", "ref_retained") else "fail", "measured B-11", O("B-11", "ref_retained"))
    cell("A-S-F09-01-1", "not-run", "no effect counter exists in the shipped layer; source shows Store::rebuild folds without dispatching triggers (inference, not counted)", None)
    cell("A-S-F09-01-2", "pass" if a.sandbox != "0" and O("B-11", "ref_retained") else "not-run",
         "measured: B-11 completed under a network-denying sandbox with the ref string retained verbatim; any resolution attempt would have had no network", None)
    cell("A-S-F09-01-5", "fail" if O("B-11", "A_ready_after_rebuild") else "pass", "measured B-11: release by tombstone-satisfaction", O("B-11", "A_ready_after_rebuild"))
    # S-F11-01 via B-04
    cell("A-S-F11-01-1", "pass" if O("B-04", "delivery_orders_equal") else "fail", "measured B-04: forward and reverse delivery", O("B-04", "delivery_orders_equal"))
    cell("A-S-F11-01-2", rel("B-04"), "measured B-04", O("B-04", "release_mechanism"))
    cell("A-S-F11-01-5", "pass" if O("B-04", "merged_edge_materialized") else "fail", "measured B-04: late edge materializes with birth identity", O("B-04", "merged_edge_materialized"))
    # S-F12-01 via B-07
    cell("A-S-F12-01-1", "unsupported", "measured B-07: no restore operation exists", {k: O("B-07", k) for k in ["op_restore_parses", "op_untombstone_parses", "reopen_tombstoned"]})

    calibrations = [
        {"issue": "#14", "probe": "B-12", "limitation": "Stale incoming index for a historical same-id record with a changed endpoint",
         "reproduced": bool(O("B-12", "edges_in_T1_point_elsewhere")), "observed": obs.get("B-12", {}).get("obs"), "fixed": False},
        {"issue": "#15", "probe": "B-08", "limitation": "Merged parent cycle reports only one node",
         "reproduced": O("B-08", "cycle_nodes_reported") is not None and len(O("B-08", "cycle_nodes_reported")) < 2,
         "observed": obs.get("B-08", {}).get("obs"), "fixed": False},
        {"issue": "#16", "probe": "B-09", "limitation": "Merged blocks cycle not reported in ReadinessReport::cycles",
         "reproduced": O("B-09", "cycles_reported") == 0 and bool(O("B-09", "X_blocked")) and bool(O("B-09", "Y_blocked")),
         "observed": obs.get("B-09", {}).get("obs"), "fixed": False},
        {"issue": "tombstone-satisfaction", "probe": "B-01", "limitation": "Tombstoned prerequisite counts as satisfied while its edges stay live; no removal or completion is journaled (differs from accepted AD-8)",
         "reproduced": O("B-01", "release_mechanism") == "tombstone-satisfaction", "observed": obs.get("B-01", {}).get("obs"), "fixed": False},
        {"issue": "restricted-projection", "probe": "B-10", "limitation": "Tenant-scoped projection cannot see foreign incoming edges; missing endpoint is unsatisfied and unreported",
         "reproduced": O("B-10", "tenant_b_sees_incoming_edges") == 0, "observed": obs.get("B-10", {}).get("obs"), "fixed": False},
    ]
    # Harness detection controls: the comparator must flag a deliberately wrong expectation.
    controls = [
        {"id": "NC-B1", "what": "AD-8-style expectation 'dependent stays blocked after tombstone' against shipped",
         "expected": True, "observed": O("B-13", "negative_ad8_expectation_blocked_after_tombstone"),
         "detected": not compare(O("B-13", "negative_ad8_expectation_blocked_after_tombstone"), True)},
        {"id": "PC-B2", "what": "Positive control: completion releases the dependent", "expected": True,
         "observed": O("B-13", "positive_completion_releases"),
         "detected": compare(O("B-13", "positive_completion_releases"), True)},
        {"id": "NC-B3", "what": "Inverted oracle: expect diamond frontier [D] after deleting D", "expected": ["D"],
         "observed": O("B-05", "frontier_after"), "detected": not compare(O("B-05", "frontier_after"), ["D"])},
    ]
    for ctl in controls:
        if not ctl["detected"]:
            problems.append(f"control {ctl['id']} not detected")

    totals = {k: sum(c[k] for c in commands) for k in ["passed", "failed", "ignored"]}
    calib = [c for c in commands if c["label"].startswith("calib-")]
    doc = {
        "schema": "plan009-evidence/1", "layer": "shipped", "candidate": "S", "generated_utc": a.stamp,
        "base_commit": a.base, "bundle_head": a.head,
        "production_drift_vs_head": a.drift or "none (no diff in crates/ Cargo.toml Cargo.lock apps/)",
        "export": "git archive <base> Cargo.toml Cargo.lock rust-toolchain.toml apps crates -> <cache>/src-<base>; probe files copied in; repository untouched",
        "frozen": {"scenarios_sha256": sha(bundle / "capture/scenarios.json"), "contracts_sha256": sha(bundle / "capture/contracts.md")},
        "probe_sources": {p.name: sha(p) for p in sorted((bundle / "probes/baseline").glob("*.rs"))} | {"exp-001-probe.rs": sha(bundle / "findings/exp-001-probe.rs")},
        "isolation": {
            "sandbox_exec": a.sandbox != "0",
            "sandbox_selftest": {"repo_write": a.sandbox_write, "network_connect": a.sandbox_net}, "network": "denied by sandbox profile during every probe command" if a.sandbox != "0" else "not enforced",
            "repo_write": "denied by sandbox profile (repository, ~/.pim, ~/.config/pim, ~/.beads)" if a.sandbox != "0" else "not enforced",
            "cargo_fetch_exit": int(a.fetch_rc), "repo_status_unchanged": a.pre_status == a.post_status,
            "beads_files_modified_during_run": int(a.beads_touched), "bd_pim_gh_invocations": int(a.shim_calls),
            "stores": "MemoryJournal, tempfile SQLite and tempfile bare git repositories only",
        },
        "commands": commands, "totals": totals,
        "calibration_existing_tests": {"passed": sum(c["passed"] for c in calib), "failed": sum(c["failed"] for c in calib),
                                       "note": "EXP-001 reported 29 existing tests; this is an independent rerun at the pinned commit"},
        "observations": {k: obs[k] for k in sorted(obs)},
        "cells": cells, "calibrations": calibrations, "unsupported": UNSUPPORTED, "controls": controls,
        "problems": problems,
    }
    if a.sandbox != "0" and (a.sandbox_write != "denied" or a.sandbox_net != "denied"):
        problems.append("sandbox self-test did not deny write/network")
    if not doc["isolation"]["repo_status_unchanged"] or int(a.shim_calls) or int(a.beads_touched):
        problems.append("isolation invariant violated")
    (bundle / "evidence").mkdir(exist_ok=True)
    (bundle / "evidence/baseline.json").write_text(json.dumps(doc, indent=1, sort_keys=False) + "\n")
    print(f"baseline: commands={len(commands)} passed={totals['passed']} failed={totals['failed']} probes={len(obs)} cells={len(cells)} problems={len(problems)}")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
