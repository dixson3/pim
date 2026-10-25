---
type: Finding
okf_spec: OKF-PLAN
description: Deferred work already blocks, but tombstones release dependencies and removed edges disappear from traversal.
---
# EXP-001: Lifecycle evidence

## Finding: Which lifecycle questions need executable design evidence?

### Approach Tested

A read-only investigator read all three app TOMLs, architecture, ADR index and ADR0002/0003/0004/0009/0012/0013 completely, then inspected lifecycle validation, materialization, query filtering, readiness and traversal. It ran baseline tests and an ephemeral SQLite CLI probe. Final `git status --porcelain` was empty.

### Result

**measured:** the following commands passed, 92 tests total (54 overlap with EXP-002, so do not sum both reports):

```sh
cargo test -p pim-core --test readiness --test appspec_apps
# 10 + 8 passed
cargo test -p pim-core --lib
# 54 passed
cargo test -p pim-cli --test convenience_cli --test node_cli --test dag_cli
# 6 + 9 + 5 passed
```

**measured:** ephemeral SQLite probe output:

```text
deferred A: ready=0; blocked B=true
node list --status open: count=1
tombstone A: B ready=true; A shown tombstoned=true
edge list after tombstone: count=1
after edge rm: edge list count=0
Set status=closed: core=open effective=closed; --closed count=0
```

Probe used `pim --json --store sqlite:TMP/probe.db --namespace local`: init issue app; create A and B needing A; defer A; ready/explain and list open; tombstone A; ready/explain, show A and list B edges; remove edge and list again; create C; set property status=closed; show C and list --closed. IDs came from responses. An initial harness assumed empty `edges_out` serialized as an array; that field is omitted. Re-running via `edge list` succeeded. The future plan must persist an assertion-based reproducer, not rely on this transcript alone.

**inferred:** candidate selection and dependency satisfaction already differ, but not via universal participation. Corroborated by the probe and `crates/pim-core/src/appspec/readiness.rs:159–178,206–285`: issue deferred/in-progress work can block without being ready; gates and provenance evidence can block while never being candidates. This is not a general archive operation.

App evidence:

| App | Current meaning and coverage |
| :-- | :-- |
| Issue | `apps/issue.toml:18–37,50–143`: task/epic workflow, gates, parent/all-children roles; `crates/pim-core/tests/readiness.rs:111–208,259–300` exercises distinctions. |
| Guidance | `apps/guidance.toml:20–30,47–111`: active/superseded/retired, active-only recall, reactivation, retained supersession links. Passing CLI convenience test lines 106–187 checks explicit inspection after exclusion from recall. |
| Provenance | `apps/provenance.toml:38–52,66–117,175–181`: proposed/contested actionable, accepted/retracted done, source/evidence closed done. Convenience test lines 298–324 checks open evidence blocking claims. Retraction is assessment, not successful task completion. |

**inferred:** core status and app status compete rather than form independent dimensions. Corroborated by `appspec.rs:561–570,617–675`, `crates/pim-app/src/node.rs:276–300,363–390` and the probe: core closed wins; otherwise props.status wins. Effective-status filters and core open/closed filters differ. Frontend status mutation translates to Close or property-set/Reopen; direct Set is different. Guidance/claim vocabularies reject generic literal open/closed transitions. Legacy Node query filters core status (`crates/pim-node/src/facade.rs:108–150`); comparison to shared app filtering is source-backed but native behavior was not exercised here.

**inferred:** tombstone is not an archive primitive. Corroborated by probe, passing `readiness_ignores_other_namespaces_and_tombstones` and sources: local mutations/new incoming edges rejected (`store.rs:433–469`); monotonic boolean retains nodes/edges (`merge.rs:110–158,329–332`); tombstoned blockers count satisfied while missing targets do not (`readiness.rs:206–219`); no untombstone op (`model.rs:103–163`).

**inferred:** retained journal history does not imply current followability. Corroborated by the edge-removal probe and `merge.rs:198–220,333–352`. Replay accepts later same-ID adds, but public apply derives fresh identity (`store.rs:354–392`); this is not a public update API.

**inferred:** mixed-app dependency semantics require an explicit contract. Readiness selects candidates by namespace but traverses visible nodes using one supplied AppSpec's roles/done statuses (`readiness.rs:145–178,197–285`); source-spec edge validation in `store.rs:397–409,459–469` independently supports the concern. No destination-AppSpec dispatch was found. A mixed-app runtime probe is still required.

### Implications for Plan

Compare app-only default views, explicit reversible participation, and derived participation with overrides using identical fixtures. Specify default list, explicit-ID inspection, normal/historical traversal, candidacy, satisfaction, mutation and audit access for each node/edge condition. Separate shared replicated state from personal filtering. Evaluate all readiness roles and mixed-app, unbound and tenant scopes; do not infer general semantics from issue-only happy paths.

Lifecycle findings must precede edge-identity selection. Clarify assertion versus relation meaning, traversal under exclusion and restoration versus re-add before comparing identity strategies. Preserve domain distinctions rather than flattening retirement/retraction into issue completion.

### Recommendations

Persist assertion-based current-behavior probes and isolated candidate models. Cover exclude/restore for unfinished/completed nodes, lineage/evidence followability, incident edges and independent edge exclusion, missing targets, mixed-app/cross-namespace/tenant/raw scopes, closed-but-blocked explanations, status-property versus Close/Reopen and triggers, concurrent transitions and cold rebuild. Model results are not shipped implementation proof.

Additional existing commands identified, not executed by this investigator:

```sh
cargo test -p pim-core --test gate
cargo test -p pim-formula --test trigger_loop --test trigger_sync
cargo test -p pim-app --test short_node_ids
cargo test -p pim-git --test sync --test shapes
cargo test -p pim-sqlite --test shapes
bash scripts/binding-parity.sh
```

Preserve local-only triggers and inert external references. No production behavior, field count, vocabulary or edge API is selected.
