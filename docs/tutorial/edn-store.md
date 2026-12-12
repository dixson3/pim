# EDN file stores

An orchestrator agent that resumes a release needs to know whether the release notes are finished and publication is ready. An `edn:` store keeps a journal on disk. Each client reads the committed graph into memory, and a write appends a command to the journal. In this exercise you claim and close the notes task, check that publication becomes eligible, then export, inspect and restore the graph.

Start at the checkout root in a fresh Bash shell. The setup enters an empty directory outside Git. Run `init` without a store locator to create the default journal.

```bash
source docs/tutorial/setup.sh
journal=.pim/store.edn
log=.pim/store-log.edn
forms() { grep -c "^($1 " "$2" || true; }
p init --app issue | jq -e '.data.bound'
first=$(p create 'Write the release notes' | id)
second=$(p create 'Publish the release' --needs "$first" | id)
p ready --explain | jq -e '.data.ready | length == 1'
```

The default journal is inline. Its first line is the header, and each later line is one committed command. `pim init` wrote a project-relative locator to `.pim/pim.json`. Later commands in this directory and its children use the same store.

```bash
grep -q '^(pim .*:log :inline' "$journal"
test ! -e "$log"
test "$(forms command "$journal")" -eq 6
jq -e '.store == "edn:.pim/store.edn"' .pim/pim.json
"$PIM" --json node list | jq -e '.data.count == 2'
```

## Journal to a sidecar log

`--sidecar-log` sends a command, and every later one, to `.pim/store-log.edn`. The store file stays as it was. A sidecar that exists is always read after the store file and receives new commands, so the option is needed only once.

```bash
cp "$journal" before.edn
p claim "$first" --sidecar-log | jq -e '.data.node.effective_status == "in_progress"'
p close "$first" --reason 'notes written' | jq -e '.data.node.status == "closed"'
cmp "$journal" before.edn
test "$(forms command "$log")" -eq 2
p ready | jq -e --arg id "$second" '.data.ready[0].id == $id'
```

A store created with `pim init --sidecar-log` records `:log :sidecar` in its header, and its store file never holds a command.

```bash
mkdir side
s() ( cd side && "$PIM" --json --store edn:plan.edn "$@"; )
s init --app issue --sidecar-log | jq -e '.data.bound'
s create 'Draft the plan' | jq -e '.ok'
test "$(wc -l < side/plan.edn)" -eq 1
grep -q ':log :sidecar' side/plan.edn
test "$(forms command side/plan-log.edn)" -eq 5
```

Nothing in the store file records that a sidecar exists. Deleting the sidecar discards the commands in it.

## Compress to the current state

`pim compress` rewrites the store file as its current state: the header, one `record` per node and a `snapshot`. It removes the sidecar. Reads answer exactly as before. The history is gone: the individual events, who wrote each one and the command boundaries. Keep a copy of the files when you need an audit trail.

```bash
p node list > before.json
p compress | jq -e '.data.commands == 8 and .data.sidecar_removed'
test "$(forms command "$journal")" -eq 0
test "$(forms snapshot "$journal")" -eq 1
test ! -e "$log"
p node list > after.json
cmp before.json after.json
```

The next command chains from the snapshot. `--compress-on-close` compresses after each successful command, so the file always holds the state alone. `pim compress --log sidecar` also changes where later commands go.

```bash
p reopen "$first" | jq -e '.data.node.status == "open"'
test "$(forms command "$journal")" -eq 1
p comment "$first" 'Reopened for one more section' --compress-on-close | jq -e '.ok'
test "$(forms command "$journal")" -eq 0
p compress --log sidecar | jq -e '.data.log == "sidecar"'
p close "$first" --reason 'done again' | jq -e '.ok'
test "$(forms command "$log")" -eq 1
```

## Export, inspect and restore

Export the compressed store above, including the close command in its sidecar. `graph export` copies both files together under a shared lock. The portable archive contains the snapshot and all retained commands through the reported `head`. Read the archive offline and restore it into a fresh EDN store.

```bash
p graph export file:notes.graph.edn | jq -e '.data.head and .data.store_id and .data.journal_id'
"$PIM" --json --store "offline:$WORK/notes.graph.edn" node show "$first" | jq -e '.data.node.status == "closed"'
"$PIM" --json --store "edn:$WORK/restored.edn" graph import file:notes.graph.edn | jq -e '.ok'
"$PIM" --json --store "edn:$WORK/restored.edn" node show "$second" | jq -e --arg id "$second" '.data.node.id == $id'
```

Reopen the notes task in the live store. Both `edn:` and `offline:` can read the edit from the live file. Opening the archive again still shows the task closed at the exported head.

```bash
p reopen "$first" | jq -e '.data.node.status == "open"'
p node show "$first" | jq -e '.data.node.status == "open"'
"$PIM" --json --store "offline:$WORK/$journal" node show "$first" | jq -e '.data.node.status == "open"'
"$PIM" --json --store "offline:$WORK/notes.graph.edn" node show "$first" | jq -e '.data.node.status == "closed"'
```

Each `offline:` CLI invocation reads the files again. A Python or Node `Pim` handle opened on `offline:` keeps its in-memory view until you open another handle. When the source is a live EDN file, offline inspection reads it and any sidecar without taking a lock. A complete command can already be readable while its writer is still syncing it to disk.

If your orchestrator needs several answers from one committed head, open a read session on `edn:` in Python or Node. It holds the shared lock only while copying the files. A writer can commit or compact while you query the captured graph. [Python example](../../crates/pim-py/README.md#reading-one-committed-edn-view) · [Node example](../../crates/pim-node/README.md#repeatable-reads-from-an-edn-store)

## Import a Ladybug export

`graph import` with an `edn:` destination creates a new store file from a `pim graph export` of a `ladybug:` store. Events, command boundaries, identifiers, actors and timestamps are kept. The store id is new. The destination must not exist.

```bash
ladybug init --app issue > /dev/null
task=$(ladybug create 'Carry this over' | id)
ladybug close "$task" --reason shipped > /dev/null
ladybug graph export file:team.graph.edn | jq -e '.ok'
i() { "$PIM" --json --store "edn:$WORK/team.edn" "$@"; }
i graph import file:team.graph.edn | jq -e '.data.commands == 6 and .data.store_id != .data.source_store_id'
i node show "$task" | jq -e '.data.node.status == "closed" and .data.node.props.title == "Carry this over"'
! i graph import file:team.graph.edn > exists.json
jq -e '.error.code == "conflict"' exists.json
```
