# EDN file stores: one file, a sidecar log, compression and import

An `edn:` store keeps its journal in an EDN file beside your work. No owner process serves it: each command locks the file, folds it into memory, appends one line and exits. Use it for a store that travels with a project or a document. Keep `ladybug:` for long-lived concurrent clients. ADR 0021 records the design and its limits.

Start at the checkout root in a fresh shell. `e` runs a command against the new store file `notes.edn`.

```bash
source docs/tutorial/setup.sh
e() { "$PIM" --json --store "edn:$WORK/notes.edn" "$@"; }
forms() { grep -c "^($1 " "$2" || true; }
e init --app issue | jq -e '.data.bound'
first=$(e create 'Write the release notes' | id)
second=$(e create 'Publish the release' --needs "$first" | id)
e ready --explain | jq -e '.data.ready | length == 1'
```

The store is one file. Its first line is the header, and every later line is one committed command. `pim init` wrote `.pim/pim.json`, so later commands in this directory find the store without `--store`.

```bash
head -c 60 notes.edn | grep -q '^(pim {:format :pim/store :version 1'
test "$(forms command notes.edn)" -eq 6
jq -e '.store | startswith("edn:")' .pim/pim.json
"$PIM" --json node list | jq -e '.data.count == 2'
```

## Journal to a sidecar log

`--sidecar-log` sends a command, and every later one, to `notes-log.edn`. The store file stays as it was. A sidecar that exists is always read after the store file and receives new commands, so the option is needed only once.

```bash
cp notes.edn before.edn
e claim "$first" --sidecar-log | jq -e '.data.node.effective_status == "in_progress"'
e close "$first" --reason 'notes written' | jq -e '.data.node.status == "closed"'
cmp notes.edn before.edn
test "$(forms command notes-log.edn)" -eq 2
e ready | jq -e --arg id "$second" '.data.ready[0].id == $id'
```

A store created with `pim init --sidecar-log` records `:log :sidecar` in its header, and its store file never holds a command.

```bash
s() { "$PIM" --json --store "edn:$WORK/side/plan.edn" "$@"; }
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
e node list > before.json
e compress | jq -e '.data.commands == 8 and .data.sidecar_removed'
test "$(forms command notes.edn)" -eq 0
test "$(forms snapshot notes.edn)" -eq 1
test ! -e notes-log.edn
e node list > after.json
cmp before.json after.json
```

The next command chains from the snapshot. `--compress-on-close` compresses after each successful command, so the file always holds the state alone. `pim compress --log sidecar` also changes where later commands go.

```bash
e reopen "$first" | jq -e '.data.node.status == "open"'
test "$(forms command notes.edn)" -eq 1
e comment "$first" 'Reopened for one more section' --compress-on-close | jq -e '.ok'
test "$(forms command notes.edn)" -eq 0
e compress --log sidecar | jq -e '.data.log == "sidecar"'
e close "$first" --reason 'done again' | jq -e '.ok'
test "$(forms command notes-log.edn)" -eq 1
```

## Import a ladybug: export

`graph import` with an `edn:` destination creates a new store file from a `pim graph export` of a `ladybug:` store. Events, command boundaries, identifiers, actors and timestamps are kept. The store id is new. The destination must not exist. `graph export` is not offered for an `edn:` store, because the files are their own backup.

```bash
p init --app issue > /dev/null
task=$(p create 'Carry this over' | id)
p close "$task" --reason shipped > /dev/null
p graph export file:team.graph.edn | jq -e '.ok'
i() { "$PIM" --json --store "edn:$WORK/team.edn" "$@"; }
i graph import file:team.graph.edn | jq -e '.data.commands == 6 and .data.store_id != .data.source_store_id'
i node show "$task" | jq -e '.data.node.status == "closed" and .data.node.props.title == "Carry this over"'
! i graph import file:team.graph.edn > exists.json
jq -e '.error.code == "conflict"' exists.json
! i graph export file:again.edn > export.json
jq -e '.error.code == "unsupported"' export.json
```
