"""Run outcomes, output contracts and cancel through the Python binding (ADR 0017).

Author: James Dixson (dixson3). License: MIT.
"""

from __future__ import annotations

import json
from pathlib import Path

import pytest

from pim import Pim, PimError

REVIEW = """(pim {:format :pim/document :version 1 :role :definition :id "review"}
  (namespace reviews {:app process}
    (process rev {:title "Review"}
      (start begin)
      (task draft {:title "Draft" :executor {:kind :agent :role "w"} :rework {:max_cycles 0}})
      (exclusive-gateway decision {:title "Accept?" :outcomes [:accept :reject] :default :reject})
      (end done {:outputs {:report :string}})
      (end rejected {:result :exception})
      (sequence-flow f1 begin draft)
      (sequence-flow f2 draft decision)
      (sequence-flow f3 decision done {:outcome :accept})
      (sequence-flow f4 decision rejected {:outcome :reject}))))
"""


def test_outcomes_contract_exhaustion_and_cancel(tmp_path: Path) -> None:
    (tmp_path / "review.edn").write_text(REVIEW)
    p = Pim(f"ladybug:{tmp_path / 'store'}", "reviews", actor="momotron", create=True, cwd=tmp_path)
    p.graph_mount({"file": "review.edn", "as": "r1"})

    def start() -> str:
        return p.run("run", {"op": "start", "target": "r1#rev"})["run"]

    def step(run: str, el: str, outputs: dict | None = None) -> dict:
        occ = f"{run}:r1#rev/{el}"
        p.run("run", {"op": "claim", "target": occ})
        args = {"op": "complete", "target": occ}
        if outputs is not None:
            args["outputs"] = json.dumps(outputs)
        return p.run("run", args)

    ok = start()
    assert p.run_outcome(ok)["outcome"] == "created"
    step(ok, "draft", {"route": "accept", "report": "r.md"})
    step(ok, "decision")
    o = p.run_outcome(ok)
    assert o["outcome"] == "succeeded" and o["end"] == "r1#rev/done"
    assert o["outputs"]["report"]["value"] == "r.md"
    assert p.satisfies_success(ok)

    missing = start()
    step(missing, "draft", {"route": "accept"})
    step(missing, "decision")
    assert p.run_outcome(missing)["outcome"] == "exception"
    assert not p.satisfies_success(missing)

    rejected = start()
    step(rejected, "draft", {"route": "reject", "report": "r.md"})
    step(rejected, "decision")
    assert p.run_outcome(rejected)["end"] == "r1#rev/rejected"
    assert not p.satisfies_success(rejected)

    ex = start()
    p.run("run", {"op": "claim", "target": f"{ex}:r1#rev/draft"})
    f = p.run("run", {"op": "fail", "target": f"{ex}:r1#rev/draft"})
    assert f["run_status"] == "completed" and f["outcome"]["outcome"] == "exhausted"
    assert not p.satisfies_success(ex)

    c = start()
    v = p.cancel_run(c, reason="superseded", by="controller")
    assert v["outcome"]["outcome"] == "cancelled" and v["outcome"]["cancelled_by"] == "controller"
    assert not p.satisfies_success(c)
    with pytest.raises(PimError) as ei:
        p.cancel_run(c)
    assert ei.value.code == "conflict"
