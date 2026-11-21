#!/usr/bin/env -S uv run --script
# Copyright (c) 2026 James Dixson. MIT.
"""Verify the companion tutorial using only fresh disposable stores."""
import json
import os
import subprocess
import tempfile
from pathlib import Path

PIM = os.environ.get("PIM", "pim")
root = Path(tempfile.mkdtemp(prefix="pim-tutorial-verify-", dir="/tmp"))
runtime = Path(tempfile.mkdtemp(prefix="pt-", dir="/tmp"))
os.environ["PIM_OWNER_RUNTIME_DIR"] = str(runtime)
os.environ["PIM_OWNER_STATE_DIR"] = str(root / "owner-state")
store = f"ladybug:{root / 'store'}"
records = []


def call(*args, uri=None, actor="author", error=None):
    cmd = [PIM, "--json", "--store", uri or store, *args]
    p = subprocess.run(cmd, cwd=root, env={**os.environ, "PIM_ACTOR": actor},
                       text=True, capture_output=True, timeout=60)
    try:
        out = json.loads(p.stdout)
    except json.JSONDecodeError as exc:
        raise RuntimeError(f"Invalid CLI JSON; exit={p.returncode}; stderr={p.stderr}") from exc
    records.append({"args": list(args), "store": uri or store, "actor": actor,
                    "exit": p.returncode, "response": out, "stderr": p.stderr})
    if error:
        assert not out["ok"] and out["error"]["code"] == error, out
    else:
        assert p.returncode == 0 and out["ok"], out
    return out.get("data", out.get("error"))


def nid(data):
    # Exercise precisely the jq expression used in the tutorial.
    p = subprocess.run(["jq", "-er", ".data.node.id"],
                       input=json.dumps({"data": data}), text=True,
                       capture_output=True, timeout=60, check=True)
    return p.stdout.strip()


def ready():
    data = call("ready", "--explain")
    return {n["id"] for n in data["ready"]}


try:
    call("status")
    call("init", "--app", "issue")
    call("prime")
    epic = nid(call("create", "Publish tutorial", "--kind", "epic"))
    draft = nid(call("create", "Write draft", "--parent", epic, "--priority", "p1"))
    release = nid(call("create", "Publish draft", "--parent", epic, "--needs", draft))
    gate = nid(call("node", "create", "--kind", "gate", "--prop-str", "title=Approve publication",
                    "--prop", 'gate={"composition":{"mode":"all"},"conditions":[{"id":"review","kind":"human","approver":"reviewer"}]}'))
    call("edge", "add", gate, epic, "--type", "parent-child")
    call("edge", "add", release, gate, "--type", "blocks")
    call("edge", "list", release)
    assert draft in ready() and release not in ready()
    call("node", "update", epic, "--status", "blocked")
    # A parent's explicit status is not an inherited dependency blocker.
    assert draft in ready()
    call("node", "update", epic, "--status", "open")
    data = call("ready")
    chosen = subprocess.run(["jq", "-er", '[.data.ready[] | select(.kind == "task")][0].id // empty'],
                            input=json.dumps({"data": data}), text=True, capture_output=True,
                            timeout=60, check=True).stdout.strip()
    assert chosen == draft
    call("claim", chosen)
    call("claim", chosen, actor="someone-else", error="conflict")
    assert draft not in ready()
    call("close", draft, "--reason", "Draft complete")
    assert release not in ready()
    assert not call("gate", gate)["satisfied"]
    call("resolve", gate, "--condition", "review", "--by", "reviewer")
    assert call("gate", gate)["satisfied"]
    assert release in ready()
    call("claim", release)
    call("close", release, "--reason", "Published")
    call("reopen", release)
    assert release in ready()
    call("node", "update", release, "--status", "deferred")
    assert release not in ready()
    call("node", "update", release, "--status", "in_progress", error="appspec_violation")
    call("node", "update", release, "--status", "open")
    call("node", "update", release, "--status", "blocked")
    assert release not in ready()
    call("node", "update", release, "--status", "open")
    call("close", release)
    call("close", epic)
    assert call("node", "show", release)["node"]["status"] == "closed"
    # Explicit git backend, in a fresh repository separate from the source checkout.
    gitdir = root / "git-store"
    subprocess.run(["git", "init", "-q", str(gitdir)], check=True, timeout=60)
    gituri = f"git:{gitdir}"
    call("init", "--app", "issue", uri=gituri)
    gitnode = nid(call("create", "Git-backed task", uri=gituri))
    assert call("node", "show", gitnode, uri=gituri)["node"]["id"] == gitnode
    # Memory exists only for one process; a second CLI call cannot see its binding.
    call("init", "--app", "issue", uri="ladybug-memory:")
    call("create", "Lost between processes", uri="ladybug-memory:", error="invalid_args")
    print(f"PASS: {len(records)} CLI calls, including expected errors")
finally:
    try:
        result = call("owner", "stop", "--store-dir", str(root / "store"), "--wait-ms", "5000")
        print("Probe owner stop:", json.dumps(result))
    finally:
        (root / "results.json").write_text(json.dumps(records, indent=2) + "\n")
        print(f"Evidence retained: {root / 'results.json'}")
        print(f"Private runtime: {runtime}; private state: {root / 'owner-state'}")
