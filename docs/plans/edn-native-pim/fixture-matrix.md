---
type: Acceptance matrix
phase: P0
bead: pim-pan.1
status: P0-decided; accepted by controller 2026-11-15 (see evidence/P0.md)
created: 2026-11-15
author: James Dixson
---

# PIM EDN fixture and acceptance matrix

Each row gives a fixture, the phase that must make it pass, the governing contract
([contracts.md](contracts.md) section), the operation, the exact expected result and the row's
status. Positions are `line:column`, 1-based, with columns counted in Unicode scalar values (§D).
They were computed from the committed fixture bytes with
[probes/anchors/anchors.py](probes/anchors/anchors.py)
(`cd fixtures && uv run --no-project python -I ../probes/anchors/anchors.py`).

**Row status values.** `ready-P1`/`ready-P2`/… means the contract is settled and an implementation
must pass the row. `proposed (B-n)` means the expectation depends on an unaccepted decision; the
row is pinned now so it can be enabled later without guessing. `sketch` means only the structure
is settled.

**Catalog used by P1/P2 tests:** the exact bytes of `apps/issue.toml` (blake2b-256
`6756aa8d567d2049980ecea6f36a0fbf49f063c389c4d65b9be31804c86664c5`). They are passed explicitly
(C6.2), for example with `include_str!` in tests. Unless stated otherwise, operations use actor
`"planner"` and replica `"r-test"`.

## Positive fixtures

### F-01 — `fixtures/valid/issue-plan.edn` (complete issue plan)

| Phase | Contract | Operation | Expected | Status |
| :-- | :-- | :-- | :-- | :-- |
| P1 | C1–C3, §L.1–3 | parse + resolve | Accepted with zero diagnostics. Namespace `storage-plan`, app `issue` (unpinned; resolved hash as above). Resolved graph input as in the tables below. | ready-P1 |
| P1 | C2.2 | print(parse(bytes)) | Byte-identical to the input. | ready-P1 |
| P1 | §L.5 | semantic hash | Equal to F-02 and F-03, so all three share one hash value. Source hashes all differ. | ready-P1 |
| P2 | C9.3, §L.4 | `instantiate` into a fresh memory store | Success. `_config` holds one `appspec` node (props `name`=`issue`, `version`=1, `toml`=exact bytes, `hash` as above) and one active `binding` for `storage-plan`. The user namespace holds **exactly 13 iotas**, in the order below. Every create carries `app`=`issue`, `app_hash`=hash and `status`=`open`. | ready-P2 |
| P2 | K-6 | readiness (issue app builtin `ready`) | ready = **{`choose-engine`, `e1`, `research`}**. `decide` is blocked by `research` through `blocks`. | ready-P2 |
| P2 | C4.3 | alias resolution after apply | Each of the 4 node aliases and 4 edge aliases resolves to exactly one live entity, and these match the ids reported by `apply`. | ready-P2 |
| P2 | C4.7–8, C5.4 | instantiate F-01 twice with default replicas | Two instances with **different** node ids and equal semantic graphs. With the same injected replica `r-test`, ids are equal (K-13). | ready-P2 |
| P2 | C5.4 | instantiate into a store already holding F-01 | `destination_not_empty`. Destination unchanged. | ready-P2 |
| P3 | C8.1, C10 | claim `research` → ready | {`choose-engine`, `e1`}. `research` has `status`=`in_progress` and `assignee`=actor. | ready-P3 |
| P3 | C8.1 | close (complete) `research` → ready | {`choose-engine`, `decide`, `e1`} | ready-P3 |
| P3 | C8.1 | claim then close `decide` → ready | {`choose-engine`, `e1`} | ready-P3 |
| P3 | C7, C11.1 | save → close → reopen (`resume`) after the claim of `research` | Same node and edge ids, the identical ordered iota list including `at`, and the same ready set. A new writer session uses a new replica id. | ready-P3 |
| P4 | C11 | memory → SQLite freeze → reopen → export `.edn` → reload | Exact iota equality (canonical bytes and `at`), the same ids, actors, app binding and ready set. Subsequent lamport > max. | ready-P4 (B-1 for metadata) |

**Expected node lowering (F-01).** Status `open` is injected by `prepare_op` when absent and is
also authored here. Every node also gets props `app` and `app_hash`.

| Alias | Kind | Props (JSON, authored) | Labels |
| :-- | :-- | :-- | :-- |
| `choose-engine` | `epic` | `title`, `objective`, `review_process`=`"planning-review"`, `criteria`=`[{"id":"c1","text":"Decision cites the research report","verified_by":["decide"]}]` | `pim-alias:choose-engine` |
| `e1` | `epic` | `title`=`"Decide"` | `pim-alias:e1` |
| `research` | `task` | `title`, `status`=`"open"`, `process`=`"research"`, `params`=`{"question":"Which embedded storage engines suit an append-heavy event log?","min_sources":3}` | `pim-alias:research` |
| `decide` | `task` | `title`, `status`=`"open"`, `description`, `executor`=`{"kind":"agent","role":"worker"}`, `checks`=`[{"argv":["test","-s","{artifacts}/decision.md"]}]` | `pim-alias:decide`, `priority:p1` |

**Expected edge lowering (F-01).** Direction is from → to, written on `from`.

| Edge alias | Source form | Type | From → To | Props |
| :-- | :-- | :-- | :-- | :-- |
| `decision-input` | `(depends-on decision-input decide research {...})` | `blocks` | `decide` → `research` | `{"pim-alias":"decision-input","reason":"Decision must cite the research"}` |
| `membership-decide` | `(contains membership-decide e1 decide)` | `parent-child` | `decide` → `e1` | `{"pim-alias":"membership-decide"}` |
| `membership-e1` | `(contains membership-e1 choose-engine e1)` | `parent-child` | `e1` → `choose-engine` | `{"pim-alias":"membership-e1"}` |
| `membership-research` | `(contains membership-research e1 research)` | `parent-child` | `research` → `e1` | `{"pim-alias":"membership-research"}` |

**Expected user-namespace iota order (F-01, §L.3).** Lamports are relative: the `_config`
closure is written first, so absolute values are offset. The order and content are pinned:
1 `create epic` choose-engine · 2 `create task` decide · 3 `create epic` e1 · 4 `create task`
research · 5 `label_add pim-alias:choose-engine` · 6 `label_add pim-alias:decide` · 7
`label_add priority:p1` (decide) · 8 `label_add pim-alias:e1` · 9 `label_add pim-alias:research`
· 10 `edge_add blocks decision-input` · 11 `edge_add parent-child membership-decide` · 12
`edge_add parent-child membership-e1` · 13 `edge_add parent-child membership-research`.

**Oracle evidence.** [probes/issue-plan-oracle](probes/issue-plan-oracle/) hand-applies exactly
this plan with real `pim-core` and `apps/issue.toml`, without the `_config` closure or real hash
(placeholder `app_hash`). [output.txt](probes/issue-plan-oracle/output.txt) (exit 0) shows the
13-iota order above and these ready sets: instantiate {choose-engine, e1, research};
research `in_progress` {choose-engine, e1}; research `closed` {choose-engine, decide, e1};
decide `closed` {choose-engine, e1}. It also shows: a `research`→`decide` blocks edge is refused
with `conflict` and the journal is unchanged; a batch with kind `story` is refused with
`appspec_violation` and the journal is unchanged; `deferred`→`in_progress` is
`illegal_transition`; parallel `related` edges have distinct ids; the same replica gives the same
ids and a different replica gives different ids.

### F-02 — `fixtures/valid/issue-plan.generic.edn` (generic forms only)

| Phase | Contract | Operation | Expected | Status |
| :-- | :-- | :-- | :-- | :-- |
| P1 | C3.2, §L.5 | parse + resolve | Resolved graph input and semantic hash **identical** to F-01. Status written as a string `"open"` equals the keyword `:open`; `:kind "agent"` equals `:agent`. | ready-P1 |
| P2 | §L.3 | instantiate with replica `r-test` | Iota list identical to F-01 under the same replica, actor and `at`-independent fields. Equal ids. | ready-P2 |

### F-03 — `fixtures/valid/issue-plan.reformatted.edn` (reordered, commented, with a discard)

| Phase | Contract | Operation | Expected | Status |
| :-- | :-- | :-- | :-- | :-- |
| P1 | C1.2, C2.2, §L.5 | parse + resolve | Accepted. The `#_(issue scratch ...)` discard is trivia: it declares nothing and reserves no alias. Semantic hash equal to F-01; source hash different. No-op print is byte-identical. | ready-P1 |
| P2 | §L.3 | instantiate with replica `r-test` | Ids equal to F-01, because lowering order is canonical rather than document order. | ready-P2 |

### F-04 — `fixtures/valid/research-process.edn` (process definition, Momotron research)

| Phase | Contract | Operation | Expected | Status |
| :-- | :-- | :-- | :-- | :-- |
| P1 | C1, C2, §G | parse (syntax + envelope only) | Accepted. Role `:definition`, one namespace `research-process`, app `process`. | ready-P1 |
| P1/P2 | C6.3 | resolve with the issue-only catalog | `app_unresolved` [`process`] @ 8:37. Nothing applied. | ready-P1 |
| P5/P6 | C12 | resolve and instantiate with the catalog = issue + S-03 (`process-app.sketch.toml`, blake2b-256 `5d7efede743c92a5ff5bf12b70f62c23675df0190b3e059bf8a25024105203a7`) | Resolved graph below: **10 nodes, 18 edges** (9 `sequence-flow` + 9 `element-of`) and 10 alias labels, giving **exactly 38 user-namespace iotas** in the measured order below. No diagnostics, no `conflict`. Every create gets the injected `status`=`"open"`. | ready-P6 (B-6 accepted) |
| P6 | C12 | definition validation | Passes every C12 rule: 1 start, 1 end, all reachable, gateway flows labelled `accept`/`refine` ⊆ `outcomes`, `default`=`refine`, acyclic, no ambiguous join. | ready-P6 (B-6 accepted) |
| P6 | C12 | ready set of the definition itself | Not applicable: a definition is not a run. S-03 enables no `readiness` builtin, so `ready` on this namespace is `invalid_args` ("no such verb"). Measured for information only: the unexposed core `readiness()` function reports all 10 nodes ready, because there are no blocking edges and the default `actionable_statuses` is `["open"]`. This must never be presented as process activation. | ready-P6 (B-6 accepted) |
| P6 | C12 | runs (traces T1–T6 below) | As listed. | ready-P6 (B-5 accepted) |

**Expected node lowering (F-04).** Qualified alias `research/<element>`. Every node also gets
`app`, `app_hash` and the initial `status`. Keys keep Momotron's spelling (C1.7).

| Qualified alias | Kind | Props (authored, JSON) |
| :-- | :-- | :-- |
| `research` | `process` | `title`=`"Research"`, `version`=`"1.0.0"`, `kind`=`"general"`, `description` (exact Momotron text), `parameters`=`{"question":{"type":"string","required":true,"description":"The research question."},"min_sources":{"type":"integer","default":3,"description":"Minimum independent sources to cite."}}`, `outputs`=`["report"]` |
| `research/start` | `start-event` | none |
| `research/retrieve` | `task` | `title`, `executor`=`{"kind":"agent","role":"agents/retriever.md"}`, `outputs`=`["sources"]`, `rework`=`{"max_cycles":2}` |
| `research/assess` | `task` | `title`, `executor` (role `agents/assessor.md`), `outputs`=`["assessed-sources"]` |
| `research/synthesize` | `task` | `title`, `executor` (role `agents/synthesizer.md`), `outputs`=`["draft"]` |
| `research/critique` | `task` | `title`, `description`=`"Set outputs.route to \"accept\" or \"refine\"."`, `executor` (role `agents/critic.md`) |
| `research/sufficient` | `exclusive-gateway` | `title`=`"Sufficient?"`, `outcomes`=`["accept","refine"]`, `default`=`"refine"` |
| `research/refine` | `task` | `title`, `executor` (role `agents/refiner.md`), `rework`=`{"max_cycles":2}` |
| `research/package` | `task` | `title`, `executor` (role `agents/packager.md`), `outputs`=`["report"]`, `checks`=`[{"name":"citations","argv":["{python}","{process}/scripts/check_citations.py","{artifacts}","{param:min_sources}"]}]` |
| `research/end` | `end-event` | none |

**Expected edge lowering (F-04).** Every edge also carries prop `pim-alias` = its qualified alias.

| Qualified alias | Type | From → To | Other props |
| :-- | :-- | :-- | :-- |
| `research/f1` | `sequence-flow` | start → retrieve | none |
| `research/f2` | `sequence-flow` | retrieve → assess | none |
| `research/f3` | `sequence-flow` | assess → synthesize | none |
| `research/f4` | `sequence-flow` | synthesize → critique | none |
| `research/f5` | `sequence-flow` | critique → sufficient | none |
| `research/f6` | `sequence-flow` | sufficient → package | `{"outcome":"accept"}` |
| `research/f7` | `sequence-flow` | sufficient → refine | `{"outcome":"refine"}` |
| `research/f8` | `sequence-flow` | refine → package | none |
| `research/f9` | `sequence-flow` | package → end | none |
| `research/<el>#element-of` (×9: start, retrieve, assess, synthesize, critique, sufficient, refine, package, end) | `element-of` | `<el>` → `research` | none |

These match `momotron/.../research/process.yaml` edges one to one. Membership edges are generated,
with no ownership or cascade semantics (C12).

**Measured iota order (F-04, §L.3), with relative lamports (the `_config` closure comes first in a
real instantiate).** Creates 1–10 by qualified alias: `research` (process), `research/assess`,
`research/critique`, `research/end`, `research/package`, `research/refine`,
`research/retrieve`, `research/start`, `research/sufficient`, `research/synthesize`. Labels
11–20: `pim-alias:<alias>` in the same order. Edges 21–38 by qualified alias in byte
order: 21 `research/assess#element-of`, 22 `research/critique#element-of`, 23
`research/end#element-of`, 24–32 `research/f1`…`research/f9`, 33 `research/package#element-of`,
34 `research/refine#element-of`, 35 `research/retrieve#element-of`, 36
`research/start#element-of`, 37 `research/sufficient#element-of`, 38
`research/synthesize#element-of`.

**Oracle evidence.** [probes/process-definition-oracle/output.txt](probes/process-definition-oracle/output.txt)
(exit 0) parses S-03 with real `AppSpec::from_toml` and applies this plan in one batch with real
`pim-core`: `apply => Ok(38)`, predicted ids == applied ids, `blocking_edge_types={}`, and every
create has `status="open"`. Core-layer behaviour of the profile's negative shapes: a
`sequence-flow` cycle (`work → again → work`) is **accepted by core** (`Ok(4)`); a flow into a
`start-event` is `appspec_violation` [`edge_kind_not_allowed`] with the journal unchanged; a
`task` without `executor` is `appspec_violation` [`missing_required_prop`].

**Proposed run traces (P6; B-5), derived from Momotron `settle`/`classify` (§M).**

| Trace | Steps | Expected |
| :-- | :-- | :-- |
| T1 accept | Start run R1. Complete retrieve, assess and synthesize. Complete critique with `outputs.route`=`accept`. The gateway selects `accept`. Complete package. | Ready sets in order: {retrieve} → {assess} → {synthesize} → {critique} → {sufficient} → {package} (refine **skipped**) → none. `end` auto-succeeds and R1 completes. Final states: refine=`skipped`, all others `succeeded`. |
| T2 refine | Same as T1 but route=`refine` | After the gateway: {refine}. `package` is waiting (f6 inactive, f8 pending). After refine: {package}. Completed, nothing skipped. |
| T3 default | critique gives no `route` | The gateway uses `default`=`refine`, then as T2. |
| T4 two runs | Start R1 and R2 from the same definition; complete R1/retrieve | Disjoint run, occurrence and attempt ids. R2 ready is still {retrieve}. |
| T5 retry | retrieve attempt 1 fails its checks, attempt 2 succeeds (`max_cycles` 2) | One occurrence with **two** attempts; attempt 1 is kept with its failure. A third failure blocks the occurrence. |
| T6 resume | Close and reopen R1 after critique | Same ids, history and next ready set ({sufficient}). |

## Sketch fixtures

| ID | Fixture | Phase | Contract | Expected | Status |
| :-- | :-- | :-- | :-- | :-- | :-- |
| S-01 | `fixtures/sketch/app-definition-issue.sketch.edn` | P5 | C5.1, C6.7, B-3/B-4 | Valid EDN with role `:app-definition`. Under Option A the completed document must compile to an AppSpec **semantically equal** to `AppSpec::from_toml(apps/issue.toml)`: same kinds, label sets, edge types, readiness, transitions and commands. Its `app_hash` is blake2b of the generated TOML, so it differs from the shipped hash. The `(form ...)` declarations are proposed (B-3). | sketch |
| S-03 | `fixtures/sketch/process-app.sketch.toml` | P5/P6 | C12, B-6 | **Proposed** `process` AppSpec. Parsed by `AppSpec::from_toml` without error (measured). blake2b-256 `5d7efede743c92a5ff5bf12b70f62c23675df0190b3e059bf8a25024105203a7`. Must not be copied to `apps/` before B-6. | ready-P6 (B-6 accepted) |
| S-02 | `fixtures/sketch/instance-issue-plan.sketch.edn` | P3/P4 | C7.2, C11.1, C10.2 | Structure only: header, `_config` and user `journal` sections, per-event digest, `end` trailer. P3 generates and pins the real file from F-01 after claiming `research` (17 events in the sketch's accounting: 2 shown for `_config` + 13 instantiate + 2 claim Sets; the real `_config` count is whatever `import_spec`/`bind` write). | sketch |

## Negative fixtures (`fixtures/invalid/`)

All P1 rows except those marked P2/P6 must fail **before** any store is created. Every P2 row
must leave a fresh store's journal empty (zero partial writes).

| ID | File | Phase | Contract | Expected diagnostic (code [rule/detail] @ line:col) | Status |
| :-- | :-- | :-- | :-- | :-- | :-- |
| N-01 | `unknown-form.edn` | P1 | C3.6 | `unknown_form` [`story`] @ 5:6 | ready-P1 |
| N-02 | `bad-arity.edn` | P1 | C3.6 | `bad_arity` [`depends-on` expects 3–4 args, got 2] @ 6:5 | ready-P1 |
| N-03 | `duplicate-alias.edn` | P1 | §L.1 | `duplicate_alias` [`research`] @ 6:17; related 4:12 | ready-P1 |
| N-04 | `unresolved-reference.edn` | P1 | §L.2 | `unresolved_reference` [`reserach`] @ 4:39 (forward refs to `decide`/`research` resolve) | ready-P1 |
| N-05 | `missing-format.edn` | P1 | §G | `missing_header_key` [`:format`] @ 2:6 | ready-P1 |
| N-06 | `unknown-format.edn` | P1 | §G | `unknown_format` [`:momotron/plan`] @ 2:15 | ready-P1 |
| N-07 | `unsupported-version.edn` | P1 | §G | `unsupported_version` [2] @ 2:38 | ready-P1 |
| N-08 | `unknown-role.edn` | P1 | C5.1 | `unknown_role` [`:template`] @ 2:46 | ready-P1 |
| N-09 | `missing-role.edn` | P1 | C5.1 | `missing_header_key` [`:role`] @ 2:6 | ready-P1 |
| N-10 | `unknown-header-key.edn` | P1 | §G | `unknown_header_key` [`:schema`] @ 2:58 | ready-P1 |
| N-11 | `set-in-props.edn` | P1 | C1.3 | `unsupported_construct` [set] @ 4:46 | ready-P1 |
| N-12 | `tag-in-props.edn` | P1 | C1.3 | `unsupported_construct` [tag `#inst`] @ 4:45 | ready-P1 |
| N-13 | `char-in-props.edn` | P1 | C1.3 | `unsupported_construct` [character] @ 4:47 | ready-P1 |
| N-14 | `symbol-in-value.edn` | P1 | C1.6 | `symbol_in_value` [`alice`] @ 4:47 | ready-P1 |
| N-15 | `list-in-value.edn` | P1 | C1.3 | `unsupported_construct` [list in value] @ 4:46 | ready-P1 |
| N-16 | `duplicate-map-key.edn` | P1 | C1.5 | `duplicate_map_key` [`:title`] @ 4:40 | ready-P1 |
| N-17 | `duplicate-property-key.edn` | P1 | C1.7 | `duplicate_property_key` [`title`] @ 4:40 | ready-P1 |
| N-18 | `integer-out-of-range.edn` | P1 | C1.6 | `integer_out_of_range` @ 4:48 | ready-P1 |
| N-19 | `bigdec.edn` | P1 | C1.3 | `unsupported_construct` [bigdec `1.5M`] @ 4:50 | ready-P1 |
| N-20 | `reader-macro.edn` | P1 | C1.4 | `invalid_token` [`'`] @ 4:29 | ready-P1 |
| N-21 | `not-pim-document.edn` | P1 | C1.1 | `not_pim_document` @ 2:1 | ready-P1 |
| N-22 | `extra-top-level-form.edn` | P1 | C1.1 | `extra_top_level_form` @ 5:1 | ready-P1 |
| N-23 | `unbalanced.edn` | P1 | §D | `unbalanced_delimiter` @ 3:3 (innermost unclosed opener, `(namespace`) | ready-P1 |
| N-24 | `extension-mismatch.toml` | P1 | C13 | Path load: `unsupported_extension` (file-level, no span). Loading the same bytes through the string API is accepted. | ready-P1 |
| N-25 | `yaml-content.edn` | P1 | C1.4 | `invalid_token` [symbol contains `:`] @ 1:1 | ready-P1 |
| N-26 | `reserved-property.edn` | P1 | C3.7 | `reserved_property` [`app_hash`] @ 4:40 | ready-P1 |
| N-27 | `blocking-cycle.edn` | P2 | C9.5 | `conflict` (blocking cycle) at the declaration `(depends-on b-needs-a` @ 7:5, alias `b-needs-a`. Journal empty. | ready-P2 |
| N-28 | `unknown-status.edn` | P2 | C9.5 | `appspec_violation` [`unknown_status`] @ 4:5, alias `research`. Journal empty. | ready-P2 |
| N-29 | `missing-required-prop.edn` | P2 | C9.5 | `appspec_violation` [`missing_required_prop`] @ 4:5, alias `research`. Journal empty. | ready-P2 |
| N-30 | `multi-namespace.edn` | P1 | C9.2 | `multi_namespace_unsupported` @ 5:3 | ready-P1 |
| N-31 | `app-unresolved.edn` | P1 | C6.3 | `app_unresolved` [`nosuch`] @ 3:22 | ready-P1 |
| N-32 | `app-hash-mismatch.edn` | P1 | C6.1 | `app_hash_mismatch` @ 3:38 | ready-P1 |
| N-33 | `app-locator.edn` | P1 | C6.2 | `app_locator_unsupported` @ 3:22. No file or network access. | ready-P1 |
| N-34 | `invalid-alias.edn` | P1 | §G | `invalid_alias` [`plan/research`] @ 4:12 | ready-P1 |
| N-35 | `missing-app.edn` | P1 | C6.1 | `app_required` @ 3:16 | ready-P1 |
| N-36 | `process-cycle.edn` | P6 | C12 | With S-03: `invalid_process` [`process_cycle_unsupported`] at the cycle-closing flow `(sequence-flow f3` @ 12:7, from **profile validation before apply**. Core alone would accept this cycle (measured, F-04 oracle), so a P6 that skips profile validation fails this row. Before B-6: `app_unresolved`. | ready-P6 (B-6 accepted) |
| N-37 | `process-parallel.edn` | P6 | C12 | With S-03 (the vocabulary lists `parallel-gateway` as known-unsupported; S-03 has no such kind): `unsupported_bpmn_construct` [`parallel-gateway`] @ 7:8. Before B-6: `app_unresolved`. | ready-P6 (B-6 accepted) |
| N-38 | `process-undeclared-outcome.edn` | P6 | C12 | With S-03 (profile validation; core does not check outcome labels): `invalid_process` [`undeclared_outcome` `middle`] @ 9:45. Before B-6: `app_unresolved`. | ready-P6 (B-6 accepted) |
| N-39 | `instance-role-to-instantiate.edn` | P2 | C5.3 | `instantiate`: `role_mismatch` [`:instance`] @ 3:46, checked before the body | ready-P2 |

## Generated cases (built in tests, not committed files)

| ID | Phase | Contract | Input | Expected | Status |
| :-- | :-- | :-- | :-- | :-- | :-- |
| G-01 | P1 | C1.10 | F-01 with a property value nested so the total collection depth is exactly 128 | Accepted | ready-P1 |
| G-02 | P1 | C1.10 | Same as G-01 with depth 129 | `depth_limit_exceeded` at the 129th opener | ready-P1 |
| G-03 | P1 | C1.10 | 100,000 `[` characters | `depth_limit_exceeded`; no panic, no abort (run in a child process or thread) | ready-P1 |
| G-04 | P1 | C1.10 | 16 MiB + 1 byte | `size_limit_exceeded`, no span | ready-P1 |
| G-05 | P1 | C1.1 | UTF-8 BOM + F-01 | `invalid_encoding` @ 1:1 | ready-P1 |
| G-06 | P1 | C1.1 | F-01 with byte `0xFF` inside a string | `invalid_encoding` at that byte offset | ready-P1 |
| G-07 | P1 | C1.10, §D | Every byte-prefix truncation of F-01 and F-04 | Deterministic error (identical on repeat runs); never a panic | ready-P1 |
| G-08 | P1 | C2.2 | F-01..F-04, S-01, S-02 | print(parse(x)) == x | ready-P1 |
| G-09 | P1 | parser-selection oracle | F-01..F-04, S-01, S-02 and generated valid documents | PIM generic value == `edn-format =3.3.0` value | ready-P1 |
| G-10 | P1 | C1.1 | empty file; whitespace and comments only | `not_pim_document`, no span | ready-P1 |
| G-11 | P1 | C1.6 | `1e999`; `"\ud800"` | `float_out_of_range`; `invalid_escape` | ready-P1 |
| G-12 | P1 | C1.8a/b | prop value float `1.0` | Read as a JSON **float** (not an integer). Canonical print is `1.0`. `canonical_json` text is `1.0`. | ready-P1 |
| G-13 | P1 | C1.8a/b | `-0.0` | Read as f64 with the sign bit set. Prints `-0.0`, and `canonical_json` gives `-0.0`. The value is distinct from `0.0` at the bytes and digest level, although `serde_json` `Number` equality treats them as equal. | ready-P1 |
| G-14 | P1 | C1.8a/b | `0.1` | Prints `0.1`; read is bit-exact (`0x3FB999999999999A`). | ready-P1 |
| G-15 | P1 | C1.8a/b | `1e300` (and the printed form `1e+300`) | Both read to the same bits. Canonical print is `1e+300`. | ready-P1 |
| G-16 | P1 | C1.8a/b | `5e-324` | Smallest subnormal, read bit-exact. Prints `5e-324`. | ready-P1 |
| G-17 | P1 | C1.8a | `-9223372036854775808` (i64::MIN) | Accepted as an integer. Prints the same digits. Not `integer_out_of_range`. | ready-P1 |
| G-18 | P1/P4 | C1.8b, C11.6 | 100,000 random finite f64 (fixed seed) as prop values, and as event payload values in an instance document | EDN print → EDN read → `canonical_json` is byte-identical for every value. Per-event digests match. No value passes through `serde_json`'s default text parser (K-15). | ready-P1 (P4 for instance docs) |

## App-resolution cases (generated catalog entries)

| ID | Phase | Contract | Input | Expected | Status |
| :-- | :-- | :-- | :-- | :-- | :-- |
| A-01 | P1 | C3.5 | Catalog = `apps/issue.toml` bytes with `[app] name = "issue-x"` plus an appended `[[label_sets]] name = "pim-alias"` (`values = ["x"]`); document = F-01 with `{:app issue-x}` | `reserved_label_set` [`pim-alias`] at app resolution, anchored on the `:app` value. No declarations processed. | ready-P1 |
| A-02 | P1 | C3.5 | Catalog app that declares a kind named `label` (collides with the generic `label` form) | `form_name_collision` [`label`] at app resolution | ready-P1 |

## Operational cases (P3/P4; built from F-01)

| ID | Phase | Contract | Scenario | Expected | Status |
| :-- | :-- | :-- | :-- | :-- | :-- |
| O-01 | P3 | C10.2 | claim with a stale `expected_frontier` | `revision_conflict`; file bytes unchanged | ready-P3 |
| O-02 | P3 | C10.1, C10.3 | two concurrent processes claim `research` | exactly one succeeds; the other gets `conflict` (`assignee_set_to_other`) or `lock_unavailable`; the file holds exactly one claim | ready-P3 |
| O-03 | P3 | C8.4 | batch {set title on `decide`, set status `deferred`→`in_progress`} | `appspec_violation` [`illegal_transition`]; file, clock and journal unchanged | ready-P3 |
| O-04 | P3 | C10.1 | crash injected after the temp write, before rename | the last committed file is intact and reloadable; the temp file is ignored or cleaned | ready-P3 |
| O-05 | P3 | C8.5 | `edit` a definition's `decide` title with a stale source hash | `stale_document`; source unchanged | ready-P3 |
| O-06 | P3 | C8.5 | `edit` `decide` title | only that string's bytes change; comments and layout preserved; reparse diff = {decide.title} | ready-P3 |
| O-07 | P3 | C8.2, C4.6 | `update` that changes `decision-input` props | `edge_payload_update_unsupported` (until #28) | ready-P3 |
| O-08 | P3 | C8.2 | `update` that drops the `e1` declaration | `structural_removal_unsupported` | ready-P3 |
| O-09 | P3 | C3.8 | load/instantiate F-01 with process-spawn monitoring | no subprocess, agent or check executed | ready-P3 |
| O-10 | P4 | C11.5 | restore the same instance twice into one SQLite file | second call: `already_restored`, no write | ready-P4 |
| O-11 | P4 | C11.5 | restore into a SQLite store holding other data | `destination_not_empty`; destination byte-unchanged | ready-P4 |
| O-12a | P4 | C11.3 (6) | Copy of the restored instance in which the `value` of the claim `set status` event is changed to `"closed"`, keeping its stamp and its old per-event and trailer digests | `digest_mismatch` at that event (step 6); the destination is never compared | ready-P4 |
| O-12b | P4 | C11.3 (10), C11.5 (b) | Same alteration, but with that event's per-event digest and the trailer digest recomputed; restored into a SQLite store that already holds the original instance. A `set` event derives no id, so step 8 passes. | `restore_conflict` (step 10b takes precedence over `destination_not_empty`); destination byte-unchanged | ready-P4 |
| O-13 | P4 | C11.3 (9) | Instance with the whole `_config` journal section removed, and `end` `:events` and trailer digest recomputed to match | `incomplete_closure` (no appspec/binding for the namespace; steps 2–8 pass) | ready-P4 |
| O-14 | P4 | C11.3 (2) | (i) the last `event` removed with the trailer unchanged; (ii) the `end` form removed | `partial_document` in both variants (step 2 runs before any digest check) | ready-P4 |
| O-15 | P4 | C11.3 | event with an extra field `"x"` | `unknown_event_field` | ready-P4 |
| O-16 | P4 | C11.3 (8) | A create event's `target` changed to another valid 64-hex id, with that event's per-event digest **and** the trailer digest recomputed | `identity_mismatch` (steps 2–7 pass) | ready-P4 |
| O-17 | P4 | C11.6 | a prop holding u64 18446744073709551615 | export refused: `nonrepresentable_value` | ready-P4 |
| O-18 | P4 | C11.4 | resume after restore, then claim | new iota lamport > max restored lamport; new replica id | ready-P4 |
