---
type: Design
okf_spec: OKF-PLAN
description: Accepted-ADR provisions, verified source anchors, operator authority and stable LC/EI/CM requirement IDs for the lifecycle and edge-identity investigation.
---
# Grounding: lifecycle and edge identity (plan-006, Issue 1.1)

All anchors are `path:line` at execution-start commit `e0d3abc` (production source unchanged
since baseline `60e5caa`). Every anchor in sections 2–3 was re-read for this document.
Labels follow the plan's evidence discipline: **source** (read at `e0d3abc`), **inferred**,
**decision question**. Nothing here is a measurement. Probes in Issues 1.2–4.2 provide those.
Scenario IDs (`S-…`) are defined in [scenario-matrix.md](scenario-matrix.md).

## 1. Status of this document

- It records **accepted** provisions and **current** behaviour. Everything labelled
  "possible partial supersession" is a question a **proposed** ADR may raise. It is not a
  decision. No accepted ADR is amended by this plan (plan Approach; risk R7).
- Shipped behaviour is not operator approval
  ([decision-authority](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/references/decision-authority.md) lines 19–21).

## 2. Accepted ADR provisions

### 2.1 ADR 0002: content-hash ids and namespaces (accepted)

| Provision (source) | Reuse | Possible partial supersession (proposed only) | Must preserve |
| :-- | :-- | :-- | :-- |
| Node/Edge/Ref id = sha256 of canonical JSON of the creating iota, derived id zeroed, `at` excluded (`docs/adr/0002-content-hash-ids-and-namespaces.md:30-38`) | Birth identity for any new node/edge/participation op | None. Strategy C (relation key) would change *edge* identity semantics; it must be argued against this clause | Legacy ids/bytes never recomputed or rewritten |
| `ns` hashed into ids; tenant handles isolate; cross-ns edges per ADR 0012 (`0002:80-96`) | Namespace as the tenant dimension | None | Tenant isolation; unrestricted cross-namespace edges |
| "Live means not tombstoned, including closed and app-inactive nodes"; tombstones resolve by full id (`0002:67-75`) | Explicit-ID inspection of non-live nodes | A participation state may need its own collision-set rule (decision question) | Full-ID inspection of tombstones |
| Same iota stream yields same ids on every backend (`0002:119-121`) | Rebuild equivalence | None | Cross-backend id equality |

### 2.2 ADR 0003: open kind and AppSpec (accepted)

| Provision (source) | Reuse | Possible partial supersession | Must preserve |
| :-- | :-- | :-- | :-- |
| Core knows only `"open"`/`"closed"` for `Node.status`; tombstoned nodes reject further ops (`0003-open-kind-and-appspec.md:32-37`) | Structural core / app-declared semantics split | The open/closed precedence rule may be **partially superseded** by a lifecycle ADR (see audit clarification) | Core knows no app vocabulary |
| AppSpec validates at `apply` only; "Nothing is validated at fold or replay" (`0003:46-49`) | Replay stays total | None | Old journals replay under newer specs |
| Audit clarification: core status and `props.status` have precedence rules, not independent dimensions; #7 must distinguish them; "This record does not approve new lifecycle primitives" (`0003:71-76`) | Mandate for this investigation | The precedence rule is the main supersession candidate (LC-27) | No primitive approved by implication |
| AppSpec applies per namespace (`0003:82-83`); stricter spec over old journal is a lint concern, not a replay concern (`0003:89-91`) | AppSpec version-change handling (LC-29) | None | Replay never rejects |

### 2.3 ADR 0004: first-class edges (accepted)

| Provision (source) | Reuse | Possible partial supersession | Must preserve |
| :-- | :-- | :-- | :-- |
| `Edge { id, from, to, ty, props }`; `EdgeId` from the zeroed `EdgeAdd` iota (`0004-first-class-edges.md:29-32`) | Birth hash as edge identity (A and B) | C would supersede this clause | Existing EdgeIds |
| Removal is a tombstone of presence; per-edge `(stamp, present)` LWW; no hard delete (`0004:36-40`) | Removal semantics | Participation may be distinguished from presence (LC-32, EI-19) | Removal history retained in the journal |
| Same-ID later `EdgeAdd` on replay replaces wholesale and can restore presence; **not** a public update API; `Store::apply` derives a fresh id (`0004:41-46`) | Current behaviour baseline (EI-02, EI-03) | B would add an identity-preserving update; proposal only | No new API without operator decision |
| Blocking types AppSpec-declared; write-time cycle check (`0004:47-58`); merged cycles reported by readiness (`0004:66-69`; **measured: contradicted**, F2 `pim-fqy` / F3 `pim-pw6`, Issue 5.1 R5.1-C5) | Cycle semantics under any lifecycle | None | Write-time cycle rejection |
| "Edge removal does not delete history" (`0004:70-71`); per-prop edge merge not provided, model as node instead (`0004:72-73`) | Audit access (LC-35); EI-18 framing | Per-property edge updates would supersede `0004:72-73` | Journal history |
| Audit clarification: options A/B/C, "No option is selected", operator leaning toward B, deferred until lifecycle investigation completes; define relationship instance vs evidence assertion first (`0004:78-102`) | The EI decision space | This plan may *recommend*; acceptance is separate | Lifecycle before identity ordering |

### 2.4 ADR 0009: gates and loops (accepted)

| Provision (source) | Reuse | Possible partial supersession | Must preserve |
| :-- | :-- | :-- | :-- |
| `Close` event = Op::Close moving open→closed; `GateResolved` = gate became closed or `status = resolved` (`0009-gates-and-loops.md:29-31`) | Which transitions are observable events | A participation op must state whether it emits an event (LC-12) | Event definitions |
| Triggers fire **only** on local `Store::apply`, never on sync + rebuild (`0009:53-55`, `0009:67-70`); cold rebuild never re-runs side effects (`0009:99-100`) | Trigger contract for every candidate | None | Local-write-only triggers |
| Pour-key reconcile **tombstones** duplicate roots (`0009:77-83`) | Tombstone used as a discard mechanism (D7, owed) | Changing tombstone satisfaction (LC-25) affects D7; record as consequence only | No change to #8/D7 design here |
| Triggers never fail or undo the write (`0009:89-91`) | Same for any lifecycle event | None | Non-rollback |
| #8 gate types/authority captured separately; no redesign approved (`0009:141-144`) | Interface constraint only | None | #8 out of scope |

### 2.5 ADR 0012: CLI surface and journal bindings (accepted, Amendments 1–2)

| Provision (source) | Reuse | Possible partial supersession | Must preserve |
| :-- | :-- | :-- | :-- |
| Active binding = the **open** `binding` node with greatest `(created_at, id)`; rebinding **closes** prior bindings (`0012-cli-surface-and-journal-bindings.md:61-64`) | Core Close is in use as "inactive binding" in `_config` | A lifecycle ADR must state how `_config` Close maps (CM-11) | Binding resolution semantics |
| Unbound namespace = generic mode, no validation, no app verbs (`0012:79-81`); `--raw` attaches no spec (`0012:93-95`) | Unbound/raw scope (LC-30) | None | Raw writes remain possible |
| Cross-namespace edges allowed, validated by the source spec only; destination spec not consulted; tenant handles still isolate (`0012:104-110`) | Mixed-app scope (LC-10, LC-28) | Destination-spec readiness interpretation is a decision question | Unrestricted cross-namespace edges |
| `Store` holds one spec for every namespace (`0012:161`) | Baseline for mixed-app readiness | Same as above | — |
| Provenance `[readiness]`: accepted **and** retracted are done; supports/refutes blocking `blocker` role (`0012:234-241`) | Domain distinction examples | Retraction-as-done may be revisited (LC-15) | Cross-kind `done_statuses` remains app-declared |
| Bindings mirror payload; legacy `PimStore`/`pim.Store` retained; shared facade (`0012:294-302`) | Native compatibility surfaces (CM-06) | None | Legacy native APIs |

### 2.6 ADR 0013: external references (accepted boundary)

| Provision (source) | Reuse | Possible partial supersession | Must preserve |
| :-- | :-- | :-- | :-- |
| `ExternalRef` is a pointer; apply/fold/rebuild/sync never fetch, read, resolve or execute (`0013-external-references-and-resolution-boundary.md:29-37`) | Historical traversal stays in-graph | None | **No reference retrieval during apply/fold/rebuild/sync** |
| `RefId` identifies the add event, not content (`0013:38-41`) | Same rule for any edge citation | None | Stored locator text unchanged |
| Resolution is host-explicit; presence in a synced graph grants no access (`0013:42-48`) | Audit access never implies dereference | None | Inert pointer boundary |
| Broken/private references never fail rebuild (`0013:55-57`, `0013:77-78`) | Missing-target tolerance | None | — |

### 2.7 docs/architecture.md (consolidation; adds no decisions, `docs/architecture.md:10-16`)

- Iota ops: `Create, Set, Close, Reopen, Tombstone, EdgeAdd, EdgeRemove, LabelAdd, LabelRemove,
  RefAdd, RefRemove, Comment, GateResolve`. Fold is deterministic and order-independent. Cold
  rebuild equals live projection (`docs/architecture.md:51-60`).
- No public identity-preserving edge update; pending operator decision (`architecture.md:81-84`).
- Readiness from AppSpec roles `dependency`, `blocker`, `parent`, `children` plus gate state,
  with `bd ready` parity (`architecture.md:98-103`).
- Tenant isolation by handle; git has no per-ref read ACL (`architecture.md:126-127`).
  References are opaque pointers (`architecture.md:131-135`).
- Triggers fire after local apply only (`architecture.md:152-160`). CLI envelope
  `{schema_version, ok, data|error}` (`architecture.md:168-170`).

## 3. Current-behaviour source anchors (verified at `e0d3abc`)

| # | Behaviour | Anchor | Label |
| :-- | :-- | :-- | :-- |
| A1 | `effective_status`: core `closed` wins; else string `props.status`; else core status | `crates/pim-core/src/appspec.rs:561-570` | source |
| A2 | `Close`/`Reopen` validated as transitions to `closed`/`open` from the effective status. A bound guidance/claim kind rejects them as `unknown_status` | `appspec.rs:619-631`, `appspec.rs:655-673` | source |
| A3 | Create injects `props.status = initial_status` when a spec is attached | `appspec.rs:579-590` | source |
| A4 | `status_ops`: `closed` → Close; from core-closed → Set status + Reopen; else Set status | `crates/pim-app/src/node.rs:275-289` | source |
| A5 | `node reopen` sets the kind's initial status (if a status prop exists) then Reopen | `node.rs:539-561` | source |
| A6 | `node list`: excludes tombstoned; `--status` tests effective status; `--open/--closed` test core status | `node.rs:364-392` | source |
| A7 | Node JSON carries both `status` (core) and `effective_status` | `node.rs:291-300` | source |
| A8 | Readiness candidates: nodes in `ns`, not tombstoned; ready = not blocked ∧ actionable effective status ∧ kind not excluded. Blockers are computed for **every** candidate node, including done ones | `crates/pim-core/src/appspec/readiness.rs:161-178` | source |
| A9 | Satisfied = tombstoned ∨ effective status ∈ `done_statuses` ∨ (gate ∧ predicate). Absent target → **unsatisfied** | `readiness.rs:204-216` | source |
| A10 | Roles: Dependency (`from` waits on `to`), Children (waiter blocked by unsatisfied parent-role children of `to`), Blocker (incoming), Parent (transitive; done parent passes nothing) | `readiness.rs:24-33`, `readiness.rs:218-285` | source |
| A11 | One AppSpec interprets the whole visible projection; the CLI passes the namespace's bound spec | `readiness.rs:141-160`; `crates/pim-app/src/builtins/readiness.rs:70-93`; `crates/pim-core/src/store.rs:141` | source |
| A12 | Tombstone fold sets a monotone boolean; edges and index entries are kept | `crates/pim-core/src/merge.rs:329-332` | source |
| A13 | No untombstone, edge-update or restore op exists in `Op` | `crates/pim-core/src/model.rs:103-165` | source |
| A14 | Local validation: target must exist in `ns`, not tombstoned. `EdgeAdd` needs non-empty type, existing non-tombstoned `to`, no blocking cycle | `store.rs:432-480` | source |
| A15 | Fold does not repeat local validation (fold is total) | `merge.rs:57-62`; `store.rs:250-264` | source |
| A16 | `EdgeAdd` fold: per-edge `(stamp, true)` LWW; `EdgeRemove`: `(stamp, false)` and removal from `edges_out` and `edges_in` | `merge.rs:333-352`, `merge.rs:210-223` | source |
| A17 | Same-ID replacement overwrites `edges_out[i]` and inserts the new `edges_in` entry without removing an old `to` entry. `edges_in` resolves via `find_edge(from, id)`. Possible stale incoming index under endpoint change: **unverified** | `merge.rs:198-208`, `merge.rs:138-145`, `merge.rs:155-162` | source + inferred |
| A18 | Public apply overwrites `edge.from` and zeroes then derives `edge.id` (fresh identity) | `store.rs:354-393` | source |
| A19 | Id hashing: canonical JSON of `HashInput` (lamport, replica, ns, target, by, op), `at` excluded, derived id zeroed | `model.rs:217-284` | source |
| A20 | Node props: per-field stamps with LWW/Union/Max; status has its own LWW stamp | `merge.rs:64-84`, `merge.rs:289-328` | source |
| A21 | Full-ID resolution returns tombstoned nodes; prefixes match only non-tombstoned | `crates/pim-app/src/store.rs:85-112` | source |
| A22 | `edge list [--incoming]` reads the live `edges_out`/`edges_in` indexes. No historical-edge API exists in `pim-app` | `crates/pim-app/src/dag.rs:268-290` | source |
| A23 | Core `SCHEMA_VERSION = 1`; SQLite refuses a mismatched `schema_version` at open; Op decoded as closed enum at replay | `crates/pim-core/src/lib.rs:48`; `crates/pim-sqlite/src/lib.rs:113-138`, `lib.rs:236-241` | source |
| A24 | Git: chunk magic/version 1, WAL meta and snapshot format version 1. WAL mismatch errors; mismatched snapshots are skipped | `crates/pim-git/src/lib.rs:41-52`, `lib.rs:280-290`, `lib.rs:318-326`, `lib.rs:500-510` | source |
| A25 | Git sync integrates remote chunks, and the caller must rebuild to fold | `crates/pim-git/src/sync.rs:97-99`, `sync.rs:176` | source |
| A26 | Tenant handles refuse foreign namespaces on append/replay | `crates/pim-sqlite/src/shape.rs:95-125`; `crates/pim-git/src/shape.rs:113-143` | source |
| A27 | Node facade: `get` returns any node by full id (incl. tombstoned); `query` excludes tombstoned and filters **core** status; `parse_mutation` fills `EdgeAdd` id/from placeholders | `crates/pim-node/src/facade.rs:102-150`, `facade.rs:157-194` | source |
| A28 | Triggers derived only from local apply; `GateResolved` includes `status = resolved` fallback; rebuild emits nothing | `crates/pim-core/src/trigger.rs:12-20`, `store.rs:298-325` | source |
| A29 | Local tombstone rejects Set/LabelAdd/Reopen/Tombstone/Comment and new incoming edges, transactionally | `store.rs:828-869` (test `tombstone_rejects_further_ops`) | source |

## 4. Operator decisions vs hypotheses

Source: [references/decision-authority.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/references/decision-authority.md) lines 10–15, 19–21 and 30. The decision table below cites lines 12, 13, 15, 21 and 30.

| Item | Standing |
| :-- | :-- |
| Design and probes only; shipped behaviour unchanged; implementation is a follow-up plan | **Operator decision** (2026-10-25; `decision-authority.md:12`) |
| Hiding/archiving alone must not satisfy a dependency ("excluded unfinished work still blocks") | **Starting hypothesis** selected by the operator (`decision-authority.md:13`); tested as LC-13, not assumed |
| Stable edge-instance identity (option B) | **Preference** only; not approved (`decision-authority.md:15`; ADR 0004 `0004:95-98`) |
| Three-field lifecycle representation | **Not approved** (`decision-authority.md:15`) |
| Immutable edge endpoints/types | **Not approved** (`decision-authority.md:15`); a question (EI-17) |
| Historical traversal and app-specific completion semantics | Investigation topics (`decision-authority.md:13`) |
| New ADRs | Remain `proposed`; plan approval is not acceptance (`decision-authority.md:21`) |
| #7 | Partially addressed; stays open (`decision-authority.md:30`) |

## 5. App-by-app examples

| App / kinds | Domain states | Relevant structure | Lifecycle tension |
| :-- | :-- | :-- | :-- |
| issue task/epic (`apps/issue.toml:18-28`) | open, in_progress, blocked, deferred, closed | `blocks` dependency (`:54-57`), `parent-child` parent (`:59-64`), `waits-for` children (`:66-69`); actionable `open`, done `closed` (`:79-81`); closed→open only (`:106-109`, `:131-134`) | Deferred/in_progress already block without being candidates. Hiding unfinished work must not mean completion. Tombstoning releases dependents (A9) |
| issue gate (`issue.toml:33-37`) | open, closed | `gate_kinds`/`exclude_kinds = ["gate"]` (`:82-83`); `resolve`/`gate` builtins (`:206-214`) | Never a candidate; blocks until predicate/closed. Hidden gate must not resolve (interface constraint to #8 only) |
| guidance rule/guidance (`apps/guidance.toml:20-30`) | active, superseded, retired | "retired, never closed" (`:5-7`); `supersedes` non-blocking (`:47-50`); `recall` filters `status = active` (`:91-99`); `retire` sets status (`:102-111`); reactivation allowed (`:62-68`); no `[readiness]`/ready | Already an app-only default view (alternative 1). Lineage must stay followable when excluded. Retirement ≠ completion |
| provenance claim (`apps/provenance.toml:38-42`) | proposed, accepted, contested, retracted | `supports`/`refutes` blocker (`:66-79`), `derived-from` dependency (`:87-92`); done includes `accepted` and `retracted` (`:94-97`); retracted→proposed (`:114-117`) | Retraction is an assessment, but satisfies readiness exactly like acceptance |
| provenance source/evidence (`provenance.toml:44-52`) | open, closed | `cites` non-blocking (`:82-85`); excluded from candidates (`:97`) | Unfinished evidence blocks a claim. Hidden evidence must keep blocking (LC-13) |
| `_config` binding (ADR 0012 `0012:61-64`) | core open/closed | Close = deactivated binding | Legacy Close carries "inactive" meaning here (CM-11) |

## 6. Out of scope (exact boundaries)

- **#8 gates:** gate types, execution authority, partial success, time-dependent satisfaction.
  Only the readiness/participation *interface constraint* is captured (LC-34).
- **#9 portability:** AppSpec documents vs binding manifests vs portable instances. AppSpec
  version change is examined only for lifecycle derivation (LC-29).
- **plan-003 encryption:** stays scoping. The `_config` codec seam is untouched.
- **Resolver implementation:** none. ADR 0013 boundary is preserved and asserted.
- **Skill changes:** `skills/` and yf tooling unchanged.
- **Production changes:** no edits to `crates/**`, `apps/*.toml`, root manifests/lock,
  `rust-toolchain.toml`, `scripts/`, `examples/`, `skills/`, `crates/pim-py/schema/`, or existing
  journals. No ADR index changes. No upstream writes.

## 7. Requirements

Classes: **baseline** (current behaviour to characterise; a candidate may change it only via a
proposed supersession), **candidate-invariant** (every recommended candidate must satisfy it, or
the ADR must report the counterexample), **decision-question** (resolved only by operator
decision; evidence informs it). IDs are stable: later issues cite them. Scenario IDs refer to
[scenario-matrix.md](scenario-matrix.md).

### 7.1 Lifecycle (LC)

| ID | Statement | Class | Source / authority | Scenarios |
| :-- | :-- | :-- | :-- | :-- |
| LC-01 | Effective status = core closed, else `props.status`, else core status | baseline | A1; ADR 0003 `0003:71-76` | S-LC-019, S-LC-020 |
| LC-02 | List `--status` filters effective status; `--open/--closed` and the Node facade filter core status; tombstones excluded | baseline | A6, A27 | S-LC-012, S-LC-019, S-LC-024 |
| LC-03 | Front-end status verbs translate to Close / Set+Reopen / Set; Reopen restores initial status. A direct `Set status` is not a Close | baseline | A4, A5 | S-LC-019, S-LC-021 |
| LC-04 | Candidacy: in-namespace, not tombstoned, actionable effective status, kind not excluded, not blocked | baseline | A8 | S-LC-001, S-LC-002, S-LC-043 |
| LC-05 | Satisfaction: tombstoned, done status, or gate predicate. A missing target is unsatisfied | baseline | A9 | S-LC-001, S-LC-003, S-LC-004, S-LC-042 |
| LC-06 | Blockers are reported for done nodes too (closed-but-blocked) | baseline | A8 | S-LC-018 |
| LC-07 | Tombstone is monotone and irreversible. Local ops on it and new edges into it are rejected. Fold does not re-check | baseline | A12, A13, A14, A15, A29 | S-LC-003, S-LC-034, S-LC-039, S-LC-044 |
| LC-08 | Tombstoned nodes keep their edges and index entries and are inspectable by full id | baseline | A12, A21, A27; ADR 0002 `0002:67-75` | S-LC-011, S-LC-017, S-EI-019 |
| LC-09 | Edge removal drops the edge from both live indexes. The journal retains it. No historical edge query exists | baseline | A16, A22; ADR 0004 `0004:70-71` | S-LC-014 |
| LC-10 | Readiness interprets cross-namespace targets with the source namespace's spec | baseline | A11; ADR 0012 `0012:104-110`, `0012:161` | S-LC-025 |
| LC-11 | Bound guidance/claim kinds reject generic Close/Reopen; raw/unbound writes are unvalidated | baseline | A2; ADR 0012 `0012:79-81`, `0012:93-95` | S-LC-022 |
| LC-12 | Close/GateResolved events fire only on local apply; rebuild/sync emit none | baseline | A28; ADR 0009 `0009:53-55`, `0009:67-70` | S-LC-029, S-CM-010 |
| LC-13 | Exclusion from default participation never by itself satisfies a dependency, for every readiness role and gate | candidate-invariant | Operator starting hypothesis (`decision-authority.md:13`); risk R2 | S-LC-005 to S-LC-010, S-LC-045, S-LC-015 |
| LC-14 | Excluded nodes remain resolvable by explicit full id and followable by explicit historical traversal | candidate-invariant | #7 desired behaviour (`upstream-7.md`); ADR 0002 `0002:67-75` | S-LC-011, S-LC-012, S-LC-013 |
| LC-15 | Guidance retirement/supersession and claim retraction are not flattened into issue completion. Done semantics stay AppSpec-declared | candidate-invariant | `upstream-7.md` "Preserve these distinctions"; ADR 0012 `0012:234-241` | S-LC-008, S-LC-013, S-LC-023, S-LC-012 |
| LC-16 | Existence, default participation and domain state stay analytically distinct. Close is never equated with archive, nor tombstone with hide | candidate-invariant | ADR 0003 `0003:71-76`; plan Approach | S-LC-033, S-CM-008 |
| LC-17 | If participation is a primitive, exclude→restore is lossless and leaves domain state untouched | candidate-invariant | #7 ("potentially reversible") | S-LC-031, S-LC-039 |
| LC-18 | Participation and status converge under every fold order, duplicate, stale and equal-clock event | candidate-invariant | `architecture.md:55-57` (ADR 0001) | S-LC-031, S-LC-032, S-LC-033, S-LC-035 |
| LC-19 | Cold rebuild equals live projection, fires no triggers and resolves no references | candidate-invariant | ADR 0009 `0009:99-100`; ADR 0013 `0013:32-34` | S-LC-029, S-LC-030, S-CM-006 |
| LC-20 | Tenant-restricted views never expose foreign nodes through inspection, traversal or history. A foreign target is missing (unsatisfied), never satisfied | candidate-invariant | ADR 0002 `0002:92-96`; A26; risk R6 | S-LC-004, S-LC-026, S-LC-027 |
| LC-21 | Unrestricted cross-namespace edges remain legal and source-spec validated | candidate-invariant | ADR 0012 `0012:104-110` | S-LC-025, S-EI-015 |
| LC-22 | Shared replicated policy and local/personal filters are separated. A personal filter is never journaled implicitly | candidate-invariant | #7 open questions | S-LC-037 |
| LC-23 | Does exclusion affect candidacy, normal traversal and inference, or only list/search defaults? | decision-question | #7 open questions | S-LC-005, S-LC-015, S-LC-016 |
| LC-24 | Which alternative: app-only views (1), orthogonal participation (2), derived with overrides (3)? Shared vs local for each | decision-question | plan Approach | S-LC-005, S-LC-012, S-LC-013, S-LC-037, S-LC-038 (and every `lifecycle_models` row compares 1–3) |
| LC-25 | Should a tombstoned blocker keep satisfying dependencies? (Consequence for ADR 0009 D7 reconcile) | decision-question | A9; ADR 0009 `0009:77-83` | S-LC-003, S-LC-042 |
| LC-26 | How readiness reports closed-but-blocked nodes (explanation vs silent) | decision-question | A8 | S-LC-018 |
| LC-27 | Keep, change or decouple core-closed precedence over `props.status` (partial supersession of ADR 0003 audit rule) | decision-question | A1; ADR 0003 `0003:71-76` | S-LC-019, S-LC-020 |
| LC-28 | Mixed-app satisfaction: source-spec interpretation vs destination-spec dispatch | decision-question | A11; EXP-001 | S-LC-025 |
| LC-29 | How derived participation and default views behave across AppSpec version changes and rebinding | decision-question | ADR 0003 `0003:89-91` | S-LC-036, S-CM-013 |
| LC-30 | Default participation on unbound/raw namespaces | decision-question | ADR 0012 `0012:79-81` | S-LC-022, S-LC-028 |
| LC-31 | Derivation precedence and override clearing (alternative 3) | decision-question | plan Approach | S-LC-038 |
| LC-32 | Edge participation independent of node participation? Incident edges of excluded/tombstoned nodes | decision-question | #7 open questions | S-LC-015, S-LC-016, S-LC-017, S-EI-014 |
| LC-33 | Restore/undelete/retention/physical erasure: does tombstone stay irreversible? | decision-question | #7 open questions; A13 | S-LC-034, S-LC-041 |
| LC-34 | Mutation permissions on excluded nodes, and the gate-satisfaction interface offered to #8 | decision-question | ADR 0009 `0009:141-144` | S-LC-009, S-LC-039 |
| LC-35 | Audit access: the authorized journal history of every node and edge, including tombstoned, removed and excluded, stays readable without dereferencing refs | candidate-invariant | ADR 0004 `0004:70-71`; ADR 0013 `0013:29-37` | S-LC-027, S-LC-040 |

### 7.2 Edge identity (EI)

| ID | Statement | Class | Source / authority | Scenarios |
| :-- | :-- | :-- | :-- | :-- |
| EI-01 | EdgeId = sha256 of canonical `EdgeAdd` iota with `edge.id` zeroed and `at` excluded | baseline | A19; ADR 0002 `0002:30-38` | S-EI-001, S-CM-001 |
| EI-02 | Public apply ignores the supplied id/from and derives a fresh identity | baseline | A18; ADR 0004 `0004:41-46` | S-EI-002, S-EI-018 |
| EI-03 | Replay accepts supplied ids. A newer same-ID add replaces the edge wholesale and restores presence | baseline | A16; ADR 0004 `0004:41-46` | S-EI-003 |
| EI-04 | Edge props share one stamp (no per-prop merge); node props have per-field stamps | baseline | A16, A20; ADR 0004 `0004:72-73` | S-EI-007 |
| EI-05 | Same-ID replacement with a changed `to` may leave a stale incoming-index entry (unverified) | baseline | A17; EXP-002 | S-EI-004 |
| EI-06 | No public edge update/restore op. The Node facade fills `EdgeAdd` placeholders | baseline | A13, A27 | S-EI-018 |
| EI-07 | New edges into tombstoned targets are rejected locally, but replay can materialize them | baseline | A14, A15 | S-EI-013, S-EI-019 |
| EI-08 | Blocking cycles are rejected at write, can appear after merge, and readiness reports them. **Annotation (Issue 5.1 review R5.1-C5): measured: contradicted** for the "readiness reports them" clause — merged `blocks` cycles leave `cycles` empty (S-EI-017, F3, bead `pim-pw6`); merged parent cycles report one node per cycle and a child can be reported ready (S-LC-045, F2, bead `pim-fqy`); see [baseline.md](https://github.com/dixson3/pim/blob/main/docs/plans/plan-006-james-dixson-f3ddb6/evidence/baseline.md) §8. Write-time rejection and post-merge appearance hold as measured | baseline (partly contradicted, measured) | ADR 0004 `0004:52-58`, `0004:66-69`; `readiness.rs:38-42` (**measured: contradicted** by F2/F3; the module doc's "every node on such a cycle is reported" does not hold) | S-EI-017, S-LC-045, S-EI-012 |
| EI-09 | Independent parallel assertions with the same `(from, type, to)` stay distinct, citable and individually removable | candidate-invariant | `upstream-7.md` alternatives; ADR 0004 `0004:93` | S-EI-005, S-EI-010 |
| EI-10 | Legacy EdgeIds and creation bytes never change | candidate-invariant | ADR 0002 `0002:30-38`; risk R3 | S-EI-001, S-CM-001 |
| EI-11 | Incoming and outgoing indexes agree with live edges after every event permutation | candidate-invariant | A16, A17 | S-EI-004, S-EI-011, S-EI-016 |
| EI-12 | Edge presence, payload and participation converge under permutations, duplicates and equal-clock ties | candidate-invariant | `architecture.md:55-57` | S-EI-009, S-EI-016 |
| EI-13 | A citation of an edge id stays resolvable for audit after removal or replacement | candidate-invariant | ADR 0004 `0004:70-71` | S-EI-006 |
| EI-14 | Identity never requires resolving nodes outside a tenant handle. Relation keys, if any, are namespace-scoped | candidate-invariant | ADR 0002 `0002:92-96`; risk R6 | S-EI-015 |
| EI-15 | Strategy A (fresh), B (stable instance) or C (relation key)? Operator prefers B; not approved | decision-question | ADR 0004 `0004:87-102` | S-EI-006, S-EI-010, S-EI-014 |
| EI-16 | Is an edge a relationship instance or an independent evidence assertion? | decision-question | ADR 0004 `0004:100-102` | S-EI-005, S-EI-006 |
| EI-17 | Are endpoints/type mutable? (Immutability not approved) | decision-question | `decision-authority.md:15` | S-EI-011, S-EI-012 |
| EI-18 | Whole-map vs per-property edge updates; key removal vs JSON null; nested values | decision-question | ADR 0004 `0004:72-73` | S-EI-007, S-EI-008 |
| EI-19 | Removal vs participation; restore payload ownership; update/remove/restore/replace conflict rules | decision-question | EXP-002; `upstream-7.md` | S-EI-009, S-EI-014 |
| EI-20 | Edge add concurrent with endpoint tombstone; incident edges of a tombstoned endpoint | decision-question | A14, A15 | S-EI-013 |

### 7.3 Compatibility and migration (CM)

| ID | Statement | Class | Source / authority | Scenarios |
| :-- | :-- | :-- | :-- | :-- |
| CM-01 | SQLite refuses a mismatched schema version at open | baseline | A23 | S-CM-002 |
| CM-02 | Replay decodes a closed Op enum, so an unknown op fails replay | baseline | A23 | S-CM-003, S-CM-005 |
| CM-03 | Git versions chunks, WAL meta and snapshots. WAL mismatch errors; snapshot mismatch falls back to replay | baseline | A24 | S-CM-004 |
| CM-04 | Git sync transports chunks without folding | baseline | A25 | S-CM-005 |
| CM-05 | CLI envelope and node JSON (`status` + `effective_status`) shapes | baseline | A7; `architecture.md:168-170` | S-CM-011 |
| CM-06 | Native surfaces: `Pim` facade, legacy `PimStore`/`pim.Store`, generated Python models | baseline | A27; ADR 0012 `0012:294-302` | S-CM-012 |
| CM-07 | Legacy journals replay to the same projection, bytes and ids under any future reader | candidate-invariant | ADR 0002 `0002:119-121`; risk R3 | S-CM-001, S-CM-006 |
| CM-08 | Additive serialized defaults must not change recomputed birth ids | candidate-invariant | A19; EXP-002 | S-CM-007 |
| CM-09 | Version refusal happens before any partial write, or the partial-write risk is recorded | candidate-invariant | plan Approach | S-CM-002, S-CM-003 |
| CM-10 | Old-reader behaviour on new ops/fields: refuse, ignore or preserve-opaque? | decision-question | A23, A25 | S-CM-003, S-CM-005, S-CM-009 |
| CM-11 | Mapping legacy Close/Reopen (incl. `_config` bindings), tombstones, removed edges and app states, without rewriting creation iotas | decision-question | ADR 0012 `0012:61-64`; `upstream-7.md` | S-CM-008, S-CM-014 |
| CM-12 | Migration, rebuild and sync fire no triggers and resolve no references | candidate-invariant | ADR 0009 `0009:53-55`; ADR 0013 `0013:32-34` | S-CM-010 |
| CM-13 | Binding/API/schema migration surfaces (core-status facade query, generated models) | decision-question | A27; ADR 0012 `0012:294-302` | S-LC-024, S-CM-012 |
| CM-14 | Replay is unvalidated, so it can materialize states local writes reject | baseline | ADR 0003 `0003:46-49`; A15 | S-LC-044, S-EI-013, S-CM-013 |

**Counts:** LC 35, EI 20, CM 14.

## 8. Evidence-layer reminders

- Baseline rows (`baseline`, `compatibility` baseline cases) assert real APIs/CLI on fresh
  `mktemp -d` SQLite/Git stores. Model rows (`lifecycle_models`, `edge_models`, `compatibility`
  candidate cases) are labelled **model** and never certify production.
- Anchor A17 / EI-05 is a probe question, not a confirmed bug. A confirmed defect is recorded
  as follow-up and is not fixed in this plan.
