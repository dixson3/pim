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
