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


def test_session_stays_at_one_commit_until_reopened(tmp_path, monkeypatch):
    monkeypatch.setenv("PIM_EDN_LOCK_TIMEOUT_MS", "0")
    uri = f"edn:{tmp_path / 'work.edn'}"
    writer = Pim(uri, "work", cwd=tmp_path, create=True, sidecar_log=True)
    writer.init(tmp_path, "issue")
    issue = writer.run("create", {"title": "first"})["node"]["id"]
    writer.ref_add(node=issue, kind="path", target="first.txt")
    original_node = writer.node_show(id=issue)
    original_refs = writer.ref_list(node=issue)
    original_ref = original_refs["refs"][0]
    original_guard = writer.guard_show(issue)
    original_readiness = writer.builtin("readiness", {"explain": True})
    observer = Pim(uri, "work", cwd=tmp_path)
    session = observer.read_session()
    assert isinstance(session, ReadSession)
    cursor = session.cursor
    assert set(cursor) == {"store_id", "head", "seq"}
    for method in ("node_create", "batch", "verb", "run", "builtin"):
        assert not hasattr(session, method)

    writer.batch([
        {"verb": "node update", "args": {"id": issue, "set-str": ["title=second"]}},
        {"verb": "ref rm", "args": {"node": issue, "reference": original_ref["id"]}},
        {"verb": "ref add", "args": {"node": issue, "kind": "path", "target": "second.txt"}},
        {"verb": "create", "args": {"title": "another task"}},
    ])
    assert writer.compress(log="inline")["sidecar_removed"]
    latest = observer.read_session()

    # Neither the node nor its refs have been queried through A before replacement.
    assert session.cursor == cursor
    assert session.node_list()["count"] == 1
    assert session.node_show(id=issue) == original_node
    assert session.ref_list(node=issue) == original_refs
    assert session.ref_show(node=issue, reference=original_ref["id"]) == original_ref
    assert session.guard_show(issue) == original_guard
    assert session.readiness(explain=True) == original_readiness
    assert latest.cursor["store_id"] == cursor["store_id"]
    assert latest.cursor["seq"] == cursor["seq"] + 1
    assert latest.cursor["head"] != cursor["head"]
    assert latest.node_list()["count"] == 2
    assert latest.node_show(id=issue)["node"]["props"]["title"] == "second"
    [replacement] = latest.ref_list(node=issue)["refs"]
    assert replacement["target"] == "second.txt"
    assert latest.ref_show(node=issue, reference=replacement["id"]) == replacement
    with pytest.raises(PimError) as err:
        latest.ref_show(node=issue, reference=original_ref["id"])
    assert err.value.code == "not_found"


@pytest.mark.parametrize(("damage", "code"), [
    ("missing", "not_found"), ("main", "wal_error"), ("sidecar", "wal_error"),
])
def test_failed_session_open_preserves_files(tmp_path, damage, code):
    store = tmp_path / "work.edn"
    uri = f"edn:{store}"
    writer = Pim(uri, "work", cwd=tmp_path, create=True, sidecar_log=True)
    writer.node_create(kind="task")
    observer = Pim(uri, "work", cwd=tmp_path)
    if damage == "missing":
        store.unlink()
    else:
        damaged = store if damage == "main" else tmp_path / "work-log.edn"
        damaged.write_bytes(b"invalid EDN header\n")

    def files():
        return {p.name: p.read_bytes() for p in tmp_path.iterdir()}

    before = files()
    with pytest.raises(PimError) as err:
        observer.read_session()
    assert err.value.code == code
    assert files() == before


def test_session_physical_load_count(tmp_path, monkeypatch, capfd):
    client = Pim(f"edn:{tmp_path / 'work.edn'}", "work", cwd=tmp_path, create=True)
    key = client.node_create(kind="task")["node"]["id"]

    def queries(handle):
        count = 0
        for _ in range(2):
            assert handle.node_list()["count"] == 1
            assert handle.node_show(id=key)["node"]["id"] == key
            assert handle.ref_list(node=key)["refs"] == []
            count += 3
        return count

    def traces():
        lines = capfd.readouterr().err.splitlines()
        return [line for line in lines if line in ("pim-edn-load live", "pim-edn-load capture")]

    capfd.readouterr()
    monkeypatch.setenv("PIM_EDN_LOAD_TRACE", "1")
    live_queries = queries(client)
    assert traces() == ["pim-edn-load live"] * live_queries
    session = client.read_session()
    assert traces() == ["pim-edn-load capture"]
    assert queries(session) == live_queries == 6
    assert traces() == []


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
