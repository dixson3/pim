"""EDN commands through the installed Python binding."""

import pytest
from pim import Pim, PimError, Store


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
