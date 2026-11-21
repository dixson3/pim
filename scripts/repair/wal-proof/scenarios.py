#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.12"
# ///
"""Named proof scenarios for the wal-amendment prototype (diagnostic, disposable).

    scenarios.py SCENARIO WORKDIR [--deadline-s N]

Runs the `walproof` prototype binary (pinned pim-ladybug / lbug 0.22.3) on
disposable stores under WORKDIR and prints one JSON object:
{scenario, checks: [{name, pass, detail}], observations, pass}. Exit 0 only if
every check passes. Every byte removed from a disposable copy is recorded.

Author: James Dixson. MIT.
"""

from __future__ import annotations

import hashlib
import json
import os
import random
import shutil
import signal
import struct
import subprocess
import sys
import tarfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import walscan  # noqa: E402

BIN = HERE / "proto/target/release/walproof"
REPO = HERE.parents[2]
FIXTURES = REPO / ".repair-evidence/wal-amendment/fixtures"

class HarnessError(Exception):
    """A harness I/O failure; main() reports it as a failed check."""


def rm(d: Path) -> None:
    try:
        shutil.rmtree(d)
    except FileNotFoundError:
        pass
    except OSError as x:
        raise HarnessError(f"cannot remove {d}: {x}") from x


def jread(p: Path):
    try:
        return json.loads(p.read_text())
    except (OSError, ValueError) as x:
        raise HarnessError(f"cannot read JSON {p}: {x}") from x


def jloads(b: bytes | str):
    try:
        return json.loads(b)
    except ValueError as x:
        raise HarnessError(f"invalid JSON: {x}") from x


def copyf(a: Path, b: Path) -> None:
    try:
        shutil.copy(a, b)
    except OSError as x:
        raise HarnessError(f"cannot copy {a}: {x}") from x


def append_json(p: Path, v: dict) -> None:
    try:
        with open(p, "a") as f:
            f.write(json.dumps(v) + "\n")
    except OSError as x:
        raise HarnessError(f"cannot append {p}: {x}") from x


CHECKS: list[dict] = []
OBS: dict = {}


def check(name: str, ok: object, detail=None) -> bool:
    CHECKS.append({"name": name, "pass": bool(ok), "detail": detail})
    return bool(ok)


def wp(*args, env=None, timeout=100) -> tuple[int, dict, subprocess.CompletedProcess]:
    """Run the prototype; the JSON result is {} when absent (fails every dependent check)."""
    e = dict(os.environ)
    e.pop("WALPROOF_FAULT", None)
    if env:
        e.update(env)
    p = subprocess.run([str(BIN), *map(str, args)], capture_output=True, text=True, env=e, timeout=timeout)
    js: dict = {}
    for line in reversed(p.stdout.strip().splitlines()):
        try:
            v = json.loads(line)
        except json.JSONDecodeError:
            continue
        if isinstance(v, dict):
            js = v
            break
    return p.returncode, js, p


def summary_line(p) -> dict | None:
    for line in p.stdout.splitlines():
        if line.startswith('{"ack_ms"') or '"ops":' in line:
            try:
                return json.loads(line)
            except json.JSONDecodeError:
                pass
    return None


def sha(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def tree(d: Path) -> dict:
    return {str(p.relative_to(d)): sha(p) for p in sorted(d.rglob("*")) if p.is_file()}


def cp(src: Path, dst: Path) -> Path:
    if dst.exists():
        rm(dst)
    shutil.copytree(src, dst)
    return dst


def wal(root: Path) -> Path:
    return root / "store/graph.lbug.wal"


def truncate(path: Path, at: int) -> dict:
    data = path.read_bytes()
    disc = data[at:]
    path.write_bytes(data[:at])
    return {"file": path.name, "offset": at, "bytes": len(disc), "sha256": hashlib.sha256(disc).hexdigest()}


def witness_seq(root: Path):
    try:
        v = json.loads((root / "witness/witness.json").read_text())
        c = v.pop("check")
        ok = hashlib.sha256(json.dumps(v, separators=(",", ":"), sort_keys=False).encode()).hexdigest() == c
        return v["seq"], v["generation"], ok
    except (OSError, ValueError, KeyError):
        return None, None, False


def acks(root: Path) -> list[dict]:
    p = root / "acks.jsonl"
    if not p.exists():
        return []
    try:
        return [json.loads(x) for x in p.read_text().splitlines()]
    except (OSError, ValueError) as x:
        raise HarnessError(f"cannot read {p}: {x}") from x


def fix_checksum(data: bytearray, off: int, end: int) -> None:
    ln = end - off - 16
    struct.pack_into("<Q", data, off + 8 + ln, walscan.checksum(bytes(data[off:off + 8 + ln])))


def make(w: Path, name: str, *run_args, fault=None, legacy=False):
    root = w / name
    if root.exists():
        rm(root)
    c, js, _ = wp("create-legacy" if legacy else "create", root)
    assert c == 0, js
    rc, js, p = wp("run", root, *run_args, env={"WALPROOF_FAULT": fault} if fault else None)
    return root, rc, p


def cross_check(path: Path) -> tuple[str, str]:
    py = walscan.scan(path.read_bytes())["decision"]
    _, rs, _ = wp("scan", path)
    return py, str(rs.get("decision"))


# ---------------------------------------------------------------- scenarios


def s01(w: Path):
    base, rc, _ = make(w, "base", "--ops", "6", "--nodes", "40", fault="after-native@5")
    check("base killed after native commit 6 before witness", rc == -9, rc)
    data = wal(base).read_bytes()
    ends = walscan.commit_ends(data)
    check("base WAL holds 6 complete commits", len(ends) - 1 == 6, len(ends) - 1)
    b5, b6 = ends[5], ends[6]
    cut = next((k for k in range(4096, b6, 4096) if k > b5), (b5 + b6) // 2)
    a = cp(base, w / "A")
    c, ra, _ = wp("recover", a)
    check("complete unwitnessed commit retained and witness reconciled",
          ra.get("decision") == "admitted-reconciled" and ra.get("unwitnessed_commits_retained") == 1, ra.get("decision"))
    witness_k = (a / "witness/witness.json").read_bytes()
    x = cp(base, w / "X")
    y = cp(base, w / "Y")
    dx = truncate(wal(x), cut)
    truncate(wal(y), cut)  # identical cut; recorded once via dx
    (y / "witness/witness.json").write_bytes(witness_k)
    sk = witness_seq(y)
    append_json(y / "acks.jsonl", {"op": 5, "seq": sk[0], "chain": jloads(witness_k)["chain"], "synthetic": "acked in history Y"})
    check("histories X and Y have identical database and WAL bytes",
          tree(x / "store") == tree(y / "store"), {"cut": cut, "discarded": dx})
    _, gx, _ = wp("recover-diagnostic", x)
    _, gy, _ = wp("recover-diagnostic", y)
    check("verify() passes for both candidate histories (cannot distinguish)",
          gx["candidate_verify"]["mismatched"] == 0 and gy["candidate_verify"]["mismatched"] == 0,
          [gx["candidate_verify"], gy["candidate_verify"]])
    check("witness distinguishes: X covered, Y witnessed-history-missing",
          gx["witness_check"] == "covered" and gy["witness_check"] == "witnessed-history-missing",
          [gx["witness_check"], gy["witness_check"]])
    c, rx, _ = wp("recover", x)
    check("X (unacknowledged interrupted append) recovers with exact discard",
          rx.get("decision") == "recovered-published" and rx["discarded"]["bytes"] == cut - b5, rx.get("discarded"))
    _, ax, _ = wp("audit", x)
    check("X audit: no acknowledged history lost, witness consistent", ax.get("ok") is True, ax.get("acked_history_lost"))
    yb = tree(y / "store")
    c, ry, _ = wp("recover", y)
    check("Y (acknowledged append later truncated) refused, bytes unchanged",
          c == 3 and ry.get("store_unchanged") is True and tree(y / "store") == yb, ry.get("reason"))
    OBS["discarded"] = [dx]


def s02(w: Path):
    base, rc, _ = make(w, "base", "--ops", "6", "--end-kill")
    data = wal(base).read_bytes()
    ends = walscan.commit_ends(data)
    check("base WAL: 6 witnessed complete commits, killed", rc == -9 and len(ends) == 7, len(ends) - 1)
    ctl = cp(base, w / "ctl")
    _, r, _ = wp("recover", ctl)
    check("untouched control admitted unchanged", r.get("decision") == "admitted-unchanged", r.get("decision"))
    disc = []
    for name, at in (("boundary5", ends[5]), ("header-only", ends[0])):
        t = cp(base, w / name)
        disc.append(truncate(wal(t), at))
        _, g, _ = wp("recover-diagnostic", t)
        check(f"{name}: strict replay and verify() accept the truncated store",
              g.get("candidate_verify", {}).get("mismatched") == 0 and walscan.scan(wal(t).read_bytes())["decision"] == "clean", g.get("candidate_verify"))
        before = tree(t / "store")
        c, r, _ = wp("recover", t)
        check(f"{name}: clean-boundary loss of witnessed commits refused unchanged",
              c == 3 and r.get("reason") == "witnessed-history-missing" and tree(t / "store") == before, r.get("reason"))
    t = cp(base, w / "nowal")
    disc.append({"file": "graph.lbug.wal", "offset": 0, "bytes": wal(t).stat().st_size, "sha256": sha(wal(t)), "removed": True})
    wal(t).unlink()
    before = tree(t / "store")
    c, r, _ = wp("recover", t)
    check("WAL deleted: refused unchanged", c == 3 and tree(t / "store") == before, r.get("reason"))
    OBS["discarded"] = disc


def s03(w: Path):
    base, rc, _ = make(w, "base", "--ops", "5", "--nodes", "120", fault="after-native@4")
    data = wal(base).read_bytes()
    ends = walscan.commit_ends(data)
    b4, b5 = ends[4], ends[5]
    check("last transaction spans several 4 KiB pages", rc == -9 and len(ends) == 6 and b5 - b4 > 3 * 4096, [b4, b5])
    cuts = [k for k in range(4096, b5, 4096) if k > b4][:9] + [b4 + 1, b5 - 1, b5]
    disc = []
    for cut in cuts:
        t = cp(base, w / f"cut{cut}")
        d = truncate(wal(t), cut) if cut < len(data) else None
        py, rs = cross_check(wal(t))
        _, r, _ = wp("recover", t)
        _, a, _ = wp("audit", t)
        if cut == b5:
            check(f"cut {cut} (whole txn): complete unwitnessed commit retained",
                  r.get("decision") == "admitted-reconciled" and a.get("max_seq") == 5 and a.get("ok"), r.get("decision"))
        else:
            check(f"cut {cut}: torn tail removed ({cut - b4} bytes), witnessed history kept",
                  r.get("decision") == "recovered-published" and r["discarded"]["bytes"] == cut - b4
                  and a.get("max_seq") == 4 and a.get("ok") is True and py == rs == "torn-tail",
                  {"py": py, "rs": rs, "decision": r.get("decision"), "discarded": r.get("discarded")})
            disc.append(d)
    recs = [x for x in walscan.records(data) if x[0] >= b4]
    mid = recs[len(recs) // 2]
    t = cp(base, w / "damaged")
    buf = bytearray(wal(t).read_bytes())
    buf[mid[0] + 12] ^= 0xFF
    wal(t).write_bytes(bytes(buf))
    before = tree(t / "store")
    c, r, _ = wp("recover", t)
    check("complete record inside last txn damaged: refused unchanged (could be committed)",
          c == 3 and "checksum" in str(r.get("reason")) and tree(t / "store") == before, r.get("reason"))
    OBS["discarded"] = disc
    OBS["txn_bytes"] = [b4, b5]


def s04(w: Path):
    base, rc, _ = make(w, "base", "--ops", "8", "--nodes", "8", "--end-kill")
    data = wal(base).read_bytes()
    recs = walscan.records(data)
    ends = walscan.commit_ends(data)
    check("base: 8 complete commits", len(ends) == 9, len(ends) - 1)
    t2 = [r for r in recs if ends[2] <= r[0] < ends[3] and r[2] != 2]
    last = [r for r in recs if ends[7] <= r[0] < ends[8] and r[2] not in (1, 2)]

    def case(name, mut, expect):
        t = cp(base, w / name)
        buf = bytearray(wal(t).read_bytes())
        mut(buf)
        wal(t).write_bytes(bytes(buf))
        py, rs = cross_check(wal(t))
        before = tree(t / "store")
        c, r, _ = wp("recover", t)
        check(f"{name}: refused ({expect}), unchanged; py/rust classifiers agree",
              c == 3 and expect in str(r.get("reason")) + str(r.get("active_wal", {}).get("decision")) and tree(t / "store") == before and py == rs,
              {"py": py, "rs": rs, "reason": r.get("reason")})

    case("earlier-corruption-later-commits", lambda b: b.__setitem__(t2[1][0] + 10, b[t2[1][0] + 10] ^ 1), "checksum")

    def unknown(b):
        o, e_, _ = last[0]
        b[o + 8] = 77
        fix_checksum(b, o, e_)
    case("unknown-record-type", unknown, "type")
    case("malformed-length", lambda b: struct.pack_into("<Q", b, last[0][0], 1 << 40), "length")
    case("damaged-header", lambda b: b.__setitem__(3, b[3] ^ 0x5A), "header")
    case("zero-fill-tail", lambda b: b.extend(bytes(4096)), "zero-fill")
    rnd = random.Random(7)
    case("garbage-tail", lambda b: b.extend(bytes(rnd.randrange(1, 256) for _ in range(4096))), "refuse")


def s05(w: Path):
    base, rc, _ = make(w, "base", "--ops", "6", "--nodes", "20", "--end-kill")
    ends = walscan.commit_ends(wal(base).read_bytes())
    f1 = cp(base, w / "frozen-clean")
    wal(f1).rename(f1 / "store/graph.lbug.wal.checkpoint")
    before = tree(f1 / "store")
    c, r, _ = wp("recover", f1)
    _, a, _ = wp("audit", f1) if c == 0 else (None, {}, None)
    OBS["frozen_clean"] = {"decision": r.get("decision"), "reason": r.get("reason")}
    check("crash-after-rotate (frozen WAL only): recovered with history, or refused unchanged",
          (c == 0 and a.get("ok") and a.get("max_seq") == 6) or (c == 3 and tree(f1 / "store") == before), r.get("decision"))
    f2 = cp(base, w / "frozen-torn")
    wal(f2).rename(f2 / "store/graph.lbug.wal.checkpoint")
    d = truncate(f2 / "store/graph.lbug.wal.checkpoint", (ends[5] + ends[6]) // 2)
    before = tree(f2 / "store")
    c, r, _ = wp("recover", f2)
    check("torn frozen WAL refused unchanged", c == 3 and tree(f2 / "store") == before, r.get("reason"))
    f3 = cp(base, w / "torn-plus-shadow")
    d3 = truncate(wal(f3), (ends[5] + ends[6]) // 2)
    (f3 / "store/graph.lbug.shadow").write_bytes(bytes(4096))
    before = tree(f3 / "store")
    c, r, _ = wp("recover", f3)
    check("torn active WAL with shadow artifact refused unchanged",
          c == 3 and "unsupported" in str(r.get("reason")) and tree(f3 / "store") == before, r.get("reason"))
    f4 = cp(base, w / "clean-plus-garbage-shadow")
    (f4 / "store/graph.lbug.shadow").write_bytes(random.Random(3).randbytes(4096))
    before = tree(f4 / "store")
    c, r, _ = wp("recover", f4)
    _, a, _ = wp("audit", f4) if c == 0 else (None, {}, None)
    OBS["garbage_shadow"] = {"decision": r.get("decision"), "reason": r.get("reason")}
    check("garbage shadow: refused unchanged or recovered with full witnessed history",
          (c == 3 and tree(f4 / "store") == before) or (c == 0 and a.get("ok") and a.get("max_seq") == 6), r.get("decision"))
    OBS["discarded"] = [d, d3]


POINTS = ["before-native", "after-native", "witness-tmp-written", "witness-tmp-synced",
          "witness-renamed", "witness-dirsynced", "before-ack", "after-ack"]


def s06(w: Path):
    table = {}
    for p in POINTS:
        root, rc, _ = make(w, p, "--ops", "5", fault=f"{p}@3")
        ws, _, wok = witness_seq(root)
        na = len(acks(root))
        c, r, _ = wp("recover", root)
        _, a, _ = wp("audit", root)
        native = a.get("max_seq")
        table[p] = {"killed": rc == -9, "witness_seq_before": ws, "witness_intact": wok, "acks": na,
                    "native_max_seq": native, "recover": r.get("decision"),
                    "unacked": a.get("unacked_intents"), "audit_ok": a.get("ok")}
        check(f"{p}: ack <= witness <= native, no acknowledged loss, old witness intact",
              rc == -9 and wok and isinstance(native, int) and na <= (ws or 0) <= native and a.get("ok") is True
              and c == 0, table[p])
    exp = {"before-native": 3, "after-native": 3, "witness-tmp-written": 3, "witness-tmp-synced": 3,
           "witness-renamed": 4, "witness-dirsynced": 4, "before-ack": 4, "after-ack": 4}
    check("witness advances exactly at the atomic rename",
          all(table[p]["witness_seq_before"] == exp[p] for p in POINTS), {p: table[p]["witness_seq_before"] for p in POINTS})
    check("ack only after witness publication", all(table[p]["acks"] == (4 if p == "after-ack" else 3) for p in POINTS),
          {p: table[p]["acks"] for p in POINTS})
    check("complete commit beyond the floor retained in every post-commit state",
          all(table[p]["native_max_seq"] == (3 if p == "before-native" else 4) for p in POINTS))
    OBS["fault_table"] = table
    root = w / "unknown"
    wp("create", root)
    rc, js, p = wp("run", root, "--ops", "6", "--native-unknown-at", "3")
    s = summary_line(p) or {}
    check("native unknown outcome: op returns unknown, later writes blocked",
          s.get("outcomes", {}).get("unknown") == 1 and s.get("outcomes", {}).get("refused") == 2, s.get("outcomes"))
    rc2, js2, _ = wp("run", root, "--start", "10", "--ops", "1")
    check("new writer refuses until reconciliation", rc2 == 1 and "reconciliation required" in str(js2), js2)
    c, r, _ = wp("recover", root)
    rc3, _, p3 = wp("run", root, "--start", "20", "--ops", "2")
    _, a, _ = wp("audit", root)
    check("after reconciliation: unknown commit retained, writes resume, audit ok",
          r.get("decision") == "admitted-reconciled" and rc3 == 0 and a.get("ok") and a.get("max_seq") == 6,
          {"recover": r.get("decision"), "max_seq": a.get("max_seq")})


def s07(w: Path):
    base, rc, _ = make(w, "base", "--ops", "4", "--end-kill")
    other, _, _ = make(w, "other", "--ops", "1")

    def refused(name, mut, why):
        t = cp(base, w / name)
        mut(t)
        before = tree(t / "store")
        c, r, _ = wp("recover", t)
        check(f"{name}: refused unchanged ({why})", c == 3 and tree(t / "store") == before and why in str(r.get("reason")), r.get("reason"))

    refused("missing-witness", lambda t: (t / "witness/witness.json").unlink(), "missing")

    def corrupt(t):
        p = t / "witness/witness.json"
        v = jread(p)
        v["chain"] = ("0" if v["chain"][0] != "0" else "1") + v["chain"][1:]
        p.write_text(json.dumps(v))
    refused("corrupt-witness", corrupt, "self-check")
    refused("wrong-store-witness", lambda t: copyf(other / "witness/witness.json", t / "witness/witness.json"), "belongs to store")
    refused("malformed-features", lambda t: (t / "witness/features.json").write_text("{"), "malformed features")
    refused("wrong-features", lambda t: copyf(other / "witness/features.json", t / "witness/features.json"), "does not match")
    refused("truncated-witness-file", lambda t: (t / "witness/witness.json").write_bytes((t / "witness/witness.json").read_bytes()[:40]), "malformed")
    t = cp(base, w / "stale-tmp")
    (t / "witness/witness.json.tmp").write_bytes(b"\x00garbage")
    c, r, _ = wp("recover", t)
    check("leftover partial witness.tmp ignored (old intact witness governs)",
          c == 0 and r.get("stale_tmp_witness") is True and r.get("decision") == "admitted-unchanged", r.get("decision"))
    s2, _, _ = make(w, "stale", "--ops", "2")
    saved = (s2 / "witness/witness.json").read_bytes()
    wp("run", s2, "--start", "2", "--ops", "2", "--end-kill")
    t = cp(s2, w / "stale-valid")
    (t / "witness/witness.json").write_bytes(saved)
    c, r, _ = wp("recover", t)
    _, a, _ = wp("audit", t)
    check("stale-but-valid witness with intact longer history: admitted, history retained (not detectable, harmless)",
          r.get("decision") == "admitted-reconciled" and a.get("ok") and a.get("max_seq") == 4, r.get("decision"))
    t = cp(s2, w / "coordinated-rollback")
    (t / "witness/witness.json").write_bytes(saved)
    disc = truncate(wal(t), 25)
    c, r, _ = wp("recover", t)
    _, a, _ = wp("audit", t)
    OBS["coordinated_rollback"] = {"recover": r.get("decision"), "audit_lost": len(a.get("acked_history_lost", []))}
    check("coordinated data+witness rollback is NOT detected by the witness (documented exclusion); only the independent ack ledger shows it",
          r.get("decision") in ("recovered-published", "admitted-unchanged") and len(a.get("acked_history_lost", [])) >= 2, OBS["coordinated_rollback"])
    OBS["discarded"] = [disc]


def s08(w: Path):
    root, rc, _ = make(w, "keyed", "--ops", "5", fault="after-native@3")
    rid = "req-r1-op3"
    c, r, _ = wp("retry", root, rid, 4)
    check("exact keyed retry before reconciliation does not succeed", r.get("outcome") == "reconcile-required", r)
    c, r, _ = wp("recover", root)
    c, r1, _ = wp("retry", root, rid, 4)
    check("exact keyed retry after reconciliation replays stored receipt", r1.get("outcome") == "replayed" and r1.get("commit_seq") == 4, r1)
    c, r2, _ = wp("retry", root, rid, 5)
    check("payload collision on same request id is a conflict", r2.get("outcome") == "conflict", r2)
    c, r3, _ = wp("retry", root, "req-new", 2)
    _, a, _ = wp("audit", root)
    check("no duplicate effects: one commit per keyed command", r3.get("outcome") == "executed" and a.get("max_seq") == 5 and a.get("ok"),
          {"max_seq": a.get("max_seq"), "ok": a.get("ok")})
    u, rc, _ = make(w, "unkeyed", "--ops", "8", fault="before-ack@6")
    wp("recover", u)
    _, a, _ = wp("audit", u)
    check("unkeyed lost response reported as committed-unacknowledged (explicit reconciliation)",
          6 in (a.get("unacked_intents") or {}).get("committed-unacknowledged", []), a.get("unacked_intents"))
    wp("run", u, "--start", "7", "--ops", "1")
    _, a2, _ = wp("audit", u)
    check("unkeyed command never silently replayed", a2.get("max_seq") == 8 and a2.get("ok"), a2.get("max_seq"))
    n, rc, p = make(w, "noevent", "--ops", "10")
    _, a, _ = wp("audit", n)
    ak = acks(n)
    check("no-event command without request makes no native commit or witness change; keyed no-event is witnessed",
          a.get("max_seq") == 9 and ak[9]["new_commit"] is False and ak[8]["new_commit"] is True and a.get("ok"),
          {"max_seq": a.get("max_seq")})
    wp("run", n, "--start", "10", "--ops", "10")
    _, a, _ = wp("audit", n)
    check("maintenance (rebuild) commit covered by the witness", a.get("max_seq") == 19 and a.get("ok"), a.get("max_seq"))


def s09(w: Path):
    root, rc, p = make(w, "conc", "--ops", "60", "--threads", "4", "--end-kill")
    s = summary_line(p) or {}
    c, r, _ = wp("recover", root)
    _, a, _ = wp("audit", root)
    ak = [x for x in acks(root) if x.get("new_commit")]
    seqs = [x["seq"] for x in ak]
    gens = [x["generation"] for x in ak]
    check("4 concurrent writer threads: all ops acknowledged, witness = native max",
          s.get("outcomes", {}).get("ok") == 60 and a.get("ok") and a.get("unwitnessed_commits") == 0, s.get("outcomes"))
    check("acknowledged witness seq/generation strictly increasing (no regression)",
          seqs == sorted(set(seqs)) and gens == sorted(set(gens)), len(seqs))
    root2, _, _ = make(w, "excl", "--ops", "1")
    proc = subprocess.Popen([str(BIN), "run", str(root2), "--start", "100", "--ops", "100000", "--nodes", "5"],
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
    time.sleep(1.5)
    c2, js, _ = wp("run", root2, "--start", "900000", "--ops", "1")
    check("second process writer refused while owner holds the store", c2 != 0 and proc.poll() is None, js)
    os.killpg(proc.pid, signal.SIGKILL)
    proc.wait()
    c, r, _ = wp("recover", root2)
    _, a, _ = wp("audit", root2)
    check("after SIGKILL of the running owner: recovery + audit ok", c == 0 and a.get("ok"), r.get("decision"))
    OBS["sigkill_recover"] = r.get("decision")


def s10(w: Path):
    base, rc, _ = make(w, "legacy", "--ops", "6", "--nodes", "20", "--no-witness", "--end-kill", legacy=True)
    ends = walscan.commit_ends(wal(base).read_bytes())
    t = cp(base, w / "legacy-torn")
    d = truncate(wal(t), (ends[5] + ends[6]) // 2)
    before = tree(t / "store")
    c, r, _ = wp("recover", t)
    check("legacy torn store: strict refusal, bytes unchanged, no witness manufactured",
          c == 3 and r.get("store_unchanged") and tree(t / "store") == before and r.get("witness_created") is False, r.get("reason"))
    t = cp(base, w / "legacy-clean")
    c, r, _ = wp("recover", t)
    check("legacy clean store keeps existing strict admission; no witness created",
          r.get("decision") == "admitted-legacy" and r.get("witness_created") is False, r.get("decision"))
    man = jread(FIXTURES / "refused-stores-manifest.json")
    x = w / "fixtures"
    if x.exists():
        rm(x)
    x.mkdir()
    with tarfile.open(FIXTURES / "refused-stores.tar.gz") as tf:
        tf.extractall(x, filter="data")
    for name in ("refused-91357-r3", "refused-91451-r1", "refused-91508-r3"):
        root = x / name
        (root / "store").mkdir()
        for f in ("graph.lbug", "graph.lbug.wal", "pim-store.json"):
            (root / f).rename(root / "store" / f)
        c, r, _ = wp("recover", root)
        same = all(sha(root / "store" / f) == man["members"][f"{name}/{f}"]["sha256"] for f in ("graph.lbug", "graph.lbug.wal", "pim-store.json"))
        check(f"archived fixture {name} (legacy): refused, bytes equal manifest", c == 3 and same and r.get("witness_created") is False, r.get("reason"))
    OBS["discarded"] = [d]


PUB = ["pub-intent-written", "pub-new-written", "pub-wal-removed", "pub-renamed", "pub-witness-published", "pub-intent-cleared"]


def s11(w: Path):
    base, rc, _ = make(w, "base", "--ops", "5", "--nodes", "30", fault="after-native@4")
    ends = walscan.commit_ends(wal(base).read_bytes())
    d = truncate(wal(base), (ends[4] + ends[5]) // 2)
    res = {}
    for p in PUB:
        t = cp(base, w / p)
        c1, _, _ = wp("recover", t, env={"WALPROOF_FAULT": p})
        c2, r, _ = wp("recover", t)
        _, a, _ = wp("audit", t)
        retained = sorted(x.name for x in (t / "recovery").glob("source-g*"))
        res[p] = {"killed": c1 == -9, "second": r.get("decision"), "roll_forward": r.get("roll_forward"),
                  "max_seq": a.get("max_seq"), "audit_ok": a.get("ok"), "retained": retained}
        check(f"{p}: interrupted publication completes to verified new generation",
              c1 == -9 and c2 == 0 and a.get("ok") and a.get("max_seq") == 4 and retained and
              not (t / "recovery/intent.json").exists() and not (t / "store/graph.lbug.recovery-new").exists(), res[p])
        src = t / "recovery" / retained[0] if retained else None
        check(f"{p}: retained source image is byte-identical to the pre-recovery store",
              src is not None and tree(src) == tree(base / "store"))
    t = cp(base, w / "retention")
    for g in ("source-g90", "source-g91"):
        (t / "recovery" / g).mkdir(parents=True)
    before = tree(t / "store")
    c, r, _ = wp("recover", t)
    check("retention limit reached: refused unchanged pending explicit disposition",
          c == 3 and "retained" in str(r.get("reason")) and tree(t / "store") == before, r.get("reason"))
    OBS["publication"] = res
    OBS["discarded"] = [d]


def s12(w: Path):
    a, rc, p = make(w, "witnessed", "--ops", "200")
    sa = summary_line(p)
    b, rc, p = make(w, "unwitnessed", "--ops", "200", "--no-witness", legacy=True)
    sb = summary_line(p)
    # op 147 is an unkeyed event command (class 7); 148 commits total.
    r_, rc, _ = make(w, "recov", "--ops", "148", "--nodes", "10", fault="after-native@147")
    ends = walscan.commit_ends(wal(r_).read_bytes())
    d = truncate(wal(r_), (ends[-2] + ends[-1]) // 2)
    src_bytes = sum(x.stat().st_size for x in (r_ / "store").rglob("*") if x.is_file())
    c, r, _ = wp("recover", r_)
    m = r.get("metrics", {})
    OBS["witnessed"] = sa
    OBS["unwitnessed"] = sb
    OBS["recovery"] = {**m, "source_store_bytes": src_bytes,
                       "peak_temp_disk_bytes_upper_bound": 2 * src_bytes, "decision": r.get("decision")}
    check("witnessed and unwitnessed 200-op runs completed", bool(sa and sb and sa["ack_ms"]["n"] == 200 and sb["ack_ms"]["n"] == 200))
    check("recovery of a ~140-commit torn store published and measured", r.get("decision") == "recovered-published" and m.get("recovery_completion_ms", 0) > 0, r.get("decision"))
    OBS["discarded"] = [d]


def campaign(w: Path, deadline_s: float):
    rnd = random.Random(20261120)
    t_end = time.monotonic() + deadline_s
    tally: dict = {}
    failures = []
    it = 0
    discarded_total = 0
    while time.monotonic() < t_end:
        it += 1
        root = w / f"it{it}"
        if root.exists():
            rm(root)
        wp("create", root)
        gens = 1 + (it % 3)
        start = 0
        for g in range(gens):
            nodes = rnd.choice([1, 5, 20, 60, 120])
            proc = subprocess.Popen([str(BIN), "run", str(root), "--ops", "1000000", "--start", str(start), "--nodes", str(nodes),
                                     "--run", f"g{g}"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
            time.sleep(rnd.uniform(0.15, 1.2))
            os.killpg(proc.pid, signal.SIGKILL)
            proc.wait()
            start += 1_000_000
            c, r, _ = wp("recover", root)
            dec = r.get("decision") if r else "error"
            ad = (r or {}).get("active_wal", {}).get("decision", "none")
            key = f"{dec}|{ad}"
            tally[key] = tally.get(key, 0) + 1
            if r and r.get("discarded"):
                discarded_total += r["discarded"]["bytes"]
            _, a, _ = wp("audit", root)
            if c != 0 or not a or not a.get("ok"):
                failures.append({"iteration": it, "generation": g, "recover": r, "audit": a})
            if time.monotonic() >= t_end:
                break
        rm(root)
    OBS["campaign"] = {"iterations": it, "tally": tally, "failures": failures[:5], "failure_count": len(failures),
                       "discarded_bytes_total": discarded_total}
    check("campaign: no acknowledged-history loss, no refusal, witness consistent after every SIGKILL",
          not failures and it > 0, {"iterations": it, "failures": len(failures)})
    check("campaign exercised torn-tail recovery at least once",
          any("torn-tail" in k for k in tally), tally)


RUN = {"S01-indistinguishable-history": s01, "S02-clean-boundary-loss": s02, "S03-4k-boundary-truncation": s03,
       "S04-damage-and-unknown-format": s04, "S05-checkpoint-shadow-variants": s05, "S06-ack-ordering-fault-points": s06,
       "S07-witness-admission-states": s07, "S08-retry-collision-unkeyed": s08, "S09-concurrent-writers": s09,
       "S10-legacy-refusal-unchanged": s10, "S11-publication-interruption": s11, "S12-overhead-measurement": s12}


def main() -> int:
    name, work = sys.argv[1], Path(sys.argv[2])
    deadline = float(sys.argv[sys.argv.index("--deadline-s") + 1]) if "--deadline-s" in sys.argv else 600
    if work.exists():
        rm(work)
    work.mkdir(parents=True)
    t0 = time.monotonic()
    err = None
    try:
        if name == "C01-integrated-sigkill-campaign":
            campaign(work, deadline)
        else:
            RUN[name](work)
    except Exception as x:  # a crashed scenario is a failed scenario, reported
        import traceback
        err = traceback.format_exc()[-2000:]
        check("scenario completed without harness exception", False, str(x))
    ok = bool(CHECKS) and all(c["pass"] for c in CHECKS)
    print(json.dumps({"scenario": name, "binary_sha256": sha(BIN), "elapsed_s": round(time.monotonic() - t0, 2),
                      "checks": CHECKS, "observations": OBS, "error": err, "pass": ok}, default=str))
    rm(work)
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
