#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.12"
# ///
"""Derive `.repair-evidence/diagnostics.json` from the bounded experiment
outputs of node `diagnose-design` (plan `ladybugdb-query-memory-repair`).

Every measurement names the experiment stdout it came from (with sha256), so
the file is a reproducible view of receipts, not hand-entered numbers.
Point-read variants carry at most 100 samples (repair contract).

    build-diagnostics.py [--evidence .repair-evidence]

Author: James Dixson. MIT.
"""

from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--evidence", default=".repair-evidence")
    ev = Path(ap.parse_args().evidence)
    ex = ev / "experiments"
    src: dict[str, dict] = {}
    shas: dict[str, str] = {}

    def load(name: str) -> dict:
        p = ex / f"{name}.stdout"
        shas[name] = hashlib.sha256(p.read_bytes()).hexdigest()
        src[name] = json.loads(p.read_text())
        return src[name]

    ms: list[dict] = []

    def stat(mid, exp, kind, d, unit="ms", note=None):
        m = {"id": mid, "experiment": exp, "kind": kind, "unit": unit, "n": d["n"]}
        for k in ("p50", "p95", "p99", "max", "mean"):
            if k in d:
                m[k] = round(d[k], 4)
        if note:
            m["note"] = note
        ms.append(m)

    def val(mid, exp, kind, v, unit, n=1, note=None):
        m = {"id": mid, "experiment": exp, "kind": kind, "unit": unit, "n": n, "value": v}
        if note:
            m["note"] = note
        ms.append(m)

    d03 = load("d03-writeprobe-n10000-pool256")
    d04 = load("d04-repoproto-n2000")
    d05 = load("d05-readprobe-direct-n10000-pool64")
    d07 = load("d07-readprobe-owner-n10000-pool64")
    d08 = load("d08-cmdprobe-n10000-pool64-from-d03")
    d02 = load("d02-writeprobe-n10000-pool64")
    x11 = load("x11-full-n10000-l500-pool64")

    # Point reads (n <= 100 per variant), 10k/20k store, 64 MiB pool.
    for k, v in d05["native_session_point"].items():
        stat(f"native_point_{k}", "d05", "point_read", v)
    stat("native_fresh_session_node", "d05", "point_read", d05["native_fresh_session_node"])
    for k, v in d07["owner_point"].items():
        stat(f"owner_point_{k}", "d07", "point_read", v)
    # Statement-cache lifetime and plan shape (in-memory prototype, N=2000).
    for g in ("record_7q", "outgoing_1q", "narrow_node_row_1q"):
        for k, v in d04[g].items():
            stat(f"proto_{g}_{k}", "d04", "point_read", v, note="in-memory prototype, not on-disk")
    for k, v in d04["physical_plans"].items():
        val(f"proto_plan_{k}_single_exec", "d04", "plan", round(v["single_exec_ms"], 4), "ms")
    # Readiness: incomplete within a 25 s diagnostic deadline.
    for exp, d, key in (
        ("d05", d05, "native_core_readiness"),
        ("d05", d05, "app_local_readiness"),
        ("d07", d07, "owner_core_readiness"),
        ("d07", d07, "app_owner_readiness"),
    ):
        r = d[key]
        val(f"{key}_elapsed_at_deadline", exp, "readiness", round(r["ms"], 1), "ms",
            note="did NOT complete: diagnostic deadline reached; lower bound only")
        val(f"{key}_primitive_calls_at_deadline", exp, "readiness", r["calls"]["total"], "count")
    # Startup.
    stat("direct_open_startup", "d05", "startup", d05["startup_open_ms"])
    stat("owner_cold_start_connect", "d07", "startup", d07["owner_cold_start_connect_ms"])
    val("full_scan_10k_native", "d05", "scan", round(d05["full_scan"]["ms"], 1), "ms")
    val("full_scan_10k_owner", "d07", "scan", round(d07["owner_full_scan"]["ms"], 1), "ms")
    # Writes.
    for exp, d in (("d03", d03), ("d08", d08)):
        pool = d["buffer_pool_bytes"] // (1 << 20)
        for k in ("labels_total_ms", "labels_stage_ms", "labels_commit_ms", "closes_total_ms"):
            stat(f"write_{k[:-3]}_pool{pool}", exp, "write_command", d[k])
        fc = d["final_checkpoint"]
        val(f"checkpoint_ms_pool{pool}", exp, "checkpoint", round(fc["ms"], 1), "ms",
            note=f"explicit checkpoint of {fc['wal_before']} WAL bytes")
        val(f"checkpoint_wal_bytes_pool{pool}", exp, "checkpoint", fc["wal_before"], "bytes")
        val(f"disk_growth_bytes_pool{pool}", exp, "disk", d["disk_growth_bytes"], "bytes")
        val(f"rss_peak_self_pool{pool}", exp, "rss", d["rss_kb_peak_sampled_self"], "KiB")
    val("import_10k_one_txn_pool256", "d03", "import", round(d03["import"]["ms"], 1), "ms")
    val("disk_bytes_after_import_10k", "d03", "disk", d03["disk_bytes_after_import"], "bytes")
    val("import_10k_one_txn_pool64_failed_after", "d02", "import", round(d02["import"]["ms"], 1), "ms",
        note="FAILED: buffer pool full inside the one import transaction")
    p = d04["persist_500_labels"]
    for k in ("admission_ms_in_memory_projection", "rust_load_reduce_ms", "rust_overlay_clone_ms",
              "native_upsert_statements_ms", "native_commit_ms"):
        val(f"persist500_{k}", "d04", "write_attribution", round(p[k], 4), "ms",
            note="in-memory prototype, not on-disk")
    val("admission_node_reads_per_500_label_adds", "d04", "read_amplification",
        p["admission_reads_500_label_adds"]["total"], "count")
    val("admission_reads_edge_add_blocks", "d04", "read_amplification",
        p["admission_reads_per_op"]["edge_add_blocks"]["calls"]["total"], "count")
    # Memory.
    val("owner_rss_idle", "d07", "rss", d07["owner_rss_kb_idle"], "KiB")
    val("owner_rss_after_reads", "d07", "rss", d07["owner_rss_kb_after_reads"], "KiB")
    val("three_owner_rss_total", "d07", "rss", d07["multi_owner_rss_kb"]["total"], "KiB", n=3,
        note="stores: 10k, 10k, 2k nodes; after 100 point reads each; read-only")
    val("x11_fault_wal_bytes", "x11", "checkpoint", x11["fault"]["wal_bytes_at_fault"], "bytes",
        note="post-commit checkpoint failed at 64 MiB")

    out = {
        "schema_version": 1,
        "node": "diagnose-design",
        "host": {"platform": "macOS arm64", "cpu": "Apple M5", "cores": 10, "memory_bytes": 25769803776,
                 "shared_host_note": "interactive host; one unrelated idle test process present"},
        "sources": {k: {"stdout_sha256": v} for k, v in shas.items()},
        "measurements": ms,
    }
    (ev / "diagnostics.json").write_text(json.dumps(out, indent=1) + "\n")
    print(json.dumps({"measurements": len(ms), "sources": len(shas)}))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
