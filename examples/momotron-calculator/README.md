# Calculator case with Momotron

A terminal user wants an arithmetic result for valid input and a useful error for an invalid request. The [case brief](BRIEF.md) asks for four operations, signed decimal inputs, a callable API, a command-line interface, tests and an explanatory README. An error can occur at either interface. A command that appears to handle division by zero correctly can still hide a broken function underneath it.

This case started in a new local Git workspace with the brief, project-specific [voice](guidance/VOICE.md) and [audience](guidance/AUDIENCE.md) guidance, and two review process definitions. Momotron created the issue-plan scaffold. The orchestrator authored the calculator requirements in that scaffold and submitted each revision to Momotron. The run used Momotron 0.1.0 and an installed PIM Python binding reporting `pim-plan-contract` version 3. It used a separate EDN store for this case.

## From brief to a plan the reviewer can challenge

`momotron plan start calculator --actor orchestrator` created run `20261212-01`. Momotron pinned the candidate issue graph, process definitions and tools. Its [plan-validation process](processes/plan-validation/process.edn) gave a reviewer and a red-team reviewer independent packets for the same revision. Each packet contained the plan, its semantic digest, the assigned role and the required result fields. The foreground orchestrator gave the packets to separate agents, then submitted their answers with `graph plan-submit`. Momotron ran its bundled `findings-check` tool and recorded the outcome of each round.

| Round | What the reviewers found | What happened to the plan |
| --- | --- | --- |
| 1 · `f11f1a64bebd` | The [reviewer](evidence/planning/round-1/review/result.json) asked for a CLI test for each refusal. The [red-team reviewer](evidence/planning/round-1/red-team/result.json) found that documenting a failing check could still meet the delivery criteria. | Momotron returned `revise`. The orchestrator submitted [three dispositions](evidence/dispositions.json) and made passing rechecks a condition of acceptance. |
| 2 · `b7c68ee21660` | A CLI wrapper could refuse zero while `calculate('div', 1, 0)` still returned `Infinity`. Both reviewers also wanted the README examples bound to the implementation they exercised. [Red-team result](evidence/planning/round-2/red-team/result.json) · [Reviewer result](evidence/planning/round-2/review/result.json) | The [second set of dispositions](evidence/dispositions-2.json) added direct API failure tests and required both file digests alongside the README examples. |
| 3 · `cc984c4c14e0` | Both agents accepted. Their remaining notes covered decimal grammar, malformed operands and checking a successful CLI result and exit status together. [Reviewer result](evidence/planning/round-3/review/result.json) · [Red-team result](evidence/planning/round-3/red-team/result.json) | `findings-check` accepted the round. Momotron attached the notes to the validated revision for execution. [Planning status and round history](evidence/plan-status.json) |

An attempt acknowledgement and a plan verdict answer different questions. The [first red-team packet](evidence/planning/round-1/red-team/packet.json) identifies the exact subject. Its [acknowledgement](evidence/planning/round-1/red-team/ack.json) records successful submission of the review. The [tool output from that round](evidence/planning/round-1/findings-check.json) counts one open blocking finding and routes to `revise`. On the [third round](evidence/planning/round-3/findings-check.json), the same tool counted zero blockers and three notes and routed to `accept`. A new process could recover both the reviews and the decisions from the store.

## How the plan links to reusable procedures

The [complete accepted plan](plan.edn) has one delivery epic and three leaf issues. `build` uses Momotron’s standard implementation task. `code-check` and `readme-check` both depend on `build`. Each names a reusable process through its `:process` property and supplies case-specific file names through `:params`.

```clojure
(pim {:format :pim/document :version 1 :role :definition
      :id "calculator"}
  (namespace work {:app issue}
    (epic delivery
      {:title "Deliver an auditable command-line calculator"
       :acceptance "Close delivery only after the reviewed implementation
passes all arithmetic and refusal probes, the README commands match
it, and both review reports record no unresolved blocker. A failed
review blocks closure. Fix the candidate, then obtain passing reviews
for the corrected files before accepting delivery."})
    (issue build
      {:title "Implement and document the four-operation calculator"
       :description "Implement calculator.mjs, calculator.test.mjs
and README.md from BRIEF.md using only Node's standard library.
Export calculate(op, a, b) and provide node calculator.mjs OP A B.
Support add, sub, mul and div for finite numeric inputs. calculate
throws an Error for a zero divisor (including -0), unknown op,
missing, extra, nonnumeric or nonfinite operands, or nonfinite result.
Parse signed decimal CLI operands, then use the same public function.
Reject empty input, nondecimal text and trailing junk. Return numeric
results on stdout. Return useful
errors on stderr with a failing exit code."
       :acceptance "Use node --test calculator.test.mjs. Test all four
operations and signed decimals. Call calculate directly and require
assert.throws for zero and negative-zero divisors, unknown operations,
missing and extra arguments, strings, NaN, Infinity and overflow.
For zero divisors, unknown operations, invalid operands, too few
arguments, extra arguments and overflow, assert a nonzero CLI exit, useful stderr and
no numeric output. README shows one success and one refusal."
       :params {:deliverables ["calculator.mjs" "calculator.test.mjs"
                               "README.md"]
                :brief "Read BRIEF.md. Create the three deliverables,
run tests and return their paths as artifacts. Follow the stricter
API and CLI acceptance criteria on this issue."}})
    (issue code-check
      {:title "Independently review the calculator implementation"
       :process "code-review"
       :params {:implementation "calculator.mjs"
                :tests "calculator.test.mjs"
                :report "evidence/code-review.md"}
       :acceptance "Require a passing test suite and independent
probes of arithmetic and refusals on the same digests. Probe the API
directly for thrown errors, and the CLI separately for exit and streams.
Include zero divisors, invalid operands and unknown operations on both.
Record evidence.
If a probe fails, fail the review and keep delivery open. A corrected
candidate needs a passing recheck before closure."})
    (issue readme-check
      {:title "Run the explanatory prosevoice review on the README"
       :process "prosevoice"
       :params {:document "README.md" :report "evidence/readme-review.md"
                :evidence "Record SHA-256 of both README.md and
calculator.mjs beside the executed example results. Rerun the review
if either digest changes before closure."}
       :acceptance "Record both file digests, rerun the examples for
those bytes, and cite actual prosevoice outputs and project guidance."})
    (contains i-build delivery build)
    (contains i-code delivery code-check)
    (contains i-prose delivery readme-check)
    (depends-on code-needs-build code-check build)
    (depends-on readme-needs-build readme-check build)))
```

Momotron resolves those names against the project’s `.momotron/processes/<name>/process.edn` directories and pins a copy at run start. On the validated revision, it invokes each process for its owning issue. The plan can point to the same procedure from another case without copying the review into each ticket.

The [code-review adapter](processes/code-review/process.edn) asks an agent to run the suite, probe the API and CLI independently, hash the sources and return a report. The [prosevoice adapter](processes/prosevoice/process.edn) asks another worker turn to load the project’s editorial guidance, run the installed prosevoice checks and verify the commands printed in the README. Both are report-only reviews. The full multi-stage examples in the preceding chapter model additional review and human approval gates. This run used Momotron’s native planning review and these two smaller adapters. No step required a human release decision.

## Execute the accepted revision

Momotron’s controller mounted the validated plan as `plan-r3`, read the ready issues, and invoked the work process for each leaf. It prompted a worker with an attempt-specific packet. PIM recorded the acknowledgement before the controller closed the issue. `code-check` and `readme-check` became eligible together after `build` closed. The controller dispatched them sequentially in this run.

| Issue | What the worker received | What the controller could establish |
| --- | --- | --- |
| `build` | The [implementation packet](evidence/execution/plan-task/packet.json) carries the final acceptance criteria, three review notes and artifact paths. | The worker delivered the [calculator](product/calculator.mjs), its [22 tests](product/calculator.test.mjs) and an [initial README](evidence/before-correction/README.md). The [result](evidence/execution/plan-task/result.json) and [acknowledgement](evidence/execution/plan-task/ack.json) identify the handoff. |
| `code-check` | The [review packet](evidence/execution/code-review/packet.json) identifies the implementation, tests and report to return. | The [report](evidence/code-review.md) records 22 passing tests and 42 passing probe cases with source hashes. Momotron used the same worker session for implementation and review. The probes supplied a second test method; the reviewer shared the implementer’s context. |
| `readme-check` | The [editorial packet](evidence/execution/prosevoice/attempt-1-18dd37b1/packet.json) names the README, the project guidance and the two file digests to record. | All four mechanical prosevoice checks exited successfully. The editorial reviewer still found a blocker against the audience guidance. The process returned a failed attempt. [First report](evidence/before-correction/readme-review.md) · [Failure acknowledgement](evidence/execution/prosevoice/attempt-1-18dd37b1/ack.json) |

### A human decision to retry

The original README listed `sub` and `div` without explaining which operand it subtracts from which, or which number it divides by the other. The automatic second attempt reviewed the same README digest, `6d17a83fb175`, and reached the same finding. PIM recorded both attempts. Momotron kept the delivery epic open and issued request `0393960db0f597ff` after the rework budget ran out. [Second review](evidence/before-correction/readme-review-attempt-2.md)

The orchestrator corrected the README in the isolated workspace. Its revision `3c49e932d0ce` explains operand order, gives expected results for 6 and 3, and distinguishes terminal errors, stderr and exit status. All 22 calculator tests still passed. The operator chose **retry on the corrected README** for generation 1. `graph answer` recorded the choice, and the controller resumed the same case. This authorized another review. The outcome still depended on the worker examining the new bytes. [Corrected README](product/README.md) · [Recorded answer](evidence/operator-answer.json) · [Intervention with actor and generation](evidence/plan-status.json)

The worker reviewed the corrected README, verified that `calculator.mjs` still had digest `8252cd112220`, and found no blocking editorial issues. The premise fingerprint changed to `2b2656de7f6f06c9`. The report includes the actual `check`, `lint`, `premise` and `ready` outputs, the commands it verified, and the remaining wording suggestions. PIM acknowledged the successful attempt. The controller closed `readme-check` and then `delivery`. [Final report](evidence/readme-review.md) · [Successful submission](evidence/execution/prosevoice/attempt-1-79e5d536/result.json) · [Acknowledgement](evidence/execution/prosevoice/attempt-1-79e5d536/ack.json)

## What closing the case established

A separate agent checked the same calculator bytes without reading the in-run reviewer’s report. All 22 supplied tests and 15 independent CLI probes passed. It also found an uncovered API case. If a caller supplies an object whose conversion to diagnostic text throws a string, `calculate` propagates the string instead of the `Error` named in the plan. This finding belongs to the external audit. The code-review acknowledgement records what the in-run worker actually tested. A subsequent case could link the finding to a corrective issue and require a regression test on a new candidate. [Independent verification and reproducer](evidence/independent-code-review.md)

## Inspect the record or restore it elsewhere

The local publish recorded **four closed owners**, **69 journal commands from genesis**, and **134 indexed files**. `result.edn` identifies the terminal head, graph digest, index and sessions. Momotron names the journal export `graph.edn`. The [requested plan-log.edn](plan-log.edn) is a byte-for-byte copy with SHA-256 `19943baa7c4fb8ca4df02afb2bd4bc7541beea482fdccac8778a31c761b2188c`. [Terminal result](result.edn) · [Publish receipt](evidence/publish.json)

The [portable run archive](calculator-run.zip) includes the journal under its native name, all indexed files, validated revisions, planning evidence, worker packets and acknowledgements. The packager added the brief, editorial guidance, rejected and corrected README files and earlier reports under `artifacts/documentation-context/`. Before Momotron indexed the run, the packager retained the raw ACP wire transcripts in the isolated workspace’s sibling observer directory and recorded their original digests and byte counts in `artifacts/transport-inventory.json`. Some original packet fields name absolute paths in the execution workspace. Use the relative paths in the archive to inspect the files on another machine.

```sh
unzip -q calculator-run.zip
run=calculator/runs/20261212-01
momotron graph verify "$run"
momotron graph inspect "$run"
momotron graph restore "$run" --dest restored-calculator
```

These commands ran against a freshly extracted ZIP. Verification found zero problems. Inspection found the closed `delivery` epic on mount `plan-r3`. Restore imported all 69 commands into an EDN store with a new identity. The restored epic trace and terminal result nodes matched the offline inspection. This demonstrates local export, inspection and recovery; an object-storage upload or a training-data export would be a separate application operation. [Verification](evidence/verify.json) · [Offline inspection](evidence/inspect.json) · [Restored graph](evidence/restore.json)

## Run this case in another workspace

With Momotron and its compatible PIM binding installed, start a new Git workspace, run `momotron init` and `momotron new calculator`, and put the [plan](plan.edn) at `.momotron/plans/calculator/plan.edn`. Copy the brief to the project root, the two guidance files to `.prosevoice/`, and the `code-review` and `prosevoice` directories to `.momotron/processes/`. The examples below use `momotron` for `uv run /path/to/momotron/scripts/momotron.py`. A fresh execution creates its own identities and evidence.

```sh
momotron graph binding
momotron plan start calculator --actor orchestrator
momotron graph plan-next calculator
```

Give each next packet to its assigned reviewer. Submit the returned JSON with `momotron graph plan-submit calculator --attempt "$attempt" --result "$reply"`. A `revision` packet lists the findings for `graph plan-revise`. Once `plan-next` reports `validated`, start execution and observe the case.

```sh
momotron graph execute calculator --workspace "$PWD"
momotron graph observe calculator
```

An open intervention carries its request ID, generation and allowed choices. Relay it to the authorized operator. A retry continues the same case after the operator answers. When all owners are closed and the controller has stopped, `momotron graph publish calculator --workspace "$PWD"` seals the local case record.
