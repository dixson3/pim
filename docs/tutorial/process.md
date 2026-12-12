# Process and BPMN: route a reviewed draft

An orchestrator agent asks a reviewer agent whether a particular draft is ready to publish. The publication procedure uses a subset of Business Process Model and Notation (BPMN). Start and end events mark the boundaries, tasks describe work, sequence flows connect steps and an exclusive gateway chooses one route. In the definition, `decision` has two outgoing routes. The reviewer agent supplies `outputs.route`. When the orchestrator completes the gateway, PIM selects the corresponding flow. [Publication definition](publication.edn)

Start at the checkout root. Instantiate the EDN process definition and freeze that instance into a fresh Ladybug store. `doc` commands take document paths. Subsequent `run` commands use the live store. Here you claim the review step as `reviewer` and supply a sample report that accepts the draft.

```bash
source docs/tutorial/setup.sh ladybug
"$PIM" --json doc instantiate "$ROOT/docs/tutorial/publication.edn" instance.edn
"$PIM" --json doc freeze instance.edn "$WORK/store"
r() { p --namespace reviews run "$@"; }
run=$(r start publish | jq -er '.data.run')
occurrence() { r ready "$run" | jq -er --arg step "publish/$1" '.data.actionable[] | select(.element == $step) | .occurrence'; }
inspect=$(occurrence inspect)
r claim "$inspect" --by reviewer
r complete "$inspect" --by reviewer --outputs '{"route":"accept"}'
```

Only the gateway can advance now. Complete it and verify that the publication task becomes actionable. The final run history records the skipped revision task.

```bash
decision=$(occurrence decision)
r claim "$decision"
r complete "$decision" | jq -e '.data.selection == "accept"'
publish=$(occurrence distribute)
r claim "$publish"
r complete "$publish"
r show "$run" | jq -e '.data | .status == "completed" and any(.occurrences[]; .element == "publish/revise" and .status == "skipped")'
```

Try the other path in a second run by sending `{"route":"revise"}`. Use `occurrence revise` after completing the gateway. The task's executor names the intended role. In an integration the orchestrator claims the available occurrence, sends the named draft and criteria to the worker agent, and collects the report. The worker can also be an external tool. The orchestrator records success with `run complete` or failure with `run fail`, then consults `run ready` again. [Executable calculator worker](../../examples/calculator/demo.py)

Mount revisions of a process into a store that already holds other work. Each mount name prefixes its aliases, and each mount records the definition's content digest. A run of the first revision keeps its definition when a second revision is mounted. Repeating a mount returns the existing nodes. A different definition under an existing name is refused, and nothing is written.

```bash
sed 's/"Review the draft"/"Review the draft twice"/' "$ROOT/docs/tutorial/publication.edn" > revised.edn
v1=$(p graph mount "$ROOT/docs/tutorial/publication.edn" --as publish-v1 | jq -er '.data.sha256')
first=$(r start 'publish-v1#publish' | jq -er '.data.run')
p graph mount revised.edn --as publish-v2 | jq -e '.data.status == "mounted"'
p graph mount "$ROOT/docs/tutorial/publication.edn" | jq -e --arg v1 "$v1" '.data | .status == "existing" and .name == "publish-v1" and .sha256 == $v1'
! p graph mount revised.edn --as publish-v1 > refused.json
jq -e '.error.code == "conflict"' refused.json
r show "$first" | jq -e '.data | .status == "running" and .process_key == "publish-v1#publish" and .definition_current'
p graph mounts | jq -e '[.data.mounts[].name] == ["publish-v1", "publish-v2"]'
```

Bind callers to runs with `run invoke`. Each (plan, owner, hook, generation) gets exactly one run, with its definition digest and parameters pinned. The plan below has two epics, and each gets its own run of the same definition. Repeating a request returns the existing run. Changing its parameters is refused. After a restart the orchestrator can use `run invocations` to find the existing review from its owning epic, or `run caller` to trace the review back to the epic.

```bash
printf '%s\n' '(pim {:format :pim/document :version 1 :role :definition :id "plan"}' \
  '  (namespace work {:app issue} (epic e1 {:title "First epic"}) (epic e2 {:title "Second epic"})))' > plan.edn
p graph mount plan.edn --as plan1 | jq -e '.data.status == "mounted"'
inv() { r invoke 'publish-v1#publish' --owner "$1" --owner-namespace work --hook review --params "$2"; }
one=$(inv 'plan1#e1' '{"draft":"a.md"}' | jq -er '.data.run')
two=$(inv 'plan1#e2' '{"draft":"a.md"}' | jq -er '.data.run')
test "$one" != "$two"
inv 'plan1#e1' '{"draft":"a.md"}' | jq -e --arg one "$one" '.data | .status == "existing" and .run == $one'
! inv 'plan1#e1' '{"draft":"b.md"}' > drift.json
jq -e '.error.code == "conflict" and (.error.message | contains("invocation_drift"))' drift.json
r invocations 'plan1#e1' --owner-namespace work | jq -e --arg one "$one" '[.data.invocations[].run] == [$one]'
r caller "$two" | jq -e '.data.binding | .hook == "review" and .plan == "plan1" and .generation == 1'
```

Each run reports one outcome. `succeeded` requires a success end and its declared output contract. `exception`, `cancelled` and `exhausted` never satisfy a success requirement. The first run above succeeded. Cancel another run, then mount a revision whose end declares an output contract. A completion that reports the wrong type is refused. The run's outcome records the output together with the attempt that produced it.

```bash
r show "$run" | jq -e '.data.outcome | .outcome == "succeeded" and .end == "publish/done"'
spare=$(r start publish | jq -er '.data.run')
r cancel "$spare" --reason "not needed" | jq -e '.data.outcome | .outcome == "cancelled" and .reason == "not needed"'
sed 's/(end done)/(end done {:outputs {:url {:type :string :from :distribute}}})/' "$ROOT/docs/tutorial/publication.edn" > contract.edn
p graph mount contract.edn --as contract | jq -e '.data.status == "mounted"'
c=$(r start 'contract#publish' | jq -er '.data.run')
co() { r ready "$c" | jq -er --arg s "contract#publish/$1" '.data.actionable[] | select(.element == $s) | .occurrence'; }
o=$(co inspect); r claim "$o"; r complete "$o" --outputs '{"route":"accept"}'
o=$(co decision); r claim "$o"; r complete "$o"
o=$(co distribute); r claim "$o"
! r complete "$o" --outputs '{"url":42}' > bad.json
jq -e '.error.code == "invalid_args" and (.error.message | contains("output_contract_violation"))' bad.json
r complete "$o" --outputs '{"url":"https://example.test/post"}' | jq -e '.data.outcome | .outcome == "succeeded" and .outputs.url.value == "https://example.test/post"'
```

Review until accepted without a cycle. [review-rounds.edn](review-rounds.edn) declares an article whose `review-loop` task allows three rounds by independent reviewers, and a one-step round process whose success end reports a `verdict`. `run repeat` reports each new revision of the subject. Each round is its own run. Use `run rounds OWNER --hook HOOK [--plan PLAN]` to inspect one plan's series. Pass `--plan` when the owner has no default plan. With independent review enabled, PIM checks the actor on the review claim against the actor that submitted the revision. In this example `editor` submits drafts and `alice` and `bob` identify reviewer agents. A revise verdict needs a new revision, and only a round on the latest revision can accept.

```bash
p graph mount "$ROOT/docs/tutorial/review-rounds.edn" --as rv | jq -e '.data.status == "mounted"'
art=$(r start 'rv#article' | jq -er '.data.run')
loop="$art:rv#article/review-loop"
r claim "$loop" --by editor
rounds() { r repeat 'rv#round' --owner "$loop" --hook review --subject "$1" --by editor; }
review() { r claim "$1:rv#round/review" --by "$2"; r complete "$1:rv#round/review" --by "$2" --outputs "{\"verdict\":\"$3\"}"; }
one=$(rounds draft-1 | jq -er '.data.current')
! r claim "$one:rv#round/review" --by editor > self.json
jq -e '.error.message | contains("reviewer_not_independent")' self.json
review "$one" alice revise
two=$(rounds draft-2 | jq -er '.data.current')
review "$two" bob accept
rounds draft-2 | jq -e '.data | .status == "accepted" and ([.rounds[].decision.decision] == ["continue", "accept"])'
r show "$art" | jq -e '.data.outcome | .outcome == "succeeded" and .outputs.subject.value == "draft-2"'
```

A series that only ever gets revise verdicts stops at its bound. The third revise verdict exhausts the series, and the article ends at its declared error end with outcome `exception`.

```bash
art=$(r start 'rv#article' | jq -er '.data.run')
loop="$art:rv#article/review-loop"
r claim "$loop" --by editor
for k in 1 2 3; do
  round=$(rounds "v$k" | jq -er '.data.current')
  review "$round" "reviewer-$k" revise
done
rounds v4 | jq -e '.data | .status == "exhausted" and (.rounds | length) == 3'
r show "$art" | jq -e '.data.outcome | .outcome == "exception" and .end == "rv#article/failed"'
```

Guard an issue's completion with process hooks. A guarded epic can start work as usual. It closes only after its sealed hooks have succeeded in the current generation and its children are closed. Reopening it starts a new generation, so it needs a new seal and new successful runs before it can close again.

```bash
w() { p --namespace work "$@"; }
w init --app issue > /dev/null
epic=$(w create 'Ship the article' --kind epic | jq -er '.data.node.id')
w node guard enable "$epic" | jq -e '.data.guarded'
w claim "$epic" | jq -e '.data.node.effective_status == "in_progress"'
! w close "$epic" > guarded.json
jq -e '.error.message | contains("no sealed hook set")' guarded.json
w node guard seal "$epic" --hook review --plan ship | jq -e '.data | .sealed and .plan == "ship"'
hook=$(r invoke 'rv#round' --owner "$epic" --owner-namespace work --hook review --plan ship | jq -er '.data.run')
! w node update "$epic" --status closed > pending.json
jq -e '.error.message | contains("is pending")' pending.json
r claim "$hook:rv#round/review" --by alice
r complete "$hook:rv#round/review" --by alice --outputs '{"verdict":"accept"}'
w node guard show "$epic" | jq -e '.data.closable'
w close "$epic" | jq -e '.data.node.status == "closed"'
w reopen "$epic" | jq -e '.data.node.props.hook_generation == 2'
w node guard show "$epic" | jq -e '.data | .closable == false and .sealed == false'
```
