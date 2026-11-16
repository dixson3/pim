"""Python example for docs/pim-edn/operations.md (MIT, James Dixson).

Usage: PYTHONPATH=<wheel site dir> python docs/pim-edn/examples/bindings.py WORKDIR
WORKDIR is an empty scratch directory holding a copy of review-process.edn.
"""
import json
import sys

import pim

cwd = sys.argv[1]
kw = {"actor": "alice", "replica": "r-docs", "cwd": cwd}

pim.doc_instantiate("review-process.edn", "review.edn", instance_id="review-1", **kw)
started = pim.doc_run_start("review.edn", "review", **kw)
run = started["result"]["run"]
print("run:", run[:12], "actionable:", [o["element"] for o in started["result"]["actionable"]])
for element, outputs in [("review/draft", None), ("review/critique", {"route": "refine"})]:
    pim.doc_run_claim("review.edn", f"{run}:{element}", **kw)
    pim.doc_run_complete("review.edn", f"{run}:{element}", outputs=outputs, **kw)
pim.doc_run_claim("review.edn", f"{run}:review/ok", **kw)
pim.doc_run_complete("review.edn", f"{run}:review/ok", **kw)
print("ready:", [o["element"] for o in pim.doc_run_ready("review.edn", run, **kw)["actionable"]])
shown = pim.doc_run_show("review.edn", run, **kw)
print("states:", json.dumps({o["element"]: o["status"] for o in shown["occurrences"]}, sort_keys=True))
try:
    pim.doc_run_claim("review.edn", f"{run}:review/publish", **kw)
except pim.PimError as e:
    print("refused:", e.code, e.exit_code, str(e))

formatted = pim.doc_format("review-process.edn", **kw)
print("format keys:", sorted(formatted))
