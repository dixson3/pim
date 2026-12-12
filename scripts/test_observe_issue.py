# /// script
# dependencies = ["pydantic>=2"]
# ///
"""Exercise the terminal viewer against disposable EDN stores. Outputs a JSON trace.

Author: James Dixson (dixson3). License: MIT.
"""

import fcntl
import hashlib
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from observe_issue import ROOT, Pim, PimError, Viewer, acpx_status, project


def exercise(tmp):
    store = tmp / "live.edn"
    uri = "edn:" + str(store)
    work = Pim(uri, "work", actor="lead", cwd=tmp, create=True)
    work.init(str(tmp), "issue")
    definition = (
        (ROOT / "docs/tutorial/review-rounds.edn")
        .read_text()
        .replace(
            ':title "Review the revision"',
            ':title "Review the revision" :rework {:max_cycles 2}',
        )
    )
    (tmp / "round.edn").write_text(definition)
    work.graph_mount({"file": "round.edn", "as": "rv"})
    reviews = Pim(uri, "reviews", actor="reviewer", cwd=tmp)
    issue = work.run("create", {"title": "Check publication", "kind": "epic"})["node"][
        "id"
    ]
    work.guard_enable(issue)
    work.run("claim", {"id": issue})
    work.guard_seal(issue, ["design", "release"], plan="p")
    try:
        work.node_close(id=issue)
    except PimError as exc:
        assert exc.code == "conflict" and "close_guarded" in str(exc)
    else:
        raise AssertionError("guard accepted premature close")

    def invoke(hook, *, retry=False):
        return reviews.invoke(
            "rv#round",
            owner=issue,
            owner_namespace="work",
            hook=hook,
            plan="p",
            retry=retry,
        )["run"]

    original_design = invoke("design")
    release = invoke("release")
    a, b = Viewer(store, issue), Viewer(store, issue)
    trace = {}

    def record(label, viewer, now, heartbeat=None, *, poll=True):
        outcome = viewer.poll(lambda: now) if poll else "suspended"
        frame = viewer.frame(now, heartbeat, ttl=5)
        trace[label] = {"read": outcome, **frame}
        return frame

    claimed = record("claimed_with_two_invocations", a, 0)
    assert all(run["state"] == "running" for run in claimed["accepted"]["runs"])
    assert not claimed["accepted"]["guard"]["closable"]
    reviews.run("run", {"op": "cancel", "target": original_design})
    cancelled = record("first_design_cancelled", a, 0)
    design_guard = next(
        h for h in cancelled["accepted"]["guard"]["hooks"] if h["hook"] == "design"
    )
    assert design_guard["status"] == "failed"
    design = invoke("design", retry=True)
    assert len({original_design, design, release}) == 3
    active = record("second_design_invocation", a, 0)
    design_guard = next(
        h for h in active["accepted"]["guard"]["hooks"] if h["hook"] == "design"
    )
    assert design_guard["status"] == "pending"
    assert {r["run"] for r in active["accepted"]["runs"] if r["hook"] == "design"} == {
        original_design,
        design,
    }
    assert [(r["run"], r["attempt"], r["deciding"]) for r in design_guard["runs"]] == [
        (original_design, 1, False),
        (design, 2, True),
    ]
    artifact = tmp / "verdict.txt"
    artifact.write_text("Accept this revision.\n")
    sha = hashlib.sha256(artifact.read_bytes()).hexdigest()
    for index, run in enumerate((design, release)):
        target = run + ":rv#round/review"

        def step(op, target=target, **args):
            return reviews.run("run", {"op": op, "target": target, **args})

        attempt = step("claim")["attempt"]
        if index == 0:
            step("fail", attempt=attempt, reason="missing review evidence")
            retry = step("claim")["attempt"]
            assert retry != attempt
            retry_frame = record("retry_claimed", a, 0)
            assert retry_frame["cursor"] != claimed["cursor"]
            attempt = retry
        step(
            "complete",
            attempt=attempt,
            outputs=json.dumps(
                {
                    "verdict": "accept",
                    "artifact": {"path": artifact.name, "sha256": sha},
                }
            ),
        )
    work.ref_add(node=issue, kind="artifact", target=f"{artifact.name}#sha256={sha}")
    # Deterministic times simulate a suspended consumer; only the ACPX status itself is live.
    hb_status = acpx_status(tmp, "observer-test-absent")
    assert hb_status == "no-session", hb_status
    hb = (0, hb_status)
    before = record("before", a, 0, hb)
    assert before["accepted"]["issue"]["effective_status"] == "in_progress"
    assert (
        before["accepted"]["guard"]["closable"]
        and len(before["accepted"]["evidence"]) == 1
    )
    assert len(before["accepted"]["runs"]) == 3
    design_guard = next(
        h for h in before["accepted"]["guard"]["hooks"] if h["hook"] == "design"
    )
    assert design_guard["status"] == "satisfied"
    assert [
        r["run"] for r in design_guard["runs"] if r["deciding"] and r["satisfies"]
    ] == [design]
    attempts = [
        o["attempts"]
        for r in before["accepted"]["runs"]
        if r["run"] in (design, release)
        for o in r["occurrences"]
        if o["kind"] == "task"
    ]
    assert [[a["status"] for a in group] for group in attempts] == [
        ["failed", "succeeded"],
        ["succeeded"],
    ]
    assert all(group[-1]["outputs"]["artifact"]["sha256"] == sha for group in attempts)
    assert record("second_viewer", b, 0, hb) == before
    # Produce a real validated multi-event command with PIM on a byte-identical copy.
    prefix = store.read_bytes()
    staged = tmp / "staged.edn"
    staged.write_bytes(prefix)
    staged_client = Pim("edn:" + str(staged), "work", actor="lead", cwd=tmp)
    staged_client.batch(
        [
            {
                "verb": "node update",
                "args": {"id": issue, "set-str": ["title=Approved publication"]},
            },
            {"verb": "node close", "args": {"id": issue}},
        ]
    )
    committed = staged.read_bytes()
    assert committed.startswith(prefix)
    command = committed[len(prefix) :]
    split = command.index(b"(event ", command.index(b"(event ") + 1)
    assert command.count(b"(command ") == 1
    with Path(str(store) + ".lock").open("rb") as lock, store.open("ab") as out:
        fcntl.flock(lock, fcntl.LOCK_EX)
        out.write(command[:split])
        out.flush()
        os.fsync(out.fileno())
        assert (
            record("during_partial_append", a, 2, hb)["accepted"] == before["accepted"]
        )
        assert trace["during_partial_append"]["read"] == "writer_busy"
        assert trace["during_partial_append"]["cursor"] == before["cursor"]
        blocked = subprocess.run(
            [
                ROOT / "target/release/pim",
                "--json",
                "--store",
                uri,
                "--namespace",
                "work",
                "node",
                "show",
                issue,
            ],
            cwd=tmp,
            env={**os.environ, "PIM_EDN_LOCK_TIMEOUT_MS": "0"},
            capture_output=True,
            text=True,
            check=False,
        )
        rust_read_error = json.loads(blocked.stdout)["error"]["code"]
        assert blocked.returncode and rust_read_error == "db_busy"
        cold = Viewer(store, issue)
        assert record("cold_during_pause", cold, 2, hb)["accepted"] is None
        stale = record("suspended_at_expiry", b, 5, hb, poll=False)
        assert (
            stale["heartbeat"] == "expired"
            and stale["observer_age_s"] == 5
            and stale["cursor"] == before["cursor"]
        )
        del b
        out.write(command[split:])
        out.flush()
        os.fsync(out.fileno())
    after = record("after", a, 6, hb)
    assert (
        after["accepted"]["issue"]["status"] == "closed"
        and after["accepted"]["issue"]["props"]["title"] == "Approved publication"
    )
    assert (
        after["cursor"] != before["cursor"]
        and after["heartbeat"] == "expired"
        and after["observer_age_s"] == 0
    )
    reconnected = record("reconnect", Viewer(store, issue), 7, hb)
    assert (
        reconnected["cursor"] == after["cursor"]
        and reconnected["accepted"] == after["accepted"]
    )
    assert after["accepted"] == project(uri, issue, "work", "reviews")
    # Independently frame the known final inline file and absent sidecar.
    expected_cursor = hashlib.sha256(
        b"P" + len(committed).to_bytes(8, "big") + committed + b"A"
    ).hexdigest()
    assert reconnected["cursor"] == expected_cursor
    result = subprocess.run(
        [sys.executable, ROOT / "scripts/observe_issue.py", store, issue, "--once"],
        capture_output=True,
        text=True,
        check=True,
    )
    assert json.loads(result.stdout)["accepted"] == after["accepted"]
    assert store.read_bytes() == committed
    return {
        "schema": 1,
        "split_bytes": split,
        "command_bytes": len(command),
        "artifact_sha256": sha,
        "fresh_authority_matched": True,
        "rust_read_during_pause": rust_read_error,
        "frames": trace,
    }


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir=ROOT / "target") as tmp:
        print(json.dumps(exercise(Path(tmp)), indent=2))
