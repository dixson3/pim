# How agents review a browser calculator patch

A user divides 6 by 0 and sees `Cannot divide by zero`. They change the divisor to 3 and press **Calculate** again. The same output now reads `2`. This behavior comes from two places in the shipped browser calculator. The arithmetic function `calculate` throws a `RangeError` for a zero divisor. The form’s submit handler catches the error, displays its message and writes the next successful answer into the same output. [Arithmetic function](../calculator/calculator.mjs) · [Form and submit handler](../calculator/index.html)

The candidate defects, revision identifiers and human decisions below are illustrative. The calculator, its tests and its two hooks are shipped examples. The separate test-suite hook produces the test agent’s report. The code-review hook takes that evidence into review and ends with a maintainer decision. [Calculator run guide](../calculator/README.md) · [Test-suite definition](../calculator/test-suite.edn) · [Code-review definition](code-review.edn) · [Review run guide](README.md)

![UML activity diagram showing the author agent, reviewers and human maintainer, with separate paths for failed checks and requested changes](code-review.svg)

## Dispatch a task

For each ready task, the orchestrator reads the mounted element’s `instructions`, resolves its `inputs` for this candidate and checks the returned `outputs` against the field descriptions, types and required flags. A string field can carry a report or a durable reference to it. The orchestrator gives each reader its own context and waits for the actual maintainer at the decision step. The calculator hook driver uses fixture responses to demonstrate these handoffs. [Dispatch commands](README.md#read-an-assignment-from-the-mounted-task) · [Calculator hook driver](../calculator/plan_demo.py)

The task field maps are an orchestrator convention. PIM records the JSON object supplied on task completion. A gateway reads `route` from its predecessor’s successful attempt. PIM also checks supplied values covered by a success end’s output contract and resolves the required outputs when that end is reached. Here the approval record must contain the string `revision` from `draft` and the string `decision_record` from `decision`. [Process runtime](../../crates/pim-app/src/process.rs) · [Run outcomes](../../docs/adr/0017-run-outcomes.md)

## Identify the candidate and check its evidence

At `draft`, the **author agent** identifies `calc-patch/v1`, the base revision and the changed lines in the submit handler. The author records the candidate as the string `revision` and gives the conformance reviewer its diff, the expected browser behavior and the applicable checks.

For the calculator’s `wire` ticket, the **test agent** (`tester` in the test-suite definition) tests the candidate bytes. The Node tests check addition, division and the type and message of the zero-divisor exception. The browser check submits the real form four times in one page. It expects `9` for addition, `2` for division, the error for division by zero, then `2` again after correcting the divisor. That last submission tests recovery with the old error still on screen. [Arithmetic tests](../calculator/calculator.test.mjs) · [Browser check and hook driver](../calculator/plan_demo.py)

At `conformance`, the **conformance reviewer agent** checks repository conventions and the evidence for the candidate’s applicable build, lint and test commands. Suppose v1’s handler leaves the old error visible after a valid submission. The arithmetic tests pass. The test agent records the failed browser assertion with the expected `2` and observed `Cannot divide by zero`. An unavailable browser would instead make the required evidence inconclusive.

In a standalone review, the conformance reviewer returns the command record in `evidence` and sets `route` to `revise`. The **orchestrator agent** completes `conformance-gate` (“Can substantive review begin?”). It accepts `pass` or `revise` and defaults to `revise`. At `correct`, the author agent repairs the handler, records `calc-patch/v2` as `replacement_revision` and attaches the disposition and rerun evidence. The v1 review ends at `incomplete` with outcome `exception`. The orchestrator agent starts a fresh review of v2.

In the calculator’s hook demonstration, the orchestrator agent checks the test-suite outcome *before* invoking code review. A failed suite leaves that ticket blocked at the test hook. On the passing path, the fixture records the successful suite’s run ID in `test_run` and sets `route` to `pass`. The orchestrator agent completes the gateway and dispatches the substantive review. [Hook driver](../calculator/plan_demo.py)

## Read the passing patch through its caller

At `review`, the **reviewer agent** traces v2 from the numeric inputs through `calculate` to the output assignment. Imagine v2 introduced a fallback that displays “No result” whenever the arithmetic result is falsy. The shipped test examples all return a nonzero answer or throw. They could pass even though the caller displays “No result” for the valid calculation `0 / 3`. The reviewer cites the candidate’s fallback and requests a regression assertion against the displayed output.

At `red-team`, the **independent reader agent** receives v2 and its test evidence without the first reviewer's conclusions. It reads the error and retry paths. Its question is whether a successful submission after a zero-divisor error can display *any* valid answer, including zero. It proposes the sequence `6 / 0` followed by `0 / 3` in the same form. The orchestrator agent gives the maintainer both readings and the test agent’s original report so the maintainer can see exactly what was exercised.

## The human maintainer decides on this revision

At `decision`, the **human maintainer** reviews the named candidate, the original evidence, `findings` from `review` and `independent_findings` from `red-team`. The maintainer gives an explicit `route` and a string `decision_record` containing or identifying the rationale and any requested changes. The orchestrator agent completes `decision-gate` (“Is this revision approved?”) using the human’s choice. Its routes are `approve` and `revise`, with `revise` as the default.

### Request revision

For v2, the maintainer records “Revise. Display a successful numeric zero, including on the submission immediately after an error.” At `rework` the author agent removes the fallback, returns `calc-patch/v3` as `replacement_revision` and records the disposition and regression evidence against the findings. The test agent can demonstrate that the output changes from `Cannot divide by zero` to `0` on that candidate.

The v2 run ends at `revision-required` with outcome `exception`. The orchestrator agent starts fresh runs for the new evidence and review of v3.

### Approve

After the test agent verifies the original browser examples and the new recovery case on v3, both reviewer agents read v3. The maintainer accepts it and supplies `{"route":"approve","decision_record":"calc-review/v3"}`.

The `approved` end records `succeeded` and exposes `revision = calc-patch/v3` from `draft` and `decision_record = calc-review/v3` from `decision`. The calculator coordinator can use a satisfied review hook and satisfied test hook when closing the ticket. Merging the candidate is a separate maintainer action.

## Skill sources

Yoshiko Flow’s Reviewer-Python reads a helper script against conventions and traces failure behavior, attaching a location and recommendation to each concern. The example applies that method to a candidate diff. Its conformance agent uses the run-and-report distinction in `yf-change-validation` between passed commands, failed commands and an inconclusive check. The `ref` on `conformance` gives the HTTPS URI of the validation helper at the skill’s pinned commit. The conformance agent runs it in that skill’s checkout. After mounting, `pim ref list ELEMENT_ID` lists the helper alongside its role. The worker instructions in the definition also apply to repositories with their own check commands. [Reviewer-Python](https://github.com/dixson3/yoshiko-flow/blob/2ccce5b0559c36f8c56b4680d6f9c6325810814c/skills/yf-skill-authoring/agents/reviewer-python.md#evaluate) · [Change validation](https://github.com/dixson3/yoshiko-flow/blob/2ccce5b0559c36f8c56b4680d6f9c6325810814c/skills/yf-change-validation/SKILL.md#run-and-report-semantics)

## Full process definition

[code-review.edn](code-review.edn)

```clojure
(pim
  {:format :pim/document :version 1 :role :definition :id "code-review"}
  (namespace reviews {:app process}
    (process code-review
      {:title
        "Agents review one proposed code change for a maintainer
        decision"}
      (start begin)

      (task draft
        {:title
          "Author agent identifies the candidate diff, base revision,
          intended behavior and applicable checks"
         :executor {:kind :agent :role "author"}
         :instructions
          "Identify the exact candidate and base you want reviewed. Make
          the diff retrievable against that base. State the intended
          observable change, its acceptance criteria and the checks that
          exercise them. Identify the repository conventions that apply.
          Give the orchestrator enough information to reproduce the
          comparison and dispatch both readers on the same bytes."
         :inputs
          {:candidate
            {:type :string :required true
             :description
              "Proposed code change and its base, supplied by the
              author or change owner."}
           :request
            {:type :string :required true
             :description
              "Requested behavior and any acceptance criteria or
              constraints."}}
         :outputs
          {:revision
            {:type :string :required true
             :description
              "Immutable identifier for the candidate bytes under
              review."}
           :base
            {:type :string :required true
             :description
              "Immutable revision used as the comparison base."}
           :diff
            {:type :string :required true
             :description
              "Patch or reproducible comparison of base and revision."}
           :intent
            {:type :string :required true
             :description
              "Expected behavior through the caller and acceptance
              criteria."}
           :checks
            {:type :string :required true
             :description
              "Applicable repository conventions and build, lint and
              test commands with their scope."}}})

      (task conformance
        {:title
          "Conformance reviewer agent inspects repository conventions
          and records results of the applicable build, lint and test
          checks"
         :executor {:kind :agent :role "conformance-reviewer"}
         :instructions
          "Compare the diff with the applicable conventions. For each
          required check use a report tied to this revision or run it on
          these bytes. Record the command, exit status and relevant
          output. Report the first failing command and any checks left
          unrun. Treat missing tools or unverifiable results as
          inconclusive. Return pass only when the conventions and all
          required checks pass. Otherwise return revise, with the
          location and fix or missing evidence. Leave edits to the
          author."
         :inputs
          {:revision
            {:type :string :required true
             :description "Candidate identifier from draft."}
           :diff
            {:type :string :required true
             :description
              "Retrievable base-to-candidate comparison from draft."}
           :checks
            {:type :string :required true
             :description
              "Applicable conventions and checks from draft."}
           :test_run
            {:type :string :required false
             :description
              "Existing suite run for these candidate bytes, if
              available."}}
         :outputs
          {:route
            {:type :string :required true
             :description
              "pass opens substantive review. revise sends the
              candidate to correct."}
           :evidence
            {:type :string :required true
             :description
              "Revision-bound convention results and command records,
              including failures or gaps."}
           :test_run
            {:type :string :required false
             :description
              "Reference to the original suite run used as
              evidence."}}})

      (ref conformance
        "https://github.com/dixson3/yoshiko-flow/blob/2ccce5b0559c36f8c56b4680d6f9c6325810814c/skills/yf-change-validation/scripts/change_validation.py"
        {:role "helper-script"})

      (exclusive-gateway conformance-gate
        {:title "Can substantive review begin?"
         :outcomes [:pass :revise]
         :default :revise})

      (task correct
        {:title
          "Author agent resolves failed or inconclusive checks and
          records the replacement candidate and evidence"
         :executor {:kind :agent :role "author"}
         :instructions
          "Use the check record to reproduce each failure or identify
          the missing prerequisite. Correct the candidate or restore the
          check environment, then rerun the affected checks against the
          bytes you hand back. Record the change, results and any
          unresolved gap. Supply the revision for a fresh review when
          the current run ends at incomplete."
         :inputs
          {:revision
            {:type :string :required true
             :description "Candidate sent back by conformance."}
           :checks
            {:type :string :required true
             :description "Conventions and commands from draft."}
           :evidence
            {:type :string :required true
             :description
              "Conformance record with the failures or inconclusive
              checks to address."}}
         :outputs
          {:replacement_revision
            {:type :string :required true
             :description
              "Immutable candidate for the next run, retained if only
              the evidence changed."}
           :disposition
            {:type :string :required true
             :description
              "Resolution or outstanding status of each failed or
              inconclusive check."}
           :evidence
            {:type :string :required true
             :description
              "Rerun commands and results linked to the returned
              revision, including remaining gaps."}}})

      (end incomplete {:result :exception})

      (task review
        {:title
          "Reviewer agent traces changed behavior through callers,
          examines compatibility and ties findings to lines and tests"
         :executor {:kind :agent :role "reviewer"}
         :instructions
          "Read the candidate without editing. Trace changed behavior
          from public entry points through real callers. Compare
          intended and actual results for supported inputs and existing
          data. Examine hidden caller assumptions, unnecessary
          abstraction and failure reporting. Check what the tests
          actually assert. For each concern give severity (high blocks
          approval, medium needs discussion, low is optional), location,
          consequence, evidence and a specific fix or test. Distinguish
          observed results from predictions and state any coverage gaps.
          Return an explicit conclusion even if you find no concerns."
         :inputs
          {:revision
            {:type :string :required true
             :description "Immutable candidate from draft."}
           :diff
            {:type :string :required true
             :description
              "Base-to-candidate comparison and access to callers."}
           :intent
            {:type :string :required true
             :description
              "Expected behavior and acceptance criteria from draft."}
           :evidence
            {:type :string :required true
             :description
              "Candidate-specific conformance results and original
              check evidence."}}
         :outputs
          {:findings
            {:type :string :required true
             :description
              "Revision-specific review with caller traces, located
              findings, recommendations and coverage gaps."}}})

      (task red-team
        {:title
          "Independent reader agent checks the diff for unsupported
          assumptions about errors, retries and partial writes"
         :executor {:kind :agent :role "independent-reader"}
         :instructions
          "Work read-only in a fresh context with the candidate, intent
          and original check evidence. Trace an error and a subsequent
          retry through the caller. Where state or external I/O changes,
          examine partial completion, repeated writes and visible
          errors. Compare plausible failure sequences with actual
          assertions. Record the location, expected and observed or
          predicted outcome, severity and a recommended fix or
          discriminating test for each concern. If no concern holds,
          return the paths you checked and remaining uncertainty."
         :inputs
          {:revision
            {:type :string :required true
             :description
              "Same immutable candidate examined by the first reader."}
           :diff
            {:type :string :required true
             :description
              "Base-to-candidate comparison and access to callers."}
           :intent
            {:type :string :required true
             :description
              "Expected behavior and acceptance criteria from draft."}
           :evidence
            {:type :string :required true
             :description
              "Original revision-bound command and test evidence,
              excluding the first reader's findings and conversation."}}
         :outputs
          {:independent_findings
            {:type :string :required true
             :description
              "Independent failure-path analysis with located
              evidence, recommendations and residual uncertainty."}}})

      (task decision
        {:title
          "Human maintainer decides whether to approve the candidate
          diff and records the supporting evidence"
         :executor {:kind :human :role "maintainer"}
         :instructions
          "Decide on this exact revision. Inspect the diff and original
          check record alongside both independent reports. Resolve
          high-severity concerns before approval, discuss medium
          concerns and record the disposition of remaining risks. Choose
          approve or revise yourself. Record the candidate, choice,
          rationale, evidence and any requested changes in a decision
          the orchestrator can return verbatim or by durable reference."
         :inputs
          {:revision
            {:type :string :required true
             :description
              "Candidate on which the maintainer must decide."}
           :diff
            {:type :string :required true
             :description "Base-to-candidate comparison."}
           :intent
            {:type :string :required true
             :description "Expected behavior and acceptance criteria."}
           :evidence
            {:type :string :required true
             :description
              "Original command and test evidence for this revision."}
           :findings
            {:type :string :required true
             :description "Report returned by review."}
           :independent_findings
            {:type :string :required true
             :description "Separate report returned by red-team."}}
         :outputs
          {:route
            {:type :string :required true
             :description
              "Maintainer's explicit choice of approve or revise."}
           :decision_record
            {:type :string :required true
             :description
              "Maintainer's decision with rationale and supporting
              evidence, or a durable reference to it."}}})

      (exclusive-gateway decision-gate
        {:title "Is this revision approved?"
         :outcomes [:approve :revise]
         :default :revise})

      (task rework
        {:title
          "Author agent prepares the amended patch, addresses findings
          and records the replacement revision and test evidence"
         :executor {:kind :agent :role "author"}
         :instructions
          "Use the maintainer's requested changes and both reports to
          amend the candidate. Map each requested change to the patch
          and a check, and record any outstanding item. Identify the
          replacement revision and attach results for its bytes. Return
          the handoff for a fresh review after revision-required.
          Approval belongs to the maintainer of that new review."
         :inputs
          {:revision
            {:type :string :required true
             :description
              "Candidate the maintainer returned for revision."}
           :decision_record
            {:type :string :required true
             :description
              "Recorded maintainer rationale and requested changes."}
           :findings
            {:type :string :required true
             :description
              "First reader's located findings and suggested tests."}
           :independent_findings
            {:type :string :required true
             :description
              "Independent reader's failure paths and suggested
              tests."}}
         :outputs
          {:replacement_revision
            {:type :string :required true
             :description
              "Immutable amended candidate for the next review."}
           :disposition
            {:type :string :required true
             :description
              "Resolution or outstanding status of each requested
              change."}
           :evidence
            {:type :string :required true
             :description
              "Commands, regression cases and results for the
              amended revision."}}})

      (end approved
        {:outputs
          {:revision {:type :string :from :draft}
           :decision_record {:type :string :from :decision}}})

      (end revision-required {:result :exception})
      (sequence-flow start-draft begin draft)
      (sequence-flow check-draft draft conformance)
      (sequence-flow route-check conformance conformance-gate)
      (sequence-flow open-review conformance-gate review
        {:outcome :pass})
      (sequence-flow correct-gaps conformance-gate correct
        {:outcome :revise})
      (sequence-flow repeat-check correct incomplete)
      (sequence-flow challenge-revision review red-team)
      (sequence-flow collect-findings red-team decision)
      (sequence-flow route-decision decision decision-gate)
      (sequence-flow accept-revision decision-gate approved
        {:outcome :approve})
      (sequence-flow address-findings decision-gate rework
        {:outcome :revise})
      (sequence-flow request-review rework revision-required))))
```
