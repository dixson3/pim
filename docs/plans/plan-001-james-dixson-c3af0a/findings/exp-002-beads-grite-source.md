---
type: Finding
okf_spec: OKF-PLAN
description: "Borrow grite's git layout verbatim (refs/grite/wal commit-per-append, CBOR chunks, BLAKE2b event ids, push-rebase by id diff, no working tree) but prefer gix over git2 and add a tenant ref namespace; borrow beads' formula TOML subset (vars/steps/needs/gate/condition/children) and id_mapping pour contract, defer extends/advice/compose; beads formulas DO have loops/expand — premise corrected. Dolt replacement spec = history + branch/merge resolver + remote sync + unsynced class."
plan: plan-001-james-dixson-c3af0a
experiment: EXP-002/004 input (beads + grite source reading)
date: 2026-10-20
---
## Finding: What should pim borrow or avoid from grite (storage/CLI) and beads (formulas/model)?

Sources: grite `33afee0` (2026-07-02, v0.5.3 installed), beads `f3c47390e` (2026-10-20, bd 1.3.1). All path refs relative to `~/workspace/3rdparty/{grite,beads}`.

### Approach Tested

Read-only. `tree`/`wc` for layout; `rg -n` + bounded `sed -n` on the storage, sync, CLI, formula, cook/pour and types files; ran `grite --help`, `grite issue --help`, `bd formula --help`, `bd mol pour --help`, `bd remember --help` from `/tmp` to observe the installed CLI surfaces. No files written, no repos modified.

### Result

**A. GRITE storage**

- **measured:** grite is "Git-backed issue tracking" (`crates/grite/src/cli.rs:5`), not a memory system. `rg -n 'memory|memories' --type rust crates -l` hits only agent-doc/skill-install files. The only "memory-ish" surface is `ProjectContextUpdated {key, value}` events keyed by a sentinel IssueId `[0xFF;16]` (`docs/data-model.md`). No label *model*: labels are free strings in a commutative add/remove set.
- **measured:** git crate is `git2 = "0.20"` with `vendored-libgit2`/`vendored-openssl` (`Cargo.toml:30`). Not gix.
- **measured, object layout:** one commit per append on `refs/grite/wal` (`libgrite-git/src/wal.rs:19,68-130`). Each commit's tree holds only `meta.json` + `events/YYYY/MM/DD/<blake2b-hex>.bin` ("each commit has only its own chunk, not parent's", `wal.rs:107`). Chunk = `GRITECNK` header + canonical CBOR array of events (`docs/git-wal.md`). Event key = `event_id` = BLAKE2b-256 of a canonical CBOR preimage; issue/actor ids are random 16 bytes. Other refs: `refs/grite/snapshots/<unix_ms>` (compaction), `refs/grite/locks/<resource_hash>` (lease locks, `lock_manager.rs:3`).
- **measured, working tree:** none. All local state is in `.git/grite/actors/<actor_id>/{config.toml,sled/,sled.lock,daemon.lock,keys/}` (`docs/architecture.md` "Storage Footprint"); sled is a rebuildable cache (`grite rebuild`).
- **measured, concurrency/merge:** local writers serialize on `flock(sled.lock)` or route via a daemon. Cross-clone sync is `refs/grite/*:refs/grite/*` fetch/push (`sync.rs:17`). On non-fast-forward push, `push_with_rebase` (`sync.rs:205-270`) reads local events, pulls (ref now = remote head), diffs by `event_id`, re-appends the unique events on top, pushes again. History is never rewritten; conflicts resolve by projection: LWW on `(ts, actor, event_id)` for scalars, add/remove sets for labels/assignees/deps (`docs/data-model.md` "Deterministic Projection").
- **measured, multi-repo:** none. `Context::resolve` always calls `find_git_dir()` first (`crates/grite/src/context.rs:126-127`); `GRITE_HOME`/`--data-dir` only relocate the *actor cache*, not the WAL. Per-project only.
- **inferred:** one-commit-per-append with no tree accumulation means a full read is a commit-chain walk, O(appends); snapshots exist precisely to bound that. Corroborated by `docs/git-wal.md` "Rebuild uses the latest snapshot, then replays WAL commits after its wal_head".

**B. GRITE CLI**

- **measured** (`grite --help`): `init, actor, issue{create,list,show,update,comment,close,reopen,label,assignee,link,attachment,dep{add,remove,list,topo}}, db{stats,check,verify}, export{json,md}, rebuild, sync, snapshot{create,list,gc}, daemon{start,status,stop}, lock{acquire,release,renew,status,gc}, doctor, context{index,query,show,project,set}, install-skill`. Global flags: `--json --quiet --data-dir --actor --no-daemon`.
- **measured, JSON convention** (`docs/cli-json.md:6-52`): envelope `{schema_version, ok, data}` / `{schema_version, ok:false, error:{code,message,details}}`; stable error codes (`not_found, conflict, db_busy, wal_error, …`); mapped exit codes 0/2/3/4/5/1. IDs lowercase hex.
- **measured, agent-oriented:** `docs/agent-playbook.md` ("Use `--json` for all reads", "Do not force-push `refs/grite/*`", startup = `sync --pull` + label queries), `install-skill` installs a Claude Code skill, `context` subcommand indexes file symbols (tree-sitter engine, `libgrite-core/src/context/extractor/ts_engine.rs`). No `prime` command.

**C. BEADS formulas**

- **measured, implementation:** `internal/formula/{types,parser,expand,advice,controlflow,condition,stepcondition,range}.go` (~11.6k lines incl. tests); cook in `cmd/bd/cook.go`; pour/clone in `cmd/bd/template.go:881` (`cloneSubgraphInto`) and `cmd/bd/pour.go`. Search paths: `<beads-dir>/formulas/`, `<repo>/.beads/formulas/`, `~/.beads/formulas/`, `$GT_ROOT/.beads/formulas/` (`bd formula --help`).
- **measured, grammar** (`types.go:72-320`, example `examples/formulas/primitives/gate-timer.formula.toml`):

```toml
formula = "gate-timer"            # name; convention mol-*/exp-*
description = "..."
version = 1
type = "workflow"                 # workflow | expansion | aspect | convoy
# extends = ["mol-base"]          # inherit vars/steps/compose; child overrides by step id
# phase = "vapor"; pour = true    # hints: wisp vs pour; materialize steps as rows
[vars.feature]                    # or `vars.x = "default"` shorthand (UnmarshalTOML)
description = "..."; required = true   # default, enum, pattern, type
[[steps]]
id = "deploy"; title = "Deploy {{feature}}"   # type, priority, labels, metadata{}, assignee, notes
[[steps]]
id = "verify"; title = "Verify"
depends_on = ["deploy"]           # or needs = [...] (merged)
# waits_for = "all-children"      # fan-in gate → label gate:<v> + DepWaitsFor edge
# condition = "{{var}} == x"      # step filtered at cook time
# expand = "exp-test"; expand_vars = {}   # inline another formula's template
# [steps.loop] count|range|until+max, var, body=[...]
# [steps.on_complete] for_each="output.items", bond="mol-arm", vars={}, parallel=true
# children = [...]                # nested → parent becomes epic
[steps.gate]
type = "timer"                    # gh:run | gh:pr | timer | human | mail
await_id = "soak-30m"; timeout = "30m"   # repo = OWNER/REPO for gh:* gates
# top-level: [compose] bond_points/expand/map/aspects, [[advice]] before/after/around, [[pointcuts]]
```

- **measured, cook/pour algorithm** (`cook.go:704-830`, `cook.go:558-700`, `template.go:881-985`): load → `parser.Resolve` (extends merge) → `ApplyControlFlow` (loops/branches) → `ApplyAdvice` → `ApplyInlineExpansions` → `ApplyExpansions` → aspects → `FilterStepsByCondition` → `collectSteps`: each step becomes a template issue with ID `<proto>.<step-id>`, `IsTemplate=true`, `parent-child` edge to its parent, `{{vars}}` left unsubstituted; a step with `gate` additionally emits a sibling issue `<proto>.gate-<step-id>` of type `gate` (`AwaitType/AwaitID/Timeout`) plus a `blocks` edge step→gate (`cook.go:488-545, 653-690`). `collectDependencies` turns `depends_on`/`needs` into `blocks` edges via `idMapping[step.ID]`, deduping against a `waits-for` edge (`cook.go:1038-1097`). Pour = `cloneSubgraphInto`: pass 1 creates fresh issues with substituted title/description/labels/metadata/await_id, new IDs (bonded IDs when `--attach`), `Ephemeral` for wisps; pass 2 rewires every edge through `idMapping`; optional atomic attach edge to a target molecule. Output JSON: `{new_epic_id, id_mapping{old→new}, created, attached, phase}` (`template.go:89-93`, `pour.go:408-416`).
- **measured, limitations claim check:** the question's "no partials/composition, no loop" is **not** what the code shows — `extends`, `expand`, `advice`, `compose`, `loop`, `on_complete.for_each` all exist. What is absent (**inferred**, uncorroborated beyond grep): no re-pour/upsert (pour always creates new issues; idempotency is on the caller), no typed step outputs beyond `output.<field>` for `on_complete`, variables are strings only (`VarDef.Type` is advisory), unknown step types flatten to `task` with a warning. Wisps live in `dolt_ignore`d tables and never sync (`internal/storage/dolt/wisps.go:16`).

**D. BEADS model**

- **measured, issue types** (`internal/types/types.go:779-790`): `bug feature task epic chore decision message molecule gate spike story milestone` + registered custom types.
- **measured, edge kinds** (`types.go:1443-1473`): blocking: `blocks parent-child conditional-blocks waits-for`; soft: `related discovered-from replies-to relates-to duplicates supersedes`; actor: `authored-by assigned-to approved-by attests`; `tracks until caused-by validates delegated-from`.
- **measured, fields:** `external_ref *string` ("gh-9", "jira-ABC"; filterable via `bd list --external-ref`, `list.go:450`), `metadata json.RawMessage` (`types.go:106,112`) with CAS/JSONPath helpers (`internal/storage/metadata_cas.go`), `labels []string` free-form, `ephemeral`, `is_template`, `await_type/await_id/timeout`, `source_formula/source_location`.
- **measured, memory:** `bd remember/memories/recall/forget` store key→string under config keys `kv.memory.<key>` (`internal/storage/kvkeys/kvkeys.go:21-26`), key auto-derived from content (`memoryapi.DeriveKey`), injected at `bd prime`. Dolt merge resolver treats conflicts on that prefix as "convergent". JSONL export emits them as `{"_type":"memory","key","value"}` records after issues, sorted (`cmd/bd/export.go:238-262`).
- **measured, Dolt bite:** `DoltStorage` embeds 15 interfaces incl. `VersionControl` (Branch/Checkout/Commit/CommitMergeResolution, `version_control.go:163-181`), `HistoryViewer` (`dolt_history`/`dolt_diff` queries, `dolt/versioned.go`), `RemoteStore/SyncStore/FederationStore`; `dolt_conflicts_*`/`dolt_merge_status` drive merge handling; wisps rely on `dolt_ignore`; `backends.go:220` reserves the name "dolt". **inferred:** a replacement backend must re-provide: per-row history + diff, branch/merge with a conflict table and a pluggable key-prefix resolver, remote push/pull, and an "unsynced table" class. Corroborated by the 23 non-test files in `internal/storage/dolt` referencing dolt system tables.

**E. Recommendation table**

| Feature | Verdict | Reason |
|---|---|---|
| Append-only event log in a dedicated ref namespace (`refs/pim/*`), no working-tree files | borrow verbatim | sync is plain fetch/push; nothing to commit or .gitignore |
| Content-addressed event id over canonical CBOR | borrow verbatim | dedupe-by-id is what makes grite's rebase trivial |
| One commit per append, chunk only | adapt | keep, but add snapshots from day 1; full read is O(appends) |
| Push-rebase by event-id diff, never rewrite | borrow verbatim | `sync.rs:205` is ~60 lines and correct for append-only |
| LWW + add/remove-set projection into a local cache (sled) | adapt | pim backend trait: projection in core, cache = sqlite instead of sled |
| git2 (vendored libgit2) | avoid | prefer gix for pure-Rust builds; API surface used is small (treebuilder, commit, refs, fetch/push) |
| Per-actor cache dir + flock + optional daemon | adapt | flock yes; daemon defer |
| Random 16-byte ids, hex display | adapt | beads' short human ids (`bd-xxxx`, `<proto>.<step>`) are better for agents to type; use both |
| JSON envelope `{schema_version, ok, data|error{code}}` + exit-code map | borrow verbatim | `docs/cli-json.md` |
| Per-project-only storage | avoid | pim requires central-or-local; grite has no notion |
| Beads issue-type + edge-kind vocabulary | adapt | borrow `blocks/parent-child/waits-for/related/discovered-from/supersedes`; drop actor-edges |
| `external_ref` + `metadata` JSON with CAS | borrow verbatim | matches "attached external references" |
| Formula TOML core (vars, steps, needs, gate, condition, children) | borrow verbatim | small, proven; `id_mapping` output contract |
| extends/advice/aspects/compose bond points | avoid (v1) | 11k lines; mark as later |
| loop/on_complete.for_each | adapt | keep `loop.count|range`; defer runtime for_each |
| Gate as sibling issue + `blocks` edge, `await_type/await_id/timeout` | borrow verbatim | `cook.go:488` |
| `kv.memory.<key>` flat string memories | avoid | pim memory needs labels/rules; model memories as first-class entries with label sets |
| Dolt as storage | avoid | the replacement list in D is the spec for pim's backend trait |
| Wisps (ephemeral, unsynced class) | adapt | an "unsynced" flag per entry is cheap and useful |

### Implications for Plan

- EXP-002 (storage spike): grite's ref layout + CBOR events + id-diff rebase is a complete, small design to port; the open question is gix vs git2, not the layout. Multi-tenant central storage is **not** solved by either codebase — pim must add a tenant/project dimension (inferred: a per-project ref namespace `refs/pim/<project>/wal` in a central bare repo would reuse the same code; uncorroborated).
- EXP-004 (formula spike): the pour algorithm is two passes over a flat issue list + edge list with an `idMapping`; gates are just a second issue per step. Scope v1 to the "borrow verbatim" rows; beads' composition layer is the bulk of its complexity.
- Risk: the question's premise ("no composition/loop") was wrong; scope decisions should rest on the measured grammar above.

### Recommendations

1. Core crate defines `Event`/`Projection` traits and a `Backend` trait with the four Dolt-replacement capabilities (history, branch/merge+resolver, remote sync, unsynced class); sqlite and git-object backends both implement it.
2. Adopt grite's wire format (CBOR chunk, BLAKE2b event id, `meta.json`) verbatim so the git backend is portable to grite's tooling for verification.
3. Formula v1 = beads TOML subset listed above; keep `id_mapping` and `{new_epic_id, created, phase}` JSON output verbatim for tooling compatibility.
4. Memory apps: model as `label set + rules` applied at projection time, not as `kv.*` config rows.
5. Decision record: pick gix, with a note that grite proves the layout under libgit2.
