# Calculator release review

A worker has fixed division in a calculator. Can another worker publish it? In this example the release needs both passing tests and approval of the exact attempt that passed. A small orchestrator runs the workers and uses PIM to keep the issue, test attempts, review decision and evidence in one graph. [Offline documentation](../../docs/overview/index.html)

The web page adds and divides two numbers. Serve it from this checkout and open `http://127.0.0.1:8000`.

```bash
uv run python -m http.server --bind 127.0.0.1 --directory examples/calculator 8000
```

Run the release demonstration from a second terminal at the checkout root. It uses Node.js 22 or newer and `uv`.

```bash
cargo build -p pim-cli -p pim-owner --bins
PIM="$PWD/target/debug/pim" uv run examples/calculator/demo.py
```

The demo creates a temporary Ladybug store with four namespaces. The issue app tracks an epic, an implementation task and a publication task. The publication task needs the implementation and an external gate. Its `await_id` and a `related` edge identify a specific process run in the `reviews` namespace. The review worker reads that run with `pim run show`, checks its attempts and reports the decision with `pim resolve`. The demo acts as the reviewer for a reproducible run.

| Workspace and process state | Expected gate result | Publication |
| --- | --- | --- |
| Required test file absent | Fail | Blocked |
| Test file present, division assertion fails | Fail | Blocked |
| All three named tests execute and pass | Fail | Blocked pending review |
| Reviewer approves that exact passing attempt | Pass | Ready |

`test-worker.mjs` consumes Node's actual test events. It requires the addition, division and zero-divisor tests to pass. It rejects skips and missing cases. The worker exercises the same arithmetic module that `index.html` imports. `demo.py` mutates only a temporary copy for the failure cases. Process history keeps both failed attempts and the successful retry. The guidance rule references the provenance claim, and its supporting evidence references the successful attempt. Once the gate passes, the demo claims and closes the publication task and closes the epic.

The issue app's `ready` reports release eligibility. The example worker selects ready work before it claims it. The [review checker](check_review.py) evaluates the persisted process evidence before the worker resolves the external condition.
