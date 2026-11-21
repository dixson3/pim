"""Compare a scripts/bench-ladybug.sh run with the captured SQLite baseline.

Reads the run directory's JSON/`time -l` outputs and the verbatim baseline
copy, checks FIXTURE PARITY (same history => same iotas, nodes, live edges,
ready/blocked counts; no rejected batches), and writes comparison.json and
summary.md. Exit 1 if parity fails or an expected output is missing.
Ratios are LadybugDB / SQLite (> 1 = slower or larger). No speedup is
claimed. Run with `uv run --no-project python`.

MIT, James Dixson.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path


def load(p: Path):
    return json.loads(p.read_text())


def max_rss_bytes(p: Path) -> int | None:
    if not p.exists():
        return None
    m = re.search(r"^\s*(\d+)\s+maximum resident set size", p.read_text(), re.M)
    return int(m.group(1)) if m else None


def g(d, *path):
    for k in path:
        if not isinstance(d, dict) or k not in d:
            return None
        d = d[k]
    return d


def ratio(a, b):
    if a is None or b in (None, 0):
        return None
    return round(a / b, 2)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--baseline", required=True, type=Path)
    ap.add_argument("--run", required=True, type=Path)
    ap.add_argument("--out", required=True, type=Path)
    ap.add_argument("--md", required=True, type=Path)
    a = ap.parse_args()

    base = load(a.baseline)
    b = base["baseline"]
    run = a.run
    problems: list[str] = []

    def rj(name):
        p = run / f"{name}.json"
        if not p.exists() or p.stat().st_size == 0:
            problems.append(f"missing output {p.name}")
            return {}
        return load(p)

    gen = {"a": rj("generate-a")}
    imp = {s: rj(f"import-{s}") for s in "bc"}
    meas = rj("measure-a")
    meas2 = {}
    own = rj("owner-a")
    own3 = rj("owners3")

    # ---- fixture parity (correctness, not performance)
    fx = b["fixture"]
    for s, gd in gen.items():
        if not gd:
            continue
        for k, want in (("journal_iotas", fx["journal_iotas"]), ("projection_nodes", fx["projection_nodes"]), ("live_edges", fx["live_edges"])):
            if gd.get(k) != want:
                problems.append(f"generate-{s}: {k}={gd.get(k)} != baseline {want}")
        if g(gd, "phases", "add_edges", "batches_with_rejection") != 0:
            problems.append(f"generate-{s}: rejected edge batches")
        if g(gd, "phases", "closes", "closed") != g(b, "history_build", "a", "closes", "closed"):
            problems.append(f"generate-{s}: closes differ from baseline")
    for s, d in imp.items():
        if not d:
            continue
        for k, want in (("journal_iotas", fx["journal_iotas"]), ("projection_nodes", fx["projection_nodes"]), ("live_edges", fx["live_edges"])):
            if d.get(k) != want:
                problems.append(f"import-{s}: {k}={d.get(k)} != baseline {want}")
        if d.get("verified_records") is None:
            problems.append(f"import-{s}: not verified")
    sq = b["sqlite_measure"]
    for name, m in (("measure-a", meas), ("measure-a-repeat", meas2)):
        if not m:
            continue
        for k in ("ready", "blocked"):
            if g(m, "readiness_full_namespace", k) != g(sq, "readiness_full_namespace", k):
                problems.append(f"{name}: readiness {k}={g(m, 'readiness_full_namespace', k)} != baseline {g(sq, 'readiness_full_namespace', k)}")
    if own and own.get("readiness_full_namespace") is not None:
        for k in ("ready", "blocked"):
            got = g(own, "readiness_full_namespace", k)
            want = g(sq, "readiness_full_namespace", k)
            # The owner runs after measure-a's 250 appends (title sets and
            # related edges), which the baseline repeat shows do not change
            # readiness.
            if got != want:
                problems.append(f"owner-a: readiness {k}={got} != baseline {want}")
    if meas and meas.get("journal_iotas") != g(b, "sqlite_measure", "journal_iotas"):
        problems.append(f"measure-a: journal_iotas={meas.get('journal_iotas')} != baseline {g(b, 'sqlite_measure', 'journal_iotas')}")
    if meas and meas.get("journal_iotas_after_appends") != g(b, "sqlite_measure_repeat", "journal_iotas"):
        problems.append(
            f"measure-a: journal_iotas_after_appends={meas.get('journal_iotas_after_appends')} != baseline {g(b, 'sqlite_measure_repeat', 'journal_iotas')} (identical appended history)"
        )
    if meas2 and meas2.get("journal_iotas") != g(b, "sqlite_measure_repeat", "journal_iotas"):
        problems.append(
            f"measure-a-repeat: journal_iotas={meas2.get('journal_iotas')} != baseline {g(b, 'sqlite_measure_repeat', 'journal_iotas')} (identical appended history)"
        )
    if meas and meas.get("rebuild_events") is not None and meas.get("rebuild_events") != meas.get("journal_iotas"):
        problems.append("measure-a: rebuild replayed a different event count")

    # ---- comparison rows: (metric, sqlite, memory-ref, ladybug native, ladybug owner, unit)
    mem = b.get("memory_reference", {})
    hb = b["history_build"]["a"]
    rows = []

    def row(label, sqlite, memory, native, owner, unit="ms"):
        rows.append({"metric": label, "unit": unit, "sqlite_baseline": sqlite, "memory_reference": memory,
                     "ladybug_native": native, "ladybug_owner": owner,
                     "native_vs_sqlite": ratio(native, sqlite), "owner_vs_sqlite": ratio(owner, sqlite)})

    ga = gen.get("a", {})
    row("history: create 10k nodes (100 batches)", g(hb, "create_nodes", "ms"), None, g(ga, "phases", "create_nodes", "ms"), None)
    row("history: create batch p50", g(hb, "create_nodes", "batches", "p50_ms"), None, g(ga, "phases", "create_nodes", "batches", "p50_ms"), None)
    row("history: add 20k edges (200 batches)", g(hb, "add_edges", "ms"), None, g(ga, "phases", "add_edges", "ms"), None)
    row("history: edge batch p95", g(hb, "add_edges", "batches", "p95_ms"), None, g(ga, "phases", "add_edges", "batches", "p95_ms"), None)
    row("history: labels", g(hb, "labels", "ms"), None, g(ga, "phases", "labels", "ms"), None)
    row("history: closes", g(hb, "closes", "ms"), None, g(ga, "phases", "closes", "ms"), None)
    row("cold open (SQLite: open+replay; Ladybug: open+first read; owner: start+connect)",
        g(sq, "cold_open_replay_ms"), g(mem, "replay_ms"), g(meas, "cold_open_ms"), g(own, "owner_cold_start_connect_ms"))
    row("rebuild from journal (mean of 3; Ladybug: verified native rebuild)", g(sq, "rebuild_from_journal", "mean_ms"),
        g(mem, "rebuild_from_journal", "mean_ms"), g(meas, "rebuild_from_journal", "mean_ms"), None)
    row("verify (fold journal, compare stored graph)", None, None, g(meas, "verify_ms", "ms"), None)
    row("import 42k original events into a new store (one native transaction)", None, None,
        g(imp.get("b"), "import_one_transaction_ms"), None)
    def pick(d, prefix):
        for k, v in (d or {}).items():
            if k.startswith(prefix) and isinstance(v, dict):
                return v.get("per_op_us")
        return None

    row("point lookup per op", g(sq, "point_lookup_10k", "per_op_us"), g(mem, "point_lookup_10k", "per_op_us"),
        pick(meas, "point_lookup_"), pick(own, "point_lookup_"), "us")
    row("adjacency (out+in) per op", g(sq, "adjacency_10k", "per_op_us"), g(mem, "adjacency_10k", "per_op_us"),
        pick(meas, "adjacency_"), pick(own, "adjacency_"), "us")
    row("readiness, full namespace p50", g(sq, "readiness_full_namespace", "runs", "p50_ms"), g(mem, "readiness_full_namespace", "runs", "p50_ms"),
        g(meas, "readiness_full_namespace", "runs", "p50_ms"), g(own, "readiness_full_namespace", "runs", "p50_ms"))
    row("incremental append (set) p50", g(sq, "incremental_append_set_200", "p50_ms"), g(mem, "incremental_append_set_200", "p50_ms"),
        g(meas, "incremental_append_set_200", "p50_ms"), g(own, "incremental_append_set_200", "p50_ms"))
    row("incremental append (set) p95", g(sq, "incremental_append_set_200", "p95_ms"), g(mem, "incremental_append_set_200", "p95_ms"),
        g(meas, "incremental_append_set_200", "p95_ms"), g(own, "incremental_append_set_200", "p95_ms"))
    row("incremental append (edge) p50", g(sq, "incremental_append_edge_50", "p50_ms"), g(mem, "incremental_append_edge_50", "p50_ms"),
        g(meas, "incremental_append_edge_50", "p50_ms"), g(own, "incremental_append_edge_50", "p50_ms"))
    row("owner RPC round trip p50 (absent point read)", None, None, None, g(own, "rpc_round_trip_point_200", "p50_ms"))
    row("owner warm connect (second client)", None, None, None, g(own, "owner_warm_connect_ms"))
    mb = lambda x: None if x is None else round(x / 1e6, 1)
    row("process max RSS: measure", mb(g(sq, "max_rss_bytes")), mb(g(mem, "max_rss_bytes")),
        mb(max_rss_bytes(run / "measure-a.time")), None, "MB")
    row("process max RSS: history build", mb(g(hb, "max_rss_bytes")), None, mb(max_rss_bytes(run / "generate-a.time")), None, "MB")
    row("owner RSS idle / active (one store)", None, None, None,
        None if own.get("owner_rss_kb_idle") is None else round(own["owner_rss_kb_idle"] / 1024, 1), "MB")
    if own.get("owner_rss_kb_active") is not None:
        rows[-1]["ladybug_owner_active"] = round(own["owner_rss_kb_active"] / 1024, 1)
    idle_text = (run / "idle-rss.txt").read_text() if (run / "idle-rss.txt").exists() else ""
    m = re.search(r"aggregate_rss_kb=(\d+)", idle_text)
    row("three stores: in-process idle RSS aggregate", round(g(b, "idle_rss_three_stores", "aggregate_rss_kb") / 1024, 1), None,
        round(int(m.group(1)) / 1024, 1) if m else None, None, "MB")
    row("three stores: owner RSS aggregate idle", None, None, None,
        None if own3.get("aggregate_rss_kb_idle") is None else round(own3["aggregate_rss_kb_idle"] / 1024, 1), "MB")
    row("three stores: owner RSS aggregate active", None, None, None,
        None if own3.get("aggregate_rss_kb_active") is None else round(own3["aggregate_rss_kb_active"] / 1024, 1), "MB")
    sizes = {}
    for s in "abc":
        p = run / f"store-{s}.bytes"
        if p.exists() and p.read_text().strip():
            sizes[s] = int(p.read_text().split()[0])
    row("store on disk (a)", mb(g(b, "store_file_bytes", "a")), None, mb(sizes.get("a")), None, "MB")

    result = {
        "baseline_provenance": base["provenance"],
        "baseline_environment": b.get("environment"),
        "run_environment": (run / "environment.txt").read_text().splitlines() if (run / "environment.txt").exists() else None,
        "fixture_parity": {"ok": not problems, "problems": problems},
        "rows": rows,
        "raw": {"generate": gen, "import": imp, "measure": meas, "owner": own, "owners3": own3,
                "idle_rss": idle_text.splitlines()},
        "notes": [
            "Ratios are LadybugDB / SQLite baseline; > 1 means slower or larger. No speedup is claimed.",
            "SQLite numbers are the captured pre-retirement baseline (same machine class, separate run); SQLite is not re-measured.",
            "Ladybug native = in-process exclusive LadybugStore session; owner = per-store owner over a Unix socket (one RPC per graph read).",
            "Query samples are smaller than the baseline's 10,000 ids to fit the check budget (sizes in each run's `knobs`); per-op values are comparable, totals are not.",
            "Stores b and c are built by importing store a's original events (identical history); only store a replays the batched history build.",
        ],
    }
    a.out.write_text(json.dumps(result, indent=1, sort_keys=True) + "\n")

    def fmt(v):
        if v is None:
            return "—"
        if isinstance(v, float):
            return f"{v:.3f}" if abs(v) < 10 else f"{v:.1f}"
        return str(v)

    lines = ["# LadybugDB vs captured SQLite baseline (10k nodes / 20k edges)", "",
             f"Fixture parity: {'OK' if not problems else 'FAILED'}"]
    lines += [f"- {p}" for p in problems]
    lines += ["", "| metric | unit | SQLite (baseline) | memory ref | Ladybug native | Ladybug owner | native/SQLite | owner/SQLite |",
              "|---|---|---|---|---|---|---|---|"]
    for r in rows:
        owner = fmt(r["ladybug_owner"])
        if "ladybug_owner_active" in r:
            owner += f" / {fmt(r['ladybug_owner_active'])}"
        lines.append(f"| {r['metric']} | {r['unit']} | {fmt(r['sqlite_baseline'])} | {fmt(r['memory_reference'])} | "
                     f"{fmt(r['ladybug_native'])} | {owner} | {fmt(r['native_vs_sqlite'])} | {fmt(r['owner_vs_sqlite'])} |")
    lines += ["", *[f"- {n}" for n in result["notes"]], ""]
    a.md.write_text("\n".join(lines))
    if problems:
        print("fixture parity FAILED:\n  " + "\n  ".join(problems), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
