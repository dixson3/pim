# How agents review a plan revision

The operator wants a browser calculator that shows `Cannot divide by zero` when a user submits `6 / 0`. If the user changes the divisor to 3 and submits again, the same output must show `2`. The planner needs to specify what the arithmetic function must do and what someone at the form must see. [Calculator plan](../calculator/calculator-plan.edn) · [Browser example](../calculator/README.md)

The v1, v2 and v3 plans and their review findings below are illustrative revisions of those requirements. [Process definition](plan-review.edn) · [Run guide](README.md)

![UML activity diagram of the planner, reviewers and operator handling one plan revision, including both revision paths](plan-review.svg)

## What the host supplies

The host gives the planner a reference to the operator’s requirements in `review_brief` and the proposed plan in `candidate_plan`. It resolves artifact references for each executor, supplies the `:inputs` listed on that task, and records the executor’s `:outputs` with the producing attempt. The task field types, required flags and descriptions specify this host agreement. The host handles task-field validation and delivery. PIM uses the recorded `route` when the orchestrator completes a gateway and resolves the output references declared on the approved end.

Keep reports tied to the exact revision examined. In the example, names such as `calc-reviews/v1/substantive` identify retrievable artifacts in the host’s review store. Finding IDs let the next reader follow an issue from the original observation through correction or an operator decision.

## From the request to a reviewable plan

### The planner agent identifies the draft

At `draft`, the planner records `revision = calc-plan/v1` and gives the reviewer that exact plan, the operator’s objective, dependencies and acceptance criteria.

Item A defines the `RangeError` from `calculate` when the divisor is zero. Item B supplies the labeled inputs, operation selector, Calculate button and live result output. Item C connects the submit handler to A and B and specifies how to test the interaction. A and B can proceed independently. C needs both.

### The reviewer agent assesses the proposed work

At `review`, the reviewer follows the steps as if assigned to implement them.

In v1, item C says “check the error” and names only a function test. The test can verify that A throws the right exception even if C never catches it and the page keeps showing the old result. The reviewer records finding R1 against C, cites the missing assertion about the displayed message and returns `review_findings = calc-reviews/v1/substantive`. The host gives the conformance reviewer that report, the brief and the same v1 revision.

### The conformance reviewer agent checks the plan’s structure

At `conformance`, this agent checks scope coverage, dependency order, required gates and testable criteria.

Here C lacks a measurable browser check. The agent records the failed acceptance check and its link to R1, then returns `{"route":"revise","conformance_report":"calc-reviews/v1/conformance"}`. The orchestrator agent completes `conformance-gate`, whose question is “Is this plan ready for independent challenge?” Its two routes are `pass` and `revise`, with `revise` as the default.

### The planner agent recovers from a conformance failure

At `correct`, the planner names the replacement `calc-plan/v2`. C now requires the test agent to submit `6 / 0`, see `Cannot divide by zero`, change the divisor to 3 and see `2` on the same page. The planner reads the brief, v1 and both review reports, then records the new assertions alongside the findings they address. The correction attempt returns `{"replacement_revision":"calc-plan/v2","disposition":"calc-changes/v1-to-v2"}`.

The run ends at `incomplete` with outcome `exception`. The orchestrator agent links a fresh run for v2 to this one. The host supplies the original brief, `candidate_plan = calc-plan/v2` and `prior_disposition = calc-changes/v1-to-v2` to the new draft. The reviewers examine v2. Once the required checks pass, the conformance reviewer returns `{"route":"pass","conformance_report":"calc-reviews/v2/conformance"}`.

## From independent challenge to an operator decision

At `red-team`, the independent reader agent receives v2, the objective and the acceptance criteria in a fresh context. The host supplies only `review_brief` and `revision` so the reader can form a separate judgment.

The reader finds a conflict. In this illustrative v2, B says the form disables Calculate after an arithmetic error until the page reloads. C requires another submission on that same page. A test agent following both instructions could never reach C’s last assertion. The reader cites B and C in finding T1, describes the blocked second submission and returns `challenge_report = calc-reviews/v2/challenge`. Running the browser test belongs to implementation.

At `decision`, the **human operator** receives the brief, the named revision and the three reports referenced by `review_findings`, `conformance_report` and `challenge_report`. The operator decides whether to approve **this plan revision**, records a disposition for each finding and supplies a string `decision_record` with the route.

The orchestrator agent completes `decision-gate` (“Is this revision approved?”) using that recorded choice. The available routes are `approve` and `revise`, with `revise` as the default.

### Request revision

The operator records “Revise v2. Keep Calculate available after a division error so the user can correct the divisor and submit again.” The operator returns `{"route":"revise","decision_record":"calc-decisions/v2"}`. At `rework` the planner reads this decision with v2, the brief and all three reports. The planner amends B, links T1 to the corrected item, and records how each other finding was handled. The attempt returns `{"replacement_revision":"calc-plan/v3","disposition":"calc-changes/v2-to-v3"}`.

This run ends at `revision-required` with outcome `exception`. The orchestrator agent opens a fresh run with the same brief and supplies the rework outputs to its draft as `candidate_plan` and `prior_disposition`.

### Approve

After v3 passes the same review, the operator accepts the corrected criteria and retains a nonblocking wording suggestion for the implementer. The operator supplies `{"route":"approve","decision_record":"calc-decisions/v3"}`.

The `approved` end records `succeeded` and exposes two strings, `revision = calc-plan/v3` from the draft and `decision_record = calc-decisions/v3` from the human decision. The implementer can retrieve the exact approved plan and its dispositions.

## Skill sources

Yoshiko Flow’s `yf-plan` places a mechanical conformance check before adversarial review and reserves approval for the operator. Momotron’s plan-validation reviewer and red-team agent read a named revision, attach severity to specific findings and retain nonblocking notes. This EDN puts substantive review immediately after the draft. Its two correction paths each close the current run. [yf-plan review](https://github.com/dixson3/yoshiko-flow/blob/2ccce5b0559c36f8c56b4680d6f9c6325810814c/skills/yf-plan/SKILL.md#review) · [Momotron plan and review](https://github.com/dixson3/momotron/blob/70fefd130460f506371cd7ad6f85862ba79305a8/skills/momotron/SKILL.md#plan-and-review) · [Plan reviewer](https://github.com/dixson3/momotron/blob/70fefd130460f506371cd7ad6f85862ba79305a8/skills/momotron/graph/processes/plan-validation/agents/reviewer.md) · [Plan red-team](https://github.com/dixson3/momotron/blob/70fefd130460f506371cd7ad6f85862ba79305a8/skills/momotron/graph/processes/plan-validation/agents/red-team.md)

## Full process definition

[plan-review.edn](plan-review.edn)

```clojure
(pim
  {:format :pim/document :version 1 :role :definition :id "plan-review"}
  (namespace reviews {:app process}
    (process plan-review
      {:title
        "Agents review one plan revision for an operator decision"}
      (start begin)

      (task draft
        {:title
          "Planner agent identifies the plan revision, objective,
          dependencies and measurable acceptance criteria"
         :executor {:kind :agent :role "planner"}
         :instructions
          "Prepare the exact candidate the reviewers will read. Give
          each work item a stable label, name its prerequisites, and tie
          its proposed result to an observable acceptance check from the
          review brief. For a resubmission, open the supplied
          replacement and check its correspondence to the prior
          dispositions. Freeze the candidate under a retrievable
          revision ID before handing it to the reviewer."
         :inputs
          {:review_brief
            {:type :string :required true
             :description
              "Host reference to the operator's objective, scope,
              constraints and required gates."}
           :candidate_plan
            {:type :string :required true
             :description
              "Host reference to the proposed plan, or the
              replacement_revision from the previous run."}
           :prior_disposition
            {:type :string :required false
             :description
              "Previous correction or rework disposition for a
              resubmission, including finding IDs and changed items."}}
         :outputs
          {:revision
            {:type :string :required true
             :description
              "Immutable reference to the exact plan under review,
              including labeled items, dependencies and acceptance
              checks."}}})

      (task review
        {:title
          "Reviewer agent assesses whether the steps can meet the
          objective and cites blocking gaps by plan item"
         :executor {:kind :agent :role "reviewer"}
         :instructions
          "Trace the brief from each requested outcome through its
          proposed work items to the evidence of completion. Follow the
          dependencies as an implementer would. Where the steps could
          all succeed while the objective still fails, give the
          counterexample and the check or change needed. Record findings
          with distinct IDs, severity, item references and rationale.
          Record the checks examined even if you find no gaps."
         :inputs
          {:review_brief
            {:type :string :required true
             :description
              "Host reference to the operator's objective, scope,
              constraints and required gates."}
           :revision
            {:type :string :required true
             :description
              "Immutable plan reference recorded by draft."}}
         :outputs
          {:review_findings
            {:type :string :required true
             :description
              "Reference to the substantive review for this
              revision, with item-level findings and explicit
              coverage."}}})

      (task conformance
        {:title
          "Conformance reviewer agent checks scope coverage, dependency
          order, required gates and testable acceptance criteria"
         :executor {:kind :agent :role "conformance-reviewer"}
         :instructions
          "Check each scoped requirement against a labeled item, verify
          prerequisite order and required gates, and confirm that each
          acceptance criterion specifies observable evidence. Reconcile
          the substantive review with those checks. Record each check
          and its evidence, identifying structural gaps by finding ID
          and item. Select revise when a required check fails or lacks
          evidence. Select pass when all required checks are supported
          and carry any outstanding substantive findings forward to the
          operator."
         :inputs
          {:review_brief
            {:type :string :required true
             :description
              "Host reference defining scope, constraints and required
              gates."}
           :revision
            {:type :string :required true
             :description "Immutable plan reference recorded by draft."}
           :review_findings
            {:type :string :required true
             :description
              "Reference to the substantive review produced by review
              for this revision."}}
         :outputs
          {:route
            {:type :string :required true
             :description "Conformance gate choice, pass or revise."}
           :conformance_report
            {:type :string :required true
             :description
              "Reference to the revision-specific checks, evidence,
              open finding IDs and reasons for the route."}}})

      (exclusive-gateway conformance-gate
        {:title "Is this plan ready for independent challenge?"
         :outcomes [:pass :revise]
         :default :revise})

      (task correct
        {:title
          "Planner agent corrects the plan structure and records the
          replacement plan revision"
         :executor {:kind :agent :role "planner"}
         :instructions
          "Read the failed checks alongside the substantive findings.
          Amend the cited items so that a reviewer can verify each
          missing prerequisite, gate or acceptance check against the
          brief. Save the amended plan under a new immutable reference.
          Record each finding ID, its disposition, the replacement item
          and evidence for the change, or the reason it remains open.
          Supply both artifacts for a fresh review."
         :inputs
          {:review_brief
            {:type :string :required true
             :description
              "Host reference to the requirements governing the
              correction."}
           :revision
            {:type :string :required true
             :description
              "Draft reference for the revision that failed
              conformance."}
           :review_findings
            {:type :string :required true
             :description
              "Reference to the substantive review of that plan."}
           :conformance_report
            {:type :string :required true
             :description
              "Reference to the failed checks and their plan item
              evidence."}}
         :outputs
          {:replacement_revision
            {:type :string :required true
             :description
              "Immutable amended plan reference for the next draft's
              candidate_plan."}
           :disposition
            {:type :string :required true
             :description
              "Reference to the change record linking both revisions
              and reconciling review and conformance findings for
              the next draft."}}})

      (end incomplete {:result :exception})

      (task red-team
        {:title
          "Independent reader agent checks the plan for conflicting
          criteria, hidden assumptions and missing failure paths"
         :executor {:kind :agent :role "independent-reader"}
         :instructions
          "Read the exact plan and brief in a fresh context. Try to
          construct a sequence of events in which two items conflict, a
          prerequisite is unavailable, or a failure prevents recovery.
          Work through the predicted behavior using the cited items and
          criteria. Give each finding a distinct ID, severity, concrete
          counterexample and evidence that would resolve it. If no
          counterexample holds, record the scenarios examined."
         :inputs
          {:review_brief
            {:type :string :required true
             :description
              "Host reference to the same objective, constraints and
              required gates the plan must satisfy."}
           :revision
            {:type :string :required true
             :description
              "Draft reference to the exact plan, including its
              acceptance criteria."}}
         :outputs
          {:challenge_report
            {:type :string :required true
             :description
              "Reference to the independent scenarios and findings
              for this revision, for the operator's decision."}}})

      (task decision
        {:title
          "Human operator decides whether to approve this plan revision
          and records finding dispositions"
         :executor {:kind :human :role "operator"}
         :instructions
          "Decide whether you authorize implementation of the identified
          revision. Inspect the plan against the brief and consider
          findings from all three reports. Record a disposition and
          reason for every finding ID, including any accepted risk or
          deferred suggestion. Choose approve if you authorize this
          revision as written. Choose revise if it needs changes and
          specify what evidence would satisfy each requested change.
          Record your identity, revision and choice with those
          dispositions."
         :inputs
          {:review_brief
            {:type :string :required true
             :description
              "Host reference to the operator's objective and
              requirements."}
           :revision
            {:type :string :required true
             :description
              "Draft reference identifying the candidate for this
              decision."}
           :review_findings
            {:type :string :required true
             :description
              "Reference to the substantive review and its item-level
              findings."}
           :conformance_report
            {:type :string :required true
             :description
              "Reference to the conformance checks, evidence and
              outstanding findings."}
           :challenge_report
            {:type :string :required true
             :description
              "Reference to the independent reader's scenarios and
              findings."}}
         :outputs
          {:route
            {:type :string :required true
             :description
              "Operator's decision gate choice, approve or revise."}
           :decision_record
            {:type :string :required true
             :description
              "Immutable reference to the operator's decision,
              revision, finding dispositions and any required
              changes."}}})

      (exclusive-gateway decision-gate
        {:title "Is this revision approved?"
         :outcomes [:approve :revise]
         :default :revise})

      (task rework
        {:title
          "Planner agent revises the plan and records a disposition for
          each finding against the new revision"
         :executor {:kind :agent :role "planner"}
         :instructions
          "Use the operator's recorded decision to identify the required
          changes. Compare the cited evidence in the three reports with
          the affected plan items. Amend the plan to meet the operator's
          criteria and publish a new immutable revision. Map every
          finding ID to the operator's disposition and the replacement
          item or reason for deferral. Identify anything still
          unresolved so the next reviewers can test it."
         :inputs
          {:review_brief
            {:type :string :required true
             :description
              "Host reference to the requirements that still govern the
              amended plan."}
           :revision
            {:type :string :required true
             :description
              "Draft reference identifying the plan the operator asked
              to revise."}
           :review_findings
            {:type :string :required true
             :description
              "Reference to the substantive findings considered in the
              decision."}
           :conformance_report
            {:type :string :required true
             :description
              "Reference to the conformance evidence considered in the
              decision."}
           :challenge_report
            {:type :string :required true
             :description
              "Reference to the independent findings considered in the
              decision."}
           :decision_record
            {:type :string :required true
             :description
              "Reference to the operator's dispositions, required
              changes and evidence requested."}}
         :outputs
          {:replacement_revision
            {:type :string :required true
             :description
              "Immutable amended plan reference for the next draft's
              candidate_plan."}
           :disposition
            {:type :string :required true
             :description
              "Reference to the change record linking the old and
              replacement revisions, decision and per-finding
              responses."}}})

      (end approved
        {:outputs
          {:revision {:type :string :from :draft}
           :decision_record {:type :string :from :decision}}})

      (end revision-required {:result :exception})
      (sequence-flow start-draft begin draft)
      (sequence-flow review-draft draft review)
      (sequence-flow check-plan review conformance)
      (sequence-flow route-check conformance conformance-gate)
      (sequence-flow open-challenge conformance-gate red-team
        {:outcome :pass})
      (sequence-flow correct-gaps conformance-gate correct
        {:outcome :revise})
      (sequence-flow repeat-check correct incomplete)
      (sequence-flow collect-findings red-team decision)
      (sequence-flow route-decision decision decision-gate)
      (sequence-flow accept-revision decision-gate approved
        {:outcome :approve})
      (sequence-flow address-findings decision-gate rework
        {:outcome :revise})
      (sequence-flow request-review rework revision-required))))
```
