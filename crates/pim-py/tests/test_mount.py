"""`graph_mount` / `graph_mounts` through the Python binding (ADR 0015).

Author: James Dixson (dixson3). License: MIT.

Load A, B, A into a nonempty persistent store; conflicting bindings raise
`PimError("conflict")` and write nothing; a run of A survives mounting B.
"""

from __future__ import annotations

from pathlib import Path

import pytest

from pim import Pim, PimError

ROOT = Path(__file__).resolve().parents[3]
PUBLICATION = (ROOT / "docs/tutorial/publication.edn").read_text()


def test_mount_a_b_a_conflicts_and_run_survival(tmp_path: Path) -> None:
    (tmp_path / "a.edn").write_text(PUBLICATION)
    (tmp_path / "b.edn").write_text(
        PUBLICATION.replace('{:title "Review the draft"', '{:title "Review the draft twice"')
    )
    store = f"ladybug:{tmp_path / 'plan.store'}"
    work = Pim(store, "work", actor="momotron", create=True, cwd=tmp_path)
    work.init(str(tmp_path), "issue")
    work.run("create", {"title": "existing work"})

    a = work.graph_mount({"file": "file:a.edn", "as": "pub-a"})
    assert a["status"] == "mounted" and a["namespace"] == "reviews"
    reviews = Pim(store, "reviews", actor="momotron", cwd=tmp_path)
    started = reviews.run("run", {"op": "start", "target": "pub-a#publish"})
    run = started["run"]

    b = work.graph_mount(file="b.edn", **{"as": "pub-b"})
    assert b["status"] == "mounted" and b["sha256"] != a["sha256"]
    again = work.graph_mount({"file": "a.edn"})
    assert again["status"] == "existing" and again["name"] == "pub-a"
    assert again["nodes"] == a["nodes"]

    listed = work.graph_mounts()["mounts"]
    assert [(m["name"], m["sha256"], m["node_count"]) for m in listed] == [
        ("pub-a", a["sha256"], 7),
        ("pub-b", b["sha256"], 7),
    ]
    head = work.node_list({})
    for name, file in (("pub-a", "b.edn"), ("other", "a.edn")):
        with pytest.raises(PimError) as ei:
            work.graph_mount({"file": file, "as": name})
        assert ei.value.code == "conflict"
        assert "mount_conflict" in ei.value.message
    assert work.graph_mounts()["mounts"] == listed
    assert work.node_list({}) == head
    assert work.last_command() is None

    shown = reviews.run("run", {"op": "show", "target": run})
    assert shown["status"] == "running"
    assert shown["process_key"] == "pub-a#publish"
    assert shown["definition_current"] is True
