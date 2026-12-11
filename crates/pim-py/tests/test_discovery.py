"""Project store discovery through the public Python client."""

import json
import subprocess

import pytest
from pim import Pim, PimError


def test_unqualified_open_and_reopen(tmp_path, monkeypatch):
    project = tmp_path.resolve()
    store_dir = project / ".pim"
    with pytest.raises(PimError) as missing:
        Pim(cwd=project)
    assert missing.value.code == "not_found"

    client = Pim(cwd=project, create=True, sidecar_log=True)
    assert client.store_uri == f"edn:{store_dir / 'store.edn'}"
    client.init(".", "issue")
    node = client.node_create({"kind": "task", "prop-str": ["title=local"]})["node"]
    assert (store_dir / "store-log.edn").is_file()
    assert json.loads((store_dir / "pim.json").read_text())["store"] == "edn:.pim/store.edn"
    del client

    monkeypatch.chdir(project)
    assert Pim().node_show(id=node["id"])["node"]["id"] == node["id"]


def test_existing_ladybug_wins_over_edn(tmp_path):
    project = tmp_path.resolve()
    store_dir = project / ".pim"
    edn = Pim(cwd=project, namespace="work", create=True)
    edn_node = edn.node_create(kind="task")["node"]
    legacy = Pim(f"ladybug:{store_dir / 'store'}", "work", create=True)
    node = legacy.node_create(kind="task")["node"]
    del legacy

    reopened = Pim("", "work", cwd=project)
    assert reopened.store_uri == f"ladybug:{store_dir / 'store'}"
    assert reopened.node_show(id=node["id"])["node"]["id"] == node["id"]
    assert edn.node_show(id=edn_node["id"])["node"]["id"] == edn_node["id"]
    with pytest.raises(PimError) as invalid:
        Pim(cwd=project, compress_on_close=True)
    assert invalid.value.code == "unsupported"

    # init on the original handle records its EDN store in the local config.
    edn.init(".", "issue")
    assert Pim(cwd=project).store_uri == edn.store_uri
    assert Pim(reopened.store_uri, cwd=project).store_uri == reopened.store_uri


def test_linked_worktrees_reopen_the_same_store(tmp_path):
    project = tmp_path.resolve()
    main = project / "main"
    linked = project / "linked"
    subprocess.run(["git", "init", "-q", str(main)], check=True)
    subprocess.run(
        ["git", "-C", str(main), "-c", "user.name=test", "-c", "user.email=test@example.org",
         "-c", "commit.gpgsign=false", "commit", "-qm", "initial", "--allow-empty"],
        check=True,
    )
    subprocess.run(["git", "-C", str(main), "worktree", "add", "-q", "--detach", str(linked)], check=True)

    client = Pim(cwd=linked, create=True)
    assert client.store_uri == f"edn:{main / '.git' / 'pim' / 'store.edn'}"
    client.init(".", "issue")
    assert not (linked / ".pim" / "pim.json").exists()
    node = client.node_create({"kind": "task", "prop-str": ["title=shared"]})["node"]
    assert Pim(cwd=main).node_show(id=node["id"])["node"]["id"] == node["id"]
