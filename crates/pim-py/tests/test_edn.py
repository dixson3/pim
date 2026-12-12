"""EDN commands through the installed Python binding."""

from pathlib import Path

import pytest
from pim import Pim, PimError, ReadSession, Store


def test_two_clients_batch_and_compress(tmp_path):
    uri = "edn:work.edn"
    writer = Pim(uri, "work", cwd=tmp_path, create=True, sidecar_log=True)
    observer = Pim(uri, "work", cwd=tmp_path)
    op = {"verb": "node create", "args": {"kind": "task"}}
    with pytest.raises(PimError, match="batch input must be a JSON array"):
        writer.batch([{"verb": "node create", "typo": True}])
    result = writer.batch([op, op])
    assert result["count"] == 2
    assert [r["index"] for r in result["results"]] == [0, 1]
    assert observer.node_list()["count"] == 2
    with pytest.raises(PimError, match="batch operation 1"):
        writer.batch([op, {"verb": "node create", "args": {"unknown": True}}])
    assert observer.node_list()["count"] == 2
    assert (tmp_path / "work-log.edn").exists()
    with pytest.raises(PimError) as err:
        observer.compress(log="bad")
    assert err.value.code == "invalid_args"
    compressed = observer.compress("work.edn", log="inline")
    assert compressed["sidecar_removed"] and compressed["log"] == "inline"
    assert writer.node_list()["count"] == 2


def test_session_stays_at_one_commit_until_reopened(tmp_path):
    uri = f"edn:{tmp_path / 'work.edn'}"
    writer = Pim(uri, "work", cwd=tmp_path, create=True)
    writer.init(tmp_path, "issue")
    issue = writer.run("create", {"title": "first"})["node"]["id"]
    writer.ref_add(node=issue, kind="url", target="https://example.org")
    observer = Pim(uri, "work", cwd=tmp_path)
    session = observer.read_session()
    assert isinstance(session, ReadSession)
    cursor = session.cursor
    assert set(cursor) == {"store_id", "head", "seq"}
    assert session.node_show(id=issue) == writer.node_show(id=issue)
    refs = writer.ref_list(node=issue)
    assert session.ref_list(node=issue) == refs
    ref = refs["refs"][0]
    assert session.ref_show(node=issue, reference=ref["id"]) == ref
    assert session.guard_show(issue) == writer.guard_show(issue)
    assert session.readiness(explain=True) == writer.builtin("readiness", {"explain": True})
    for method in ("node_create", "batch", "verb", "run", "builtin"):
        assert not hasattr(session, method)

    new_issue = writer.run("create", {"title": "second"})["node"]["id"]
    assert session.cursor == cursor
    assert session.node_list()["count"] == 1
    with pytest.raises(PimError) as err:
        session.node_show(id=new_issue)
    assert err.value.code == "not_found"
    latest = observer.read_session()
    assert latest.cursor["store_id"] == cursor["store_id"]
    assert latest.cursor["seq"] > cursor["seq"]
    assert latest.cursor["head"] != cursor["head"]
    assert latest.node_list()["count"] == 2
    assert latest.node_show(id=new_issue) == writer.node_show(id=new_issue)


def test_session_reads_process_in_another_namespace(tmp_path):
    uri = f"edn:{tmp_path / 'work.edn'}"
    work = Pim(uri, "work", cwd=tmp_path, create=True)
    work.init(tmp_path, "issue")
    definition = Path(__file__).resolve().parents[3] / "docs/tutorial/review-rounds.edn"
    work.graph_mount({"file": str(definition), "as": "rv"})
    reviews = Pim(uri, "reviews", actor="editor", cwd=tmp_path)
    article = reviews.run("run", {"op": "start", "target": "rv#article"})["run"]
    owner = f"{article}:rv#article/review-loop"
    reviews.run("run", {"op": "claim", "target": owner})
    current = reviews.repeat("rv#round", owner=owner, hook="review", subject="rev-1")["current"]

    view = work.read_session()
    assert view.graph_mounts() == work.graph_mounts()
    assert view.graph_mounts(namespace="reviews") == work.graph_mounts({"in": "reviews"})
    assert view.graph_mounts(namespace="work")["mounts"] == []
    assert view.node_list(namespace="reviews") == reviews.node_list()
    assert view.rounds(owner, hook="review", namespace="reviews") == reviews.rounds(owner, hook="review")
    assert view.invocations(owner, namespace="reviews") == reviews.invocations(owner)
    assert view.run_show(current, namespace="reviews") == reviews.run("run", {"op": "show", "target": current})
    assert view.run_ready(current, namespace="reviews") == reviews.run("run", {"op": "ready", "target": current})


def test_compress_on_success_and_raw_close(tmp_path):
    uri = f"edn:{tmp_path / 'work.edn'}"
    client = Pim(uri, "work", create=True, sidecar_log=True, compress_on_close=True)
    client.node_create(kind="task")
    assert not (tmp_path / "work-log.edn").exists()
    assert client.compress()["commands"] == 0
    raw = Store(uri)
    raw.close()
    raw.close()
    assert client.node_list()["count"] == 1


def test_shared_reader_lock(tmp_path, monkeypatch, capfd):
    fcntl = pytest.importorskip("fcntl")
    monkeypatch.setenv("PIM_EDN_LOCK_TIMEOUT_MS", "0")
    uri = "edn:work.edn"
    client = Pim(uri, "work", cwd=tmp_path, create=True)
    client.init(tmp_path, "issue")
    with (tmp_path / "work.edn.lock").open("rb") as lock:
        fcntl.flock(lock, fcntl.LOCK_SH)
        observer = Pim(uri, "work", cwd=tmp_path)
        assert observer.node_list()["count"] == 0
        observer.run("ready", {})
        observer.builtin("readiness", {})
        auto = Pim(uri, "work", cwd=tmp_path, compress_on_close=True)
        assert auto.node_list()["count"] == 0
        assert "warning: --compress-on-close" in capfd.readouterr().err
        with pytest.raises(PimError) as err:
            client.node_create(kind="issue")
        assert err.value.code == "db_busy"


@pytest.mark.parametrize("option", ["sidecar_log", "compress_on_close"])
def test_edn_options_reject_other_backends(option):
    with pytest.raises(PimError) as err:
        Pim("ladybug-memory:", sidecar_log=option == "sidecar_log", compress_on_close=option == "compress_on_close")
    assert err.value.code == "unsupported"
