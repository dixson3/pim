# Issues: release a draft after approval

An orchestrator agent needs to publish a draft after it has been written and approved. It discovers eligible work, claims the draft task, sends it to a writing agent and records the result. In this exercise you enter the commands for that handoff. Start at the checkout root. Create an explicit Ladybug store and bind its `work` namespace to the issue app. The setup script enters a new temporary directory and stops its owners on shell exit.

```bash
source docs/tutorial/setup.sh ladybug
i() { p --namespace work "$@"; }
i init --app "$(app_file issue)"
i prime | jq '.data | keys'
epic=$(i create 'Publish tutorial' --kind epic | id)
draft=$(i create 'Write draft' --parent "$epic" --priority p1 | id)
publish=$(i create 'Publish draft' --parent "$epic" --needs "$draft" | id)
```

`--parent` groups the tasks under an epic. `--needs` connects the dependent task to its prerequisite, so publishing waits for writing. Add human approval as a second prerequisite. Closing the draft records that the writing agent has finished. The next `ready` check shows publication still waiting. In the exercise `resolve ... --by reviewer` stands in for the named human approver's decision. After approval the orchestrator can claim publication and dispatch the publishing worker.

```bash
gate=$(i node create --kind gate --prop-str title=Approval \
  --prop 'gate={"composition":{"mode":"all"},"conditions":[{"id":"review","kind":"human","approver":"reviewer"}]}' | id)
i edge add "$publish" "$gate" --type blocks
ready() { i ready --explain | jq -r '.data.ready[].id'; }
test "$(ready | grep -Fx "$draft")" = "$draft"
i claim "$draft"
i close "$draft" --reason 'Draft complete'
i ready --explain | jq -e --arg id "$publish" 'all(.data.ready[]; .id != $id)'
i resolve "$gate" --condition review --by reviewer
test "$(ready | grep -Fx "$publish")" = "$publish"
i claim "$publish"
i close "$publish" --reason Published
i reopen "$publish"
i node update "$publish" --status deferred
i ready | jq -e --arg id "$publish" 'all(.data.ready[]; .id != $id)'
i node update "$publish" --status open
i close "$publish"
i close "$epic"
```

`ready` can include epics. Filter `.data.ready[] | select(.kind == "task")` when choosing tasks. `claim` is a separate write and refuses a blocked task with `conflict` and a `not_ready:` message that names the blockers. `unclaim ID` returns the calling actor's `in_progress` task to `open` and removes the assignee. `reopen` also removes the assignee. `close` sets `props.status` to `closed`, so it equals `effective_status`. For an explicit override, `node update` can change status and assignment directly. For example, `node update ID --status open --set assignee=null` releases a claim by resetting the status and removing the assignee (`KEY=null` removes the property). Closing both children leaves the epic open until you close it explicitly.

Restore the exported EDN graph in a separate owner environment. The backup preserves the store identity, so the restoration uses its own owner registry and runtime. Read the same ID from the restored store and confirm the closed state.

```bash
p graph export file:release.graph.edn
(
  export PIM_OWNER_STATE_DIR="$WORK/restore-state" PIM_OWNER_RUNTIME_DIR="$WORK/rr"
  restored() { "$PIM" --json --store "ladybug:$WORK/copy" "$@"; }
  trap 'restored owner stop --store-dir "$WORK/copy" --wait-ms 5000 >/dev/null' EXIT
  restored graph import file:release.graph.edn
  restored --namespace work node show "$publish" | jq -e '.data.node.status == "closed"'
)
```

`file:release.graph.edn` resolves relative to the current directory. `file:///absolute/path.edn` identifies an absolute local path. Use percent encoding for spaces and reserved characters. `ladybug:` selects the live store.
