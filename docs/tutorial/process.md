# Process and BPMN: route a reviewed draft

The process app supports a BPMN subset with start and end events, tasks, sequence flows and exclusive gateways. Open [publication.edn](publication.edn) to see the two outgoing routes from `decision`. The reviewer supplies `outputs.route`. The gateway selects the corresponding flow when its occurrence completes.

Start at the checkout root. Instantiate the EDN process definition and freeze that instance into a fresh Ladybug store. `doc` commands take document paths. Subsequent `run` commands use the live store.

```bash
source docs/tutorial/setup.sh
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

Try the other path in a second run by sending `{"route":"revise"}`. Use `occurrence revise` after completing the gateway. A task's executor describes who should do the work. A worker actually performs it and reports the attempt using `run complete` or `run fail`. See [the calculator worker](../../examples/calculator/demo.py) for an executable example.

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

Bind callers to runs with `run invoke`. Each (plan, owner, hook, generation) gets exactly one run, with its definition digest and parameters pinned. The plan below has two epics, and each gets its own run of the same definition. Repeating a request returns the existing run. Changing its parameters is refused. `run invocations` and `run caller` look the binding up from either side.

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
