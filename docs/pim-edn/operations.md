# PIM EDN commands and bindings

This page covers the `pim doc` command set, the process app's `pim run` verb and the Node and
Python document API. Everything here is **implemented** in the reviewed working tree on
baseline `d60bacc`, which is not yet committed. The [language reference](reference.md) covers
the document format.

## How these examples were produced

Every command and output below is real. They are pasted verbatim from
[examples/walkthrough.out](examples/walkthrough.out) and
[examples/bindings.out](examples/bindings.out). Those transcripts were produced by
[examples/walkthrough.sh](examples/walkthrough.sh) and
[examples/bindings.sh](examples/bindings.sh), which you can re-run from the repository root:

```sh
cargo build -p pim-cli
docs/pim-edn/examples/walkthrough.sh          # CLI, in a fresh temporary directory (needs jq)
docs/pim-edn/examples/bindings.sh             # Node and Python (build the bindings first)
```

Redirect each script's output to its `.out` file, then
`uv run --no-project docs/pim-edn/examples/render_operations.py` regenerates this page from
[examples/operations.md.in](examples/operations.md.in).

The script runs every command as `pim --replica r-docs ...` with `PIM_ACTOR=alice`. The pinned
replica makes the ids reproducible. Without it, each writer session gets a fresh
`pim-doc-<uuid>` replica, and the ids differ from run to run. Revisions (frontiers),
timestamps and digests also change on every run, because they cover event times. `[exit N]` is
the process exit status. The two example definitions are
[examples/storage-plan.edn](examples/storage-plan.edn), an issue plan, and
[examples/review-process.edn](examples/review-process.edn), a process.

## The `pim doc` command set

`pim doc` operates on document **files**, not on a store. The global `--store`, `--namespace`,
`--app` and `--raw` options are refused. `--json` returns the usual envelope, whose `data` is
also what the bindings return. `--app-file PATH` (repeatable) adds an app document, TOML or EDN,
to the app catalog. `--frozen` makes the INSTANCE argument a frozen LadybugDB store instead of a
file. (Frozen stores were SQLite files before SQLite was retired; such a file is now refused
unchanged with `unsupported`.)

| Command | Role it reads | Writes | Purpose |
| :-- | :-- | :-- | :-- |
| `validate FILE` | any | nothing | document, compile and process-rule validation. AppSpec prop rules (for example `missing_required_prop`) are enforced only at `instantiate`/`update`. An instance gets every integrity and closure check |
| `instantiate DEF OUT [--instance-id ID] [--by A]` | `:definition` | new file OUT (refused if it exists) | create a new instance |
| `show INST [ALIAS]` | `:instance` | nothing | instance summary, or one node by alias |
| `ready INST` | `:instance` | nothing | the bound app's readiness builtin (issue app) |
| `claim`, `close [--reason R]`, `reopen` `INST ALIAS` | `:instance` | the instance | the bound app's commands of those names |
| `set INST ALIAS [--set K=EDN] [--set-str K=TEXT] [--unset K] [--add-label L] [--rm-label L]` | `:instance` | the instance | one atomic batch of prop and label changes |
| `update INST DEF2` | `:instance` + `:definition` | the instance | apply a new revision of the definition (additive, three-way) |
| `edit DEF ALIAS [--set ...] [--set-str ...] [--unset K] [--expected-sha256 H]` | `:definition` | the definition file | localized source patch; every other byte kept |
| `format DEF [--out F]` | `:definition` | stdout, or new file F (refused if it exists) | canonical layout of a definition (C8.6); the source file is never changed |
| `export INST [--definition] [--out F]` | `:instance` | stdout or new file F | canonical instance document, or a reusable definition snapshot |
| `freeze INST DB` | `:instance` | LadybugDB store DB (new, or an existing empty store) | verbatim copy of the journal; INST is not changed |
| `restore INST DB` | `:instance` | LadybugDB store DB | verbatim restore with full checks (see [roles-and-persistence.md](roles-and-persistence.md)) |
| `app-compile APP.edn` | `:app-definition` | nothing | canonical AppSpec TOML on stdout, `# app_hash H` on stderr |
| `app-export APP.toml [--out F]` | AppSpec TOML | stdout or new file F | canonical EDN app-definition |
| `run-start INST PROCESS` | `:instance` (process app) | the instance | start a run; see [process runs](#process-runs) |
| `run-ready`, `run-show` `INST RUN` | `:instance` | nothing | actionable occurrences / full run state |
| `run-claim INST OCC` | `:instance` | the instance | open a new attempt on an actionable occurrence |
| `run-complete INST OCC [--outputs JSON] [--result JSON] [--attempt ID]` | `:instance` | the instance | accept the running attempt |
| `run-fail INST OCC [--reason R] [--attempt ID]` | `:instance` | the instance | fail it; retry within `rework.max_cycles`, else blocked |

Every writing operation on an instance takes `--by ACTOR` (default `$PIM_ACTOR`, then `$USER`,
then `$USERNAME`),
`--expected-frontier REV` and `--lock-timeout-ms MS` (default 10000). Writes take an exclusive
lock on the sibling file `INST.lock` (for example `plan.edn.lock`) and re-read the file under
the lock. They write nothing when they fail, and
they write nothing when nothing changed. `--expected-frontier` refuses with `conflict`
(`revision_conflict`) unless the file is still at the revision you read. Use it whenever a
write depends on an earlier read. `--frozen` applies to `show`, `ready`, `claim`, `close`,
`reopen`, `set`, `update`, `export` and every `run-*` subcommand.

## Issue plan walkthrough

Validate, instantiate, then work the plan through the issue app. Under the issue app an epic
with no blockers is itself "ready", and `decide` is not ready until `research` closes:

```text
$ pim doc validate storage-plan.edn
valid definition of `storage-plan` (app issue)
[exit 0]

$ pim doc instantiate storage-plan.edn plan.edn --instance-id plan-1
instantiated storage-plan as plan.edn (3 nodes)
[exit 0]

$ pim doc ready plan.edn
choose-engine
research
[exit 0]

$ pim doc claim plan.edn research
claimed: plan.edn -> revision 9d3f0ff9d6cb
[exit 0]

$ pim doc claim plan.edn research --by bob
error[conflict]: conflict: 3d10c94f3770 is assigned to alice, not bob
[exit 4]

$ pim doc close plan.edn research --reason 'report written'
closed: plan.edn -> revision 387590263ef6
[exit 0]

$ pim doc ready plan.edn
choose-engine
decide
[exit 0]
```

A second claimer is refused by the issue app's own `claim` rule (`assignee_set_to_other`), so
two stale claimers cannot both succeed. Props and labels change as one batch, and a node can be
read by alias:

```text
$ pim --json doc show plan.edn decide
{"schema_version":1,"ok":true,"data":{"alias":"decide","node":{"created_at":1794965075002,"edges_out":[{"from":"86555b094b6730c30f30c276c469c9e3fc474042905b0ecc0978d420fef3b2a0","id":"0faaab08a3b55073ddc6b8dd811f202b7a6f3f82fc98767475dca7a5c659aefc","props":{"pim-alias":"has-decide"},"to":"c44104904c8877ab7a536810362fd259c3b41aeb7cf69358bc2ef48983e0f271","type":"parent-child"},{"from":"86555b094b6730c30f30c276c469c9e3fc474042905b0ecc0978d420fef3b2a0","id":"8d493e02ec948484d487ed1481eb3cf6679f600fca8d9eead3a171dc2ce79e62","props":{"pim-alias":"decide-needs-research","reason":"The decision must cite the research"},"to":"3d10c94f3770188939e6b4997edd853dbe283ff925e1088e6a1e01c4888c2979","type":"blocks"}],"effective_status":"open","id":"86555b094b6730c30f30c276c469c9e3fc474042905b0ecc0978d420fef3b2a0","kind":"task","labels":["pim-alias:decide","priority:p1"],"ns":"storage-plan","props":{"app":"issue","app_hash":"bc4ad21526ca8df47c28bde93bf5d0d48f04f1d654d5e2d0d69c344d40dab505","checks":[{"argv":["test","-s","decision.md"]}],"status":"open","title":"Write the decision record"},"status":"open","tombstoned":false}}}
[exit 0]

$ pim doc set plan.edn decide --set-str owner=carol --add-label area:storage
updated: plan.edn -> revision 6266649f493e
[exit 0]

$ pim doc show plan.edn
instance plan-1 of `storage-plan` (app issue), revision 6266649f493e
  choose-engine [epic open] Choose a storage engine
  decide [task open] Write the decision record
  research [task closed] Research candidate engines
[exit 0]
```

`export --definition` writes a reusable `:definition` snapshot. It has no history and no ids,
and it uses only generic forms. Instantiating it creates a *new* instance:

```text
$ pim doc export plan.edn --definition
(pim {:format :pim/document :version 1 :role :definition :id "storage-plan"}
  (namespace storage-plan {:app issue :app_hash "bc4ad21526ca8df47c28bde93bf5d0d48f04f1d654d5e2d0d69c344d40dab505"}
    (node choose-engine :epic {:status "open" :title "Choose a storage engine"})
    (node decide :task {:checks [{:argv ["test" "-s" "decision.md"]}] :owner "carol" :status "open" :title "Write the decision record"})
    (node research :task {:assignee "alice" :params {:min_sources 3 :question "Which engines suit an append-heavy log?"} :status "closed" :title "Research candidate engines"})
    (label decide "area:storage")
    (label decide "priority:p1")
    (edge decide-needs-research :blocks decide research {:reason "The decision must cite the research"})
    (edge has-decide :parent-child decide choose-engine)
    (edge has-research :parent-child research choose-engine)))

[exit 0]
```

## Errors

Errors carry the exact location. The human form shows the first diagnostic, and `--json`
carries all of them with `document_code`:

```text
$ pim doc validate bad.edn
error[invalid_args]: bad.edn:4:21: unresolved_reference: unresolved reference `missing`
[exit 2]

$ pim --json doc validate bad.edn
{"schema_version":1,"ok":false,"error":{"code":"invalid_args","message":"bad.edn:4:21: unresolved_reference: unresolved reference `missing`","details":{"diagnostics":[{"alias":"missing","code":"unresolved_reference","file":"bad.edn","message":"unresolved reference `missing`","related":[],"severity":"error","span":{"byte_end":140,"byte_start":133,"column":21,"end_column":28,"end_line":4,"line":4}}],"document_code":"unresolved_reference"}}}
[exit 2]

$ pim doc validate plan.txt
error[unsupported]: plan.txt:unsupported_extension: path loading accepts only .edn and .pim files, not .txt
[exit 1]

$ pim --store ladybug:x.db doc validate storage-plan.edn
error[invalid_args]: invalid arguments: `pim doc` works on document files: --store, --namespace, --app and --raw do not apply
[exit 2]

$ pim doc validate storage-plan.edn --app-file issue.toml
error[invalid_args]: storage-plan.edn:4:33: app_ambiguous: 2 catalog documents are named `issue`; pin `:app_hash`
[exit 2]

$ pim doc validate values.edn
error[invalid_args]: values.edn:3:29: integer_out_of_range: integer `99999999999999999999` does not fit in i64
[exit 2]

$ pim doc instantiate plan.edn copy.edn
error[invalid_args]: plan.edn:1:46: role_mismatch: role `:instance` is not accepted here; expected `:definition`
[exit 2]
```

The `app_ambiguous` refusal is expected. The bundled `issue` app (compiled from
`apps/issue.app.edn`) is always in the catalog. The pre-EDN `apps/compat/issue.toml` passed with
`--app-file` is a second, different `issue` document, so the namespace header needs an
`:app_hash` pin to choose between them. An `--app-file` that compiles to the same canonical TOML
as the default is the same document and adds no second entry. The last refusal shows that a definition is never "re-imported" into an
instance: `instantiate` accepts only `:definition` documents.

## Editing a definition and updating an instance

`edit` patches only the bytes of the changed value. It re-parses the file and checks that the
semantic change is exactly the intended one before writing. `update` then applies the new
revision to the instance, as a three-way diff against the definition it last applied, so runtime
changes such as `owner` and `area:storage` are kept:

```text
$ pim doc edit plan-v2.edn decide --set-str 'title=Write and circulate the decision record'
edited plan-v2.edn (1 change(s)); sha256 4d1f902292fea55e299e29ca0a4f3ea911270846d4f5d072fd5f2bdc5c1d4c05
[exit 0]
```

```text
$ diff storage-plan.edn plan-v2.edn
9c9
<     (issue decide {:title "Write the decision record"
---
>     (issue decide {:title "Write and circulate the decision record"
```

```text
$ pim doc update plan.edn plan-v2.edn
updated: plan.edn -> revision 57d95505ac27
[exit 0]

$ pim --json doc show plan.edn decide
{"schema_version":1,"ok":true,"data":{"alias":"decide","node":{"created_at":1794965075002,"edges_out":[{"from":"86555b094b6730c30f30c276c469c9e3fc474042905b0ecc0978d420fef3b2a0","id":"0faaab08a3b55073ddc6b8dd811f202b7a6f3f82fc98767475dca7a5c659aefc","props":{"pim-alias":"has-decide"},"to":"c44104904c8877ab7a536810362fd259c3b41aeb7cf69358bc2ef48983e0f271","type":"parent-child"},{"from":"86555b094b6730c30f30c276c469c9e3fc474042905b0ecc0978d420fef3b2a0","id":"8d493e02ec948484d487ed1481eb3cf6679f600fca8d9eead3a171dc2ce79e62","props":{"pim-alias":"decide-needs-research","reason":"The decision must cite the research"},"to":"3d10c94f3770188939e6b4997edd853dbe283ff925e1088e6a1e01c4888c2979","type":"blocks"}],"effective_status":"open","id":"86555b094b6730c30f30c276c469c9e3fc474042905b0ecc0978d420fef3b2a0","kind":"task","labels":["area:storage","pim-alias:decide","priority:p1"],"ns":"storage-plan","props":{"app":"issue","app_hash":"bc4ad21526ca8df47c28bde93bf5d0d48f04f1d654d5e2d0d69c344d40dab505","checks":[{"argv":["test","-s","decision.md"]}],"owner":"carol","status":"open","title":"Write and circulate the decision record"},"status":"open","tombstoned":false}}}
[exit 0]
```

## Canonical format

`format` prints a definition in canonical layout: generic forms, canonical declaration order,
sorted keys, one declaration per line. Comments and the original layout are dropped. Before it
returns anything, PIM recompiles the output and checks that the semantic hash, `:id` and `:doc`
are unchanged. `--out` writes a new file only; an existing path is refused and left untouched.
The source file is never modified:

```text
$ pim doc format storage-plan.edn
(pim {:format :pim/document :version 1 :role :definition :id "storage-plan"}
  (namespace storage-plan {:app issue}
    (node choose-engine :epic {:title "Choose a storage engine"})
    (node decide :task {:checks [{:argv ["test" "-s" "decision.md"]}] :title "Write the decision record"})
    (node research :task {:params {:min_sources 3 :question "Which engines suit an append-heavy log?"} :title "Research candidate engines"})
    (label decide "priority:p1")
    (edge decide-needs-research :blocks decide research {:reason "The decision must cite the research"})
    (edge has-decide :parent-child decide choose-engine)
    (edge has-research :parent-child research choose-engine)))
[exit 0]

$ pim doc format storage-plan.edn --out storage-plan.canonical.edn
formatted definition to storage-plan.canonical.edn
[exit 0]

$ pim doc format storage-plan.edn --out storage-plan.canonical.edn
error[conflict]: destination_not_empty: storage-plan.canonical.edn already exists
[exit 4]
```

The script then checks that the stdout form and the `--out` file are byte-identical
(`cmp` exit 0) and that both end in exactly one newline.

## Freeze, continue frozen, restore

`freeze` copies the instance's journal verbatim into a LadybugDB store. The store is then the
instance's authority, and `--frozen` operates on it under the store's exclusive owner-protocol
lock. `restore` runs every integrity check, writes all namespaces in one native transaction
(an absent destination is built aside and published without clobbering), and treats an
identical store as `already_restored`.
A different non-empty store is refused, and nothing changes:

```text
$ pim doc freeze plan.edn plan.db
froze instance plan-1 (21 events) into plan.db
[exit 0]

$ pim doc --frozen claim plan.db decide
claimed: plan.db -> revision 6649aceb2a36
[exit 0]

$ pim doc --frozen ready plan.db
choose-engine
[exit 0]

$ pim doc --frozen export plan.db --out plan-after.edn
exported instance to plan-after.edn
[exit 0]

$ pim doc restore plan-after.edn restored.db
restored instance plan-1 (23 events) into restored.db
[exit 0]

$ pim doc restore plan-after.edn restored.db
restored instance plan-1 (23 events) into restored.db (already restored; unchanged)
[exit 0]

$ pim doc restore plan.edn restored.db
error[conflict]: restored.db:destination_not_empty: restored.db already holds 23 other event(s); restore writes only into an empty store (merge is not supported); the store is unchanged
[exit 4]
```

## App definitions

`app-compile` compiles an EDN app-definition to canonical AppSpec TOML. The output below is
abbreviated after the `[app]` table; the full TOML is in the transcript. The `# app_hash` line
goes to stderr, and stdout is exactly the hashed TOML. `app-export` goes the
other way; here it exports the pre-EDN `apps/compat/issue.toml`:

```text
$ pim doc app-compile issue.app.edn
# app_hash bc4ad21526ca8df47c28bde93bf5d0d48f04f1d654d5e2d0d69c344d40dab505
[app]
name = "issue"
version = 1

[[kinds]]
… (abbreviated; full output in examples/walkthrough.out)
[exit 0]
```

```text
$ pim doc app-export issue.toml --out issue-exported.app.edn
exported app-definition to issue-exported.app.edn
[exit 0]
```

The first lines of the exported `issue-exported.app.edn`:

```clojure
(pim {:format :pim/document :version 1 :role :app-definition}
  (app issue {:version 1}
    (kind task {:required_props ["title"] :statuses [:open :in_progress :blocked :deferred :closed] :initial_status :open})
    (kind epic {:required_props ["title"] :statuses [:open :in_progress :blocked :deferred :closed] :initial_status :open})
    (kind gate {:required_props ["title"] :statuses [:open :closed] :initial_status :open})
    (label-set priority {:values [:p0 :p1 :p2 :p3 :p4] :exclusive true})
    (label-set await {:values [:human :timer :command :external :auto] :exclusive true :applies_to [gate]})
    (edge-type blocks {:blocking true :readiness :dependency})
    (edge-type parent-child {:blocking true :from [task epic gate] :to [epic task] :readiness :parent})
    (edge-type waits-for {:blocking true :readiness :children})
    (edge-type discovered-from)
    (edge-type related)
```

## Bundled apps and historical hashes

The shipped apps are authored in `apps/*.app.edn` and compiled to canonical AppSpec TOML, which
is what is stored and hashed (see [the language reference](reference.md#bundled-apps)). The
bundled `issue` app compiles to the `bc4ad215…` document:

```text
$ pim doc app-compile bundled-issue.app.edn
# app_hash bc4ad21526ca8df47c28bde93bf5d0d48f04f1d654d5e2d0d69c344d40dab505
[app]
name = "issue"
version = 1

[[kinds]]
… (abbreviated; full output in examples/walkthrough.out)
[exit 0]
```

A definition pinned to the historical raw-TOML hash `6756aa8d…` is refused against the defaults
with `app_hash_mismatch`, and resolves when the old document is supplied with `--app-file`:

```text
$ pim doc validate pinned-old.edn
error[invalid_args]: pinned-old.edn:4:49: app_hash_mismatch: pinned app_hash does not match any catalog document of app `issue`
[exit 2]

$ pim doc validate pinned-old.edn --app-file issue.toml
valid definition of `storage-plan` (app issue)
[exit 0]
```

A store initialized from the old document keeps its stored bytes and binding. `pim init --app
issue` refuses to rebind it (`conflict`). The refusal imports no spec and writes no journal
entries, binding or `.pim/pim.toml` change: the store still holds exactly one `issue` document. The scratch directory is shown as `$WORK`:

```text
$ pim --json --store ladybug:old.db init --app issue.toml
{"schema_version":1,"ok":true,"data":{"app":"issue","bound":true,"hash":"6756aa8d567d2049980ecea6f36a0fbf49f063c389c4d65b9be31804c86664c5","imported":true,"local_config":"$WORK/.pim/pim.toml","namespace":"local","store":"ladybug:$WORK/old.db"}}
[exit 0]

$ pim --json --store ladybug:old.db init --app issue
{"schema_version":1,"ok":false,"error":{"code":"conflict","message":"conflict: namespace \"local\" is bound to a different spec; pass --force to rebind","details":{}}}
[exit 4]

$ pim --store ladybug:old.db app list
1 app(s)
  issue@6756aa8d567d v1
namespaces:
* local -> issue@6756aa8d567d
[exit 0]
```

## Process runs

A process instance has no dependency readiness (`ready` is refused). Runs use **process
activation** instead: `run-start` creates the run and one occurrence per element; `run-ready`
lists the actionable ones. `RUN:ELEMENT-ALIAS` names an occurrence by its run id and the
element's qualified alias. `run-start --json` returns the run id as `data.result.run`; the
script reads it back from `doc show --json`:

```text
$ pim doc validate review-process.edn
valid definition of `review-process` (app process)
[exit 0]

$ pim doc instantiate review-process.edn review.edn --instance-id review-1
instantiated review-process as review.edn (8 nodes)
[exit 0]

$ pim doc ready review.edn
error[invalid_args]: invalid arguments: no such verb "readiness" in the bound app; bind an app that exposes `readiness`
[exit 2]

$ pim doc run-start review.edn review
run started: review.edn -> revision 44dcc2186b0e
[exit 0]
```

```text
(captured: RUN=bb97e18874cb5b2044afd75c70d52894e2f8a25f9fe66068c7522e3750c8dd67)
```

```text
$ pim doc run-ready review.edn $RUN
run bb97e18874cb5b2044afd75c70d52894e2f8a25f9fe66068c7522e3750c8dd67 (running): actionable: review/draft
[exit 0]

$ pim doc run-claim review.edn $RUN:review/draft
run claimed: review.edn -> revision f425be348f0f
[exit 0]

$ pim doc run-fail review.edn $RUN:review/draft --reason 'too short'
run failed: review.edn -> revision 6cb10c42eef0
[exit 0]

$ pim doc run-claim review.edn $RUN:review/draft
run claimed: review.edn -> revision 6e7a87e7c10b
[exit 0]

$ pim doc run-complete review.edn $RUN:review/draft --result '"draft v2"'
run completed: review.edn -> revision 7ef30783449d
[exit 0]

$ pim doc run-claim review.edn $RUN:review/critique
run claimed: review.edn -> revision 1911f4b6e26c
[exit 0]

$ pim doc run-complete review.edn $RUN:review/critique --outputs '{"route":"accept"}'
run completed: review.edn -> revision 0faf3ecd77e8
[exit 0]

$ pim doc run-complete review.edn $RUN:review/critique
error[conflict]: conflict: occurrence of `review/critique` is succeeded, not running (claim it first)
[exit 4]

$ pim doc run-ready review.edn $RUN
run bb97e18874cb5b2044afd75c70d52894e2f8a25f9fe66068c7522e3750c8dd67 (running): actionable: review/ok
[exit 0]
```

A failed attempt is kept, and the retry is a new attempt. `critique` reported
`outputs.route = "accept"`. The gateway `review/ok` is an occurrence that the executor claims
and completes with no outputs, and PIM picks the route from its predecessor. Here the run
continues in a frozen LadybugDB store; `publish` is not actionable until the gateway has routed,
and the unselected `refine` is skipped:

```text
$ pim doc freeze review.edn review.db
froze instance review-1 (75 events) into review.db
[exit 0]

$ pim doc --frozen run-claim review.db $RUN:review/publish
error[conflict]: conflict: occurrence of `review/publish` is not actionable (waiting)
[exit 4]

$ pim doc --frozen run-claim review.db $RUN:review/ok
run claimed: review.db -> revision 784b91ce5a81
[exit 0]

$ pim doc --frozen run-complete review.db $RUN:review/ok
run completed: review.db -> revision 3e04329c0d32
[exit 0]

$ pim doc --frozen run-ready review.db $RUN
run bb97e18874cb5b2044afd75c70d52894e2f8a25f9fe66068c7522e3750c8dd67 (running): actionable: review/publish
[exit 0]

$ pim doc --frozen run-claim review.db $RUN:review/publish
run claimed: review.db -> revision 03c7218b8d93
[exit 0]

$ pim doc --frozen run-complete review.db $RUN:review/publish --result '{"url":"https://example.invalid/r"}'
run completed: review.db -> revision b529f06ac30e
[exit 0]

$ pim doc --frozen run-show review.db $RUN
run bb97e18874cb5b2044afd75c70d52894e2f8a25f9fe66068c7522e3750c8dd67 of review (completed)
  review/begin [start-event] succeeded
  review/critique [task] succeeded
  review/done [end-event] succeeded
  review/draft [task] succeeded
  review/ok [exclusive-gateway] succeeded -> accept
  review/publish [task] succeeded
  review/refine [task] skipped
[exit 0]
```

### `pim run` on a generic store

On a store opened with `--store`/`--namespace`, the process app adds the `run` verb:
`pim run start|ready|show|claim|complete|fail TARGET`, with the same semantics as `doc run-*`.
Writes need a LadybugDB store: each command is one transaction through the store's owner, so
concurrent writers serialize, and the loser is refused with `conflict`. On a Git store, runs are read-only
(`unsupported`). A second run of the same definition has its own identity and shares no
occurrences with the first:

```text
$ pim doc freeze review.edn generic.db
froze instance review-1 (75 events) into generic.db
[exit 0]

$ pim --store ladybug:generic.db --namespace review-process run start review
started run 719f8a475200fc0dbfcbd51eb2dd40ca166aeb98cab4baefe0cd732af3a5d7ae of review (7 occurrences); actionable: review/draft
[exit 0]

$ pim --store ladybug:generic.db --namespace review-process run show $RUN
run bb97e18874cb5b2044afd75c70d52894e2f8a25f9fe66068c7522e3750c8dd67 of review (running)
  review/begin [start-event] succeeded
  review/critique [task] succeeded (1 attempt(s))
  review/done [end-event] pending
  review/draft [task] succeeded (2 attempt(s))
  review/ok [exclusive-gateway] pending
  review/publish [task] pending
  review/refine [task] pending
[exit 0]

$ pim --store ladybug:generic.db --namespace review-process run start review --by bob --reason x
error[invalid_args]: invalid arguments: --reason does not apply to `run start`
[exit 2]
```

`pim run` only appears when the namespace is bound to the `process` app. Elsewhere it is
`invalid_args: unknown command "run"`.

Constructs outside the bounded profile are refused by name, never ignored:

```text
$ pim doc validate par.edn
error[unsupported]: par.edn:5:8: unsupported_bpmn_construct: `parallel-gateway` is a BPMN construct outside the v1 process profile
[exit 1]
```

## Node and Python

Both bindings expose the same operations through one entry point, with no store handle and no
subprocess:

- Node: `doc(op, args?, opts?)`.
- Python: `pim.doc(op, args=None, *, actor=None, replica=None, cwd=None)`, plus wrappers
  `pim.doc_validate`, `pim.doc_instantiate`, ..., `pim.doc_run_complete`.

`op` is the `pim doc` subcommand name. Args keys are the CLI names (`"instance-id"`,
`"set-str": [...]`, `frozen: true`); Python keyword wrappers take `instance_id=`. The result is
the `data` object of `pim --json doc <op>`. The JSON args are parsed by the CLI's own argument
definition and run through the same code path, so behaviour matches the CLI by construction.
`scripts/doc-parity.sh` checks this across 37 steps. Documents are always **paths**: a relative
path resolves against the `cwd` option. Unknown keys are refused, never dropped.

Errors: Node throws an `Error` whose message is `[code] message`, with `code`, `details`
(`document_code`, `rule`, `diagnostics`) and `exitCode`. Python raises `pim.PimError`, with
`code`, `details` and `exit_code`. Branch on `code`, never on message text.

[examples/bindings.mjs](examples/bindings.mjs):

```js
// Node example for docs/pim-edn/operations.md (MIT, James Dixson).
// Usage: node docs/pim-edn/examples/bindings.mjs ADDON WORKDIR
//   ADDON   path to the built pim-node addon (crates/pim-node/pim.node)
//   WORKDIR an empty scratch directory holding a copy of storage-plan.edn
import { createRequire } from "node:module";
const require = createRequire(import.meta.url);
const [addon, cwd] = process.argv.slice(2);
const { doc } = require(addon);
const opts = { actor: "alice", replica: "r-docs", cwd };

const show = (label, value) => console.log(label, JSON.stringify(value));
show("instantiate:", doc("instantiate", { definition: "storage-plan.edn", out: "plan.edn", "instance-id": "plan-1" }, opts));
show("ready:", doc("ready", { file: "plan.edn" }, opts).ready);
const claimed = doc("claim", { file: "plan.edn", alias: "research" }, opts);
show("claim written:", claimed.written);
try {
  doc("claim", { file: "plan.edn", alias: "research" }, { ...opts, actor: "bob" });
} catch (e) {
  show("second claimer:", { code: e.code, exitCode: e.exitCode, document_code: e.details?.document_code ?? null, message: e.message });
}
try {
  doc("ready", { file: "plan.edn", colour: "blue" }, opts);
} catch (e) {
  show("unknown key:", { code: e.code, message: e.message });
}
```

[examples/bindings.py](examples/bindings.py), routing the gateway to `refine` this time:

```python
"""Python example for docs/pim-edn/operations.md (MIT, James Dixson).

Usage: PYTHONPATH=<wheel site dir> python docs/pim-edn/examples/bindings.py WORKDIR
WORKDIR is an empty scratch directory holding a copy of review-process.edn.
"""
import json
import sys

import pim

cwd = sys.argv[1]
kw = {"actor": "alice", "replica": "r-docs", "cwd": cwd}

pim.doc_instantiate("review-process.edn", "review.edn", instance_id="review-1", **kw)
started = pim.doc_run_start("review.edn", "review", **kw)
run = started["result"]["run"]
print("run:", run[:12], "actionable:", [o["element"] for o in started["result"]["actionable"]])
for element, outputs in [("review/draft", None), ("review/critique", {"route": "refine"})]:
    pim.doc_run_claim("review.edn", f"{run}:{element}", **kw)
    pim.doc_run_complete("review.edn", f"{run}:{element}", outputs=outputs, **kw)
pim.doc_run_claim("review.edn", f"{run}:review/ok", **kw)
pim.doc_run_complete("review.edn", f"{run}:review/ok", **kw)
print("ready:", [o["element"] for o in pim.doc_run_ready("review.edn", run, **kw)["actionable"]])
shown = pim.doc_run_show("review.edn", run, **kw)
print("states:", json.dumps({o["element"]: o["status"] for o in shown["occurrences"]}, sort_keys=True))
try:
    pim.doc_run_claim("review.edn", f"{run}:review/publish", **kw)
except pim.PimError as e:
    print("refused:", e.code, e.exit_code, str(e))

formatted = pim.doc_format("review-process.edn", **kw)
print("format keys:", sorted(formatted))
```

Output ([examples/bindings.out](examples/bindings.out)):

```text
$ node docs/pim-edn/examples/bindings.mjs crates/pim-node/pim.node WORKDIR
instantiate: {"file":"plan.edn","instance":{"app":{"hash":"bc4ad21526ca8df47c28bde93bf5d0d48f04f1d654d5e2d0d69c344d40dab505","name":"issue"},"definition":{"id":"storage-plan","semantic_sha256":"48f185ca76354b621e437ac1bb4b3d26f13352682e057fd8f33371f3940fc772","source":"storage-plan.edn","source_sha256":"bd10b4bc1f569c41b962892f7817e4bf5273a4bc2d73bb5560eca42320c3e0a8"},"events":12,"frontier":"952bea1a11355500465af3a7ae6a37192025b3d36875c35977fbfc049adb58a2","instance_id":"plan-1","namespace":"storage-plan","nodes":[{"alias":"choose-engine","id":"c44104904c8877ab7a536810362fd259c3b41aeb7cf69358bc2ef48983e0f271","kind":"epic","status":"open","title":"Choose a storage engine"},{"alias":"decide","id":"86555b094b6730c30f30c276c469c9e3fc474042905b0ecc0978d420fef3b2a0","kind":"task","status":"open","title":"Write the decision record"},{"alias":"research","id":"3d10c94f3770188939e6b4997edd853dbe283ff925e1088e6a1e01c4888c2979","kind":"task","status":"open","title":"Research candidate engines"}]}}
ready: ["choose-engine","research"]
claim written: true
second claimer: {"code":"conflict","exitCode":4,"document_code":"conflict","message":"[conflict] conflict: 3d10c94f3770 is assigned to alice, not bob"}
unknown key: {"code":"invalid_args","message":"[invalid_args] invalid arguments: unexpected argument 'colour' found"}
[exit 0]

$ PYTHONPATH=target/pim-py/site uv run --no-project --with pydantic python docs/pim-edn/examples/bindings.py WORKDIR
run: bb97e18874cb actionable: ['review/draft']
ready: ['review/refine']
states: {"review/begin": "succeeded", "review/critique": "succeeded", "review/done": "pending", "review/draft": "succeeded", "review/ok": "succeeded", "review/publish": "pending", "review/refine": "pending"}
refused: conflict 4 [conflict] conflict: occurrence of `review/publish` is not actionable (waiting)
format keys: ['role', 'text']
[exit 0]
```

The complete key tables for every operation are in `crates/pim-node/README.md` and
`crates/pim-py/README.md`.
