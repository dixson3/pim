"""PIM EDN documents through the Python binding (plan edn-native-pim P7a).

`pim.doc` mirrors `pim --json doc`: strict arguments, the CLI's `data`,
and errors as `PimError(code, message, details)` with the §D details.
"""

from __future__ import annotations

import pickle
from pathlib import Path

import pim
import pytest
from pim import PimError

ROOT = Path(__file__).resolve().parents[3]
F01 = ROOT / "crates/pim-document/tests/fixtures/valid/issue-plan.edn"
S01 = ROOT / "crates/pim-document/tests/appdef/issue.app.edn"
OPTS = {"actor": "parity", "replica": "r-p"}


@pytest.fixture()
def inst(tmp_path: Path) -> Path:
    out = tmp_path / "i.edn"
    data = pim.doc_instantiate(F01, out, instance_id="inst-1", **OPTS)
    assert data["file"] == str(out)
    assert data["instance"]["instance_id"] == "inst-1"
    return out


def test_doc_ops_listed() -> None:
    assert "instantiate" in pim.DOC_OPS and "app-compile" in pim.DOC_OPS
    # 15 document operations (P7a) + 6 process-run operations (P6) + format (C8.6).
    assert len(pim.DOC_OPS) == 22
    assert "format" in pim.DOC_OPS
    assert {"run-start", "run-ready", "run-show", "run-claim", "run-complete", "run-fail"} <= set(
        pim.DOC_OPS
    )


def test_lifecycle(inst: Path, tmp_path: Path) -> None:
    assert pim.doc_ready(inst)["ready"] == ["choose-engine", "e1", "research"]
    r = pim.doc_claim(inst, "research", by="alice", **OPTS)
    assert r["written"] is True
    assert r["result"]["node"]["props"]["assignee"] == "alice"
    with pytest.raises(PimError) as ei:
        pim.doc_claim(inst, "research", by="bob", **OPTS)
    e = ei.value
    assert (e.code, e.exit_code) == ("conflict", 4)
    assert e.details["document_code"] == "conflict"
    assert e.details["diagnostics"][0]["code"] == "conflict"
    assert pim.doc_close(inst, "research", reason="done", **OPTS)["written"] is True
    assert pim.doc_ready(inst)["ready"] == ["choose-engine", "decide", "e1"]
    assert pim.doc_update(inst, F01, **OPTS)["written"] is False
    assert pim.doc_set(inst, "decide", set_str=["owner=x"], add_label=["urgent"], **OPTS)["written"]
    shown = pim.doc_show(inst, "decide")
    assert shown["node"]["props"]["owner"] == "x"

    db = tmp_path / "f.db"
    assert pim.doc_freeze(inst, db)["status"] == "restored"
    assert pim.doc_ready(db, frozen=True)["ready"] == ["choose-engine", "decide", "e1"]
    assert pim.doc_reopen(db, "research", frozen=True, **OPTS)["written"] is True
    exported = pim.doc_export(db, frozen=True)
    assert exported["role"] == "instance" and exported["text"].startswith("(pim ")

    r_db = tmp_path / "r.db"
    assert pim.doc_restore(inst, r_db)["status"] == "restored"
    assert pim.doc_restore(inst, r_db)["status"] == "already_restored"


def test_relative_paths_use_cwd(inst: Path, tmp_path: Path) -> None:
    assert pim.doc("ready", {"file": "i.edn"}, cwd=tmp_path)["ready"][0] == "choose-engine"
    # Relative paths come back as written, as the CLI run from cwd prints them.
    r = pim.doc_restore("i.edn", "r2.db", cwd=tmp_path)
    assert (r["file"], r["store"]) == ("i.edn", "r2.db")
    with pytest.raises(PimError) as ei:
        pim.doc_show("missing.edn", cwd=tmp_path)
    assert str(tmp_path) not in ei.value.message
    assert (ei.value.code, ei.value.exit_code) == ("not_found", 3)


def test_kwarg_colliding_with_args_is_refused(inst: Path) -> None:
    with pytest.raises(PimError) as ei:
        pim.doc("instantiate", {"instance-id": "a"}, definition=F01, out=inst, instance_id="b")
    assert (ei.value.code, ei.value.exit_code) == ("invalid_args", 2)
    assert "instance-id" in ei.value.message


def test_definitions_and_apps(tmp_path: Path) -> None:
    v = pim.doc_validate(F01)
    assert v["role"] == "definition" and v["valid"] is True
    c = pim.doc_app_compile(S01)
    assert c["app"] == "issue" and c["toml"].startswith("[app]\n")
    out = tmp_path / "issue export.app.edn"
    assert pim.doc_app_export(ROOT / "apps/compat/issue.toml", out=out)["file"] == str(out)
    assert pim.doc_app_compile("file:issue%20export.app.edn", cwd=tmp_path)["app_hash"] == c["app_hash"]
    with pytest.raises(PimError) as ei:
        pim.doc_app_export(ROOT / "apps/compat/issue.toml", out=out)
    assert (ei.value.code, ei.value.details["document_code"]) == ("conflict", "destination_not_empty")
    # edit a definition copy in place.
    d = tmp_path / "plan.edn"
    d.write_bytes(F01.read_bytes())
    e = pim.doc_edit(d, "decide", set_str=["title=Decide now"])
    assert e["previous_sha256"] != e["source_sha256"]


@pytest.mark.parametrize(
    ("op", "args"),
    [
        ("ready", {"file": "x.edn", "bogus": 1}),
        ("claim", {"file": "x.edn", "alias": "a", "frozen": "yes"}),
        ("set", {"file": "x.edn", "alias": "a", "set": "k=1"}),
        ("claim", {"alias": "a"}),
        ("nope", {}),
    ],
)
def test_strict_args(op: str, args: dict[str, object]) -> None:
    with pytest.raises(PimError) as ei:
        pim.doc(op, args)
    assert (ei.value.code, ei.value.exit_code) == ("invalid_args", 2)
    assert ei.value.details == {}


def test_unknown_option_refused() -> None:
    with pytest.raises(PimError) as ei:
        pim._native.doc("ready", '{"file": "x.edn"}', '{"store": "y"}')
    assert (ei.value.code, ei.value.exit_code) == ("invalid_args", 2)
    assert "store" in ei.value.message


def test_diagnostics_and_pickle(tmp_path: Path) -> None:
    bad = tmp_path / "bad.edn"
    bad.write_text("(pim {:format :pim/document")
    with pytest.raises(PimError) as ei:
        pim.doc_validate(bad)
    e = ei.value
    assert e.code == "invalid_args"
    assert isinstance(e.details["document_code"], str)
    assert e.details["diagnostics"][0]["file"] == str(bad)
    # Round-trip the locally constructed exception to verify its pickle contract.
    e2 = pickle.loads(pickle.dumps(e))
    assert e.exit_code == 2
    assert (e2.code, e2.message, e2.details, e2.exit_code) == (e.code, e.message, e.details, 2)


def test_non_doc_errors_carry_exit_code(tmp_path: Path) -> None:
    with pytest.raises(PimError) as ei:
        pim.Pim(f"ladybug:{tmp_path / 'none.store'}")
    assert (ei.value.code, ei.value.exit_code) == ("not_found", 3)


def test_format(tmp_path: Path) -> None:
    golden = (ROOT / "crates/pim-document/tests/format/issue-plan.canonical.edn").read_text()
    src = tmp_path / "src.edn"
    src.write_bytes(F01.read_bytes())
    assert pim.doc_format(src) == {"role": "definition", "text": golden}
    # Generic form, relative paths through cwd.
    assert pim.doc("format", {"file": "src.edn"}, cwd=tmp_path)["text"] == golden
    out = tmp_path / "c.edn"
    assert pim.doc_format(src, out=out) == {"role": "definition", "file": str(out)}
    assert out.read_text() == golden
    with pytest.raises(PimError) as ei:
        pim.doc_format(src, out=out)
    assert (ei.value.code, ei.value.details["document_code"]) == ("conflict", "destination_not_empty")
    assert src.read_bytes() == F01.read_bytes()
    # Wrong roles.
    for bad in (ROOT / "crates/pim-app/tests/fixtures/s02-instance-issue-plan.edn", S01):
        with pytest.raises(PimError) as ei:
            pim.doc_format(bad)
        assert ei.value.details["document_code"] == "role_mismatch"
    # Strict args.
    with pytest.raises(PimError) as ei:
        pim.doc_format(src, definition=True)
    assert (ei.value.code, ei.value.exit_code) == ("invalid_args", 2)
    assert sorted(p.name for p in tmp_path.iterdir()) == ["c.edn", "src.edn"]
