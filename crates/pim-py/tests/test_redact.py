"""Redacting `compress` through the Python binding (issue #76).

Author: James Dixson (dixson3). License: MIT.

The acceptance test writes one synthetic literal as a prop value, a comment
body and a run attempt's outputs of a temporary `edn:` store, with part of
the history in a sidecar log, redacts it, and reads every file as bytes.
The same test runs through Node (`crates/pim-node/tests/redact.test.cjs`)
and the CLI (`crates/pim-cli/tests/edn_redact_acceptance_cli.rs`).
"""

from __future__ import annotations

import json
import shutil
from pathlib import Path
from typing import Any

import pim
import pytest
from pim import REDACTION_MARKER, Pim, PimError, graph_export, graph_import

#: A literal no other part of the store or of PIM holds.
SECRET = "zqpy-secret-40917-xv"
URI = "edn:notes.edn"

#: One task whose `note` output the run copies to its own outputs.
TALLY = """(pim {:format :pim/document :version 1 :role :definition :id "tally"}
  (namespace counts {:app process}
    (process tally {:title "Count things"}
      (start begin)
      (task count {:title "Count" :executor {:kind :agent :role "counter"}})
      (end done {:outputs {:note {:type :string :from :count}}})
      (sequence-flow f1 begin count)
      (sequence-flow f2 count done))))
"""


def holders(directory: Path, literal: str) -> list[str]:
    """The files under `directory` whose bytes hold `literal`."""
    return sorted(
        str(f.relative_to(directory))
        for f in directory.rglob("*")
        if f.is_file() and literal.encode() in f.read_bytes()
    )


def build(directory: Path) -> dict[str, str]:
    """A sidecar-log store with `SECRET` in a prop value and a comment body
    (folded into the store file by a plain compress) and in a second comment
    and a run attempt's outputs (in the sidecar log)."""
    work = Pim(URI, "work", cwd=directory, create=True, sidecar_log=True)
    note = work.node_create({"kind": "note"})["node"]["id"]
    work.node_update({"id": note, "set-str": [f"body=the key is {SECRET} today"]})
    work.comment({"id": note, "text": f"first mention of {SECRET}"})
    assert work.compress()["sidecar_removed"]
    assert holders(directory, SECRET) == ["notes.edn"]

    work.comment({"id": note, "text": f"second mention of {SECRET}"})
    (directory / "tally.edn").write_text(TALLY)
    runs = Pim(URI, "counts", cwd=directory)
    runs.graph_mount({"file": "tally.edn", "as": "ct"})
    started = runs.run("run", {"op": "start", "target": "ct#tally"})
    occurrence = started["actionable"][0]["occurrence"]
    attempt = runs.run("run", {"op": "claim", "target": occurrence})["attempt"]
    outputs = json.dumps({"note": f"counted with {SECRET}"})
    runs.run("run", {"op": "complete", "target": occurrence, "outputs": outputs})
    assert holders(directory, SECRET) == ["notes-log.edn", "notes.edn"]
    return {"note": note, "attempt": attempt, "run": started["run"]}


def assert_marked(directory: Path, ids: dict[str, str]) -> None:
    """The store in `directory` opens and shows the marker in each position."""
    client = Pim(URI, "work", cwd=directory)
    note = client.node_show(id=ids["note"])["node"]
    assert note["props"]["body"] == REDACTION_MARKER
    assert [c["body"] for c in note["comments"]] == [REDACTION_MARKER, REDACTION_MARKER]
    runs = Pim(URI, "counts", cwd=directory)
    attempt = runs.node_show(id=ids["attempt"])["node"]
    assert attempt["props"]["outputs"] == {"note": REDACTION_MARKER}
    run = runs.node_show(id=ids["run"])["node"]
    assert run["props"]["outputs"]["note"]["value"] == REDACTION_MARKER


def test_the_marker_is_the_engine_constant() -> None:
    assert REDACTION_MARKER == pim._native.REDACTION_MARKER == "[pim:redacted]"
    assert "REDACTION_MARKER" in pim.__all__


def test_a_redaction_leaves_no_copy_in_the_store_an_export_or_a_restore(tmp_path: Path) -> None:
    directory = tmp_path / "store"
    directory.mkdir()
    ids = build(directory)
    # The values file is outside the store directory: it holds the literal.
    values = tmp_path / "values.txt"
    values.write_text(SECRET + "\n")

    client = Pim(URI, "work", cwd=directory)
    result = client.compress(redact_values_file=values)
    assert result["redacted"] == 5
    assert result["matched"] == [5]
    assert result["sidecar_removed"] is True
    fields = sorted((p["node"], p["field"]) for p in result["positions"])
    assert fields == sorted([
        (ids["note"], "props.body"),
        (ids["note"], "comments[0]"),
        (ids["note"], "comments[1]"),
        (ids["attempt"], "props.outputs.note"),
        (ids["run"], "props.outputs.note.value"),
    ])
    assert SECRET not in json.dumps(result)

    assert not (directory / "notes-log.edn").exists()
    assert holders(directory, SECRET) == []
    assert_marked(directory, ids)

    graph_export("file:backup.edn", store=URI, cwd=directory)
    assert (directory / "backup.edn").stat().st_size > 0
    assert holders(directory, SECRET) == []

    restored = tmp_path / "restored"
    restored.mkdir()
    shutil.copy(directory / "backup.edn", restored / "backup.edn")
    graph_import("file:backup.edn", store=URI, cwd=restored)
    assert (restored / "notes.edn").exists()
    assert holders(restored, SECRET) == []
    assert_marked(restored, ids)


def test_a_literal_list_redacts_and_a_plain_compress_reports_as_before(tmp_path: Path) -> None:
    ids = build(tmp_path)
    client = Pim(URI, "work", cwd=tmp_path)
    plain = client.compress()
    assert set(plain) == {
        "store", "log", "commands", "events", "records",
        "bytes_before", "bytes_after", "sidecar_removed", "rewritten",
    }
    assert holders(tmp_path, SECRET) == ["notes.edn"]
    result = client.compress(redact_value=[SECRET, "zqpy-not-in-the-store"])
    assert result["matched"] == [5, 0]
    assert len(result["present_before"]) == 2
    assert holders(tmp_path, SECRET) == []
    assert_marked(tmp_path, ids)


def test_both_arguments_combine_and_dropped_history_is_reported(tmp_path: Path) -> None:
    gone, kept = "zqpy-overwritten-118", "zqpy-current-229"
    client = Pim(URI, "work", cwd=tmp_path, create=True)
    node = client.node_create({"kind": "note"})["node"]["id"]
    client.node_update({"id": node, "set-str": [f"body=old {gone}"]})
    client.node_update({"id": node, "set-str": ["body=new text", f"other={kept}"]})
    (tmp_path / "values.txt").write_text(kept + "\n")
    # The file's literals follow the list's; a relative path is under `cwd`.
    result = client.compress(redact_value=[gone], redact_values_file="values.txt")
    assert result["matched"] == [0, 1]
    assert result["present_before"] == [True, True]
    assert result["positions"] == [{"node": node, "field": "props.other"}]
    assert gone.encode() not in (tmp_path / "notes.edn").read_bytes()
    assert client.node_show(id=node)["node"]["props"] == {"body": "new text", "other": REDACTION_MARKER}


def test_a_ladybug_store_is_not_covered() -> None:
    with pytest.raises(PimError) as raised:
        Pim("ladybug-memory:", "work").compress(redact_value=[SECRET])
    assert raised.value.code == "unsupported"
    assert SECRET not in str(raised.value)


def leaks(error: PimError, last: Any, *texts: str) -> list[str]:
    """Which of `texts` the raised error or `last_error()` shows."""
    shown = json.dumps([str(error), error.code, error.message, error.details, last])
    return [t for t in texts if t in shown]


def test_a_literal_in_a_label_is_refused_without_naming_it(tmp_path: Path) -> None:
    label = f"team-{SECRET}-blue"
    client = Pim(URI, "work", cwd=tmp_path, create=True)
    node = client.node_create({"kind": "note"})["node"]["id"]
    client.label_add({"id": node, "label": label})
    before = (tmp_path / "notes.edn").read_bytes()
    assert label.encode() in before

    with pytest.raises(PimError) as raised:
        client.compress(redact_value=[SECRET])
    assert raised.value.code == "invalid_args"
    last = client.last_error()
    assert last is not None and last["code"] == "invalid_args"
    assert leaks(raised.value, last, SECRET, label) == []
    assert (tmp_path / "notes.edn").read_bytes() == before
    assert sorted(f.name for f in tmp_path.iterdir() if f.name != "notes.edn.lock") == ["notes.edn"]


@pytest.mark.parametrize("wrong", [SECRET, {"value": SECRET}, [SECRET, 7], [[SECRET]]])
def test_a_literal_of_the_wrong_type_is_refused_without_quoting_it(tmp_path: Path, wrong: Any) -> None:
    client = Pim(URI, "work", cwd=tmp_path, create=True)
    node = client.node_create({"kind": "note"})["node"]["id"]
    client.node_update({"id": node, "set-str": [f"body={SECRET}"]})
    before = (tmp_path / "notes.edn").read_bytes()

    with pytest.raises(PimError) as raised:
        client.compress(redact_value=wrong)
    assert raised.value.code == "invalid_args"
    assert leaks(raised.value, client.last_error(), SECRET) == []
    assert (tmp_path / "notes.edn").read_bytes() == before
