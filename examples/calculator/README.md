# An agent team builds and reviews a calculator

The calculator takes two numbers and an operation. With `6` and `3`, **Calculate** should show `9` for Add and `2` for Divide. With a zero divisor it should show `Cannot divide by zero`. After the divisor is corrected, the next calculation should replace the error with the answer. The release agent also needs to know which version passed and which review approved it. [Calculator page](index.html)

The orchestrator agent coordinates the team. It starts with an **issue plan**, a group of work tickets linked by dependencies. It asks PIM which tickets are ready and dispatches their work. Two tickets require both a test run and a code review before they can close. Each ticket owns its own runs, even though both use the same test and review definitions. [Issue plan](calculator-plan.edn)

![Calculator implementation plan showing the five tasks, their prerequisites and the two guarded owners](calculator-plan.svg)

## From requirements to coding tasks

The epic `ship` groups all five tasks. Each task's `description` names the work and its `acceptance` property lists the observable requirements. These properties give the assigned agent its instructions. Tickets can use a `ref` to identify a working file. For example, `file:calculator.test.mjs` on `acceptance` locates the tests beside `calculator-plan.edn`, so the test author can find them from any working directory. The `depends-on` edges control readiness. Completion guards enforce the required runs at close time.

| Ticket | Agent and deliverable | How the coordinator checks the requirement |
| --- | --- | --- |
| `acceptance` | The test author specifies three arithmetic cases in the Node test file. | The shipped tests assert `6 + 3 = 9`, `6 / 3 = 2` and a `RangeError` for `6 / 0`. [Tests](calculator.test.mjs) |
| `form` | The UI author builds two labelled, required number inputs, the Add/Divide selector, Calculate button and result output. | The browser worker finds the controls by label, checks the defaults `6` and `3`, and reads the live output after submitting. [Page](index.html) |
| `arithmetic` | After `acceptance`, the arithmetic author implements `calculate(a, operation, b)` and the zero-divisor error. | The tester runs the shipped suite against the candidate module. Its zero-divisor assertion checks the error type. [Arithmetic module](calculator.mjs) |
| `wire` | After `arithmetic` and `form`, the UI author connects form submission to `calculate` and writes the result or error into the page. | In Chromium the tester submits Add, Divide, Divide by zero and a corrected division. It checks `9`, `2`, the exact error text and then `2` on the same page. [Browser check](plan_demo.py) |
| `release` | After `wire`, the release agent records a handoff for the reviewed page. | The close reason identifies `index.html`, a digest of the candidate files, and the four test and review run IDs. The coordinator then closes `ship`. |

## Run the plan from a clean store

From the repository root, the coordinator runs the following commands with Rust, Node.js 22 or newer, and `uv`. The first Playwright command installs the Chromium version used by the driver. The driver mounts the definitions and executes each scenario in its own temporary EDN store with its own calculator copy. It removes those directories on exit. [Runnable driver](plan_demo.py)

```sh
cargo build --locked -p pim-cli --bin pim
uv run --with playwright==1.66.0 playwright install chromium
PIM="$PWD/target/debug/pim" uv run examples/calculator/plan_demo.py
```

| Candidate or decision fixture | What the driver verifies with PIM |
| --- | --- |
| Broken division | The temporary copy multiplies `6` by `3`. Node reports the failed division test. The test process ends in `exception`, PIM refuses to close `arithmetic`, and `wire` stays off the ready list. |
| Revision requested | The original arithmetic passes. The review fixture supplies a maintainer decision of `revise`. The review ends in `exception`, and the passing suite alone cannot close `arithmetic`. |
| Approved | Missing hooks and a pending review each block close. After both hooks succeed for `arithmetic`, `wire` still needs two runs of its own. The browser checks pass, the second review approves, and PIM allows both the release task and the epic to close. |

The driver uses copies of the already implemented calculator so every run starts from known source. Node and Chromium execute the candidate code. The driver supplies example review findings and maintainer decisions. In an actual review, the coordinator dispatches the reading to the designated reviewers and waits for the human maintainer's decision at the `decision` step.

## How the coordinator attaches the hooks

A **hook** is a name on a ticket, such as `test-suite`. A **process** describes the steps the worker should follow. An **invocation** binds that process run to the owning ticket and hook. A **seal** fixes which hooks must succeed for this generation of the ticket. The issue EDN enables completion guards on `arithmetic` and `wire`. The coordinator seals them after mounting the definitions. It also seals `ship` with `--none`, so the epic can close when all children are closed. [Test process](test-suite.edn) · [Shared code review](../review-processes/code-review.edn) · [Completion guards](../../docs/adr/0019-completion-guards.md)

These shell commands show the first attachment in isolation. They use `jq` to recover the mounted issue ID. The complete driver performs the claims, submits results and checks each close decision.

```sh
PIM="$PWD/target/debug/pim"
workdir=$(mktemp -d)
issue() { "$PIM" --json --store "edn:$workdir/store.edn" --namespace work "$@"; }
review() { "$PIM" --json --store "edn:$workdir/store.edn" --namespace reviews "$@"; }
issue init --app issue
owner=$(issue graph mount examples/calculator/calculator-plan.edn --as calc |
  jq -er '.data.nodes[] | select(.alias == "arithmetic") | .id')
review graph mount examples/calculator/test-suite.edn --as tests
review graph mount examples/review-processes/code-review.edn --as review
issue node guard seal "$owner" --hook test-suite --hook code-review
review run invoke 'tests#suite' --owner "$owner" --owner-namespace work --hook test-suite
review run invocations "$owner" --owner-namespace work
issue node guard show "$owner"
```

At this point `test-suite` is `pending` and `code-review` is `missing`. Once the test process succeeds, the coordinator attaches the shared review with the second hook name.

```sh
review run invoke 'review#code-review' --owner "$owner" --owner-namespace work --hook code-review
issue node guard show "$owner"
```

In the full run the coordinator supplies the candidate digest and task scope with `--params`. Repeating the same invocation returns the same run ID. The second owner gets a different ID for the same hook. A worker reads `run ready`, claims the returned occurrence, performs the work, then sends `run complete` with the attempt ID from its claim. [Invocation bindings](../../docs/adr/0016-invocation-bindings.md)

- **Tester.** The `test` occurrence runs the Node test worker and, for `wire`, the Chromium check. The tester submits a `report`, `revision` and `route`. The router completes the exclusive gateway, which follows the tester's route. Success publishes the report and digest. A failing result takes the exception end. [Node worker](test-worker.mjs) · [Test definition](test-suite.edn)
- **Author and conformance reviewer.** The author identifies the candidate digest. The conformance reviewer checks the evidence for that candidate and records the test run ID. A passing conformance check opens substantive review. A failed check returns the work to the author for correction.
- **Reviewer and independent reader.** The reviewer traces behavior through the changed code and its callers. The independent reader challenges assumptions, including zero division and what the page displays after an error. The coordinator gathers both findings for the maintainer. [Code-review walkthrough](../review-processes/code-review.md) · [Process definition](../review-processes/code-review.edn)
- **Human maintainer.** At the explicit human `decision` task, the coordinator presents the candidate and findings and waits. It records the maintainer's decision for that revision. The router follows `approve` to the success end or `revise` to the author's rework task and an exception end. The scripted decisions in the driver are test fixtures.
- **Release agent.** The agent uses the issue ready list and the guards' recorded outcomes. After both implementation owners close, it claims `release` and records the evidence. Publication in this example ends with the handoff record in the temporary store.

## The earlier release demo and human issue gates

The original `demo.py` demonstrates a different release condition. It creates a small issue epic, a guidance rule and a provenance claim in a temporary Ladybug store. Its issue gate has an **external** condition pointing to one review run. Missing tests, a division regression and a pass awaiting review all keep release blocked. The scripted `reviewer` approves a particular passing test attempt by ID. `check_review.py` verifies that evidence and `review-worker` resolves the external gate. [Earlier driver](demo.py) · [Review graph](review.graph.edn) · [Gate checker](check_review.py)

To replay that fixture the coordinator runs these commands from the repository root.

```sh
cargo build --locked -p pim-cli -p pim-owner --bins
PIM="$PWD/target/debug/pim" uv run examples/calculator/demo.py
```

An **issue gate with a human condition** declares `kind: human` and a named approver. The issue tutorial uses `reviewer` and the binding-parity fixture uses `parity`. Their scripted resolutions stand in for the named approvers. The shared code-review process used by the new plan expresses its human decision as a process task with `executor.kind: human`. [Issue gate exercise](../../docs/tutorial/issues.md) · [Binding-parity gate fixture](../../scripts/binding-parity.sh) · [Code-review definition](../review-processes/code-review.edn)

## Try the embedded calculator

The offline guide embeds the same page exercised by the browser worker. The agent's reproducible check submits `6 / 0`, verifies `Cannot divide by zero`, then submits `6 / 3` and verifies `2`. [Embedded calculator](../../docs/overview/index.html#doc-examples-calculator-readme--try-the-embedded-calculator)
