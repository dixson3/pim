---
type: Finding
okf_spec: OKF-PLAN
description: "Prior art converges on journal-as-truth + disposable cache; adopt content-hash IDs (git-work), first-class edges with props, open node kind + config-driven AppSpec (new), namespace on every iota (new). Conflicts resolved: both sqlite and git-object journals behind one trait; DuckDB dropped; SPARQL/DSL left open. Research 060 never produced a verdict."
plan: plan-001-james-dixson-c3af0a
experiment: EXP-001 (prior-art synthesis)
date: 2026-10-20
---
## Finding: EXP-001 — prior-art synthesis for a "pim" core model across ybeads, git-work, dagmarch, claim-atlas

### Approach Tested

Read-only pass over the 15 listed notes under `~/Documents/Obsidian/Primary/Incubator/` (all present; `wc -l` = 3298 lines total). Used `grep -n` for section maps and ranged reads of the sections named in the brief (ybeads SPEC §1.2/§2.3/§3/§5–§8/§10/§14, GUARDRAILS §3–§5, DATA-MODELS §2–§4; git-work GUARDRAIL #83–#97, README decision log, git-bug-comparison §1–§7; dagmarch research §2–§4/§6; beads-vs-replacement README + 060 index; claim-atlas README + research-questions; context-engineering Thread A). No files written. Citations below are `file:line` from those reads.

### Result

**1. Concept × source table**

| Concept | ybeads (2026-06) | git-work (2026-05) | dagmarch | claim-atlas |
| :-- | :-- | :-- | :-- | :-- |
| Node | Issue with fixed field table; `work_kind` taxonomy + role facets (container/gate/molecule derived, not typed) — SPEC.md:137-197 | Iota; `kind` is an **open string**, min fields `id,kind,created,updated`; everything else conventional — GUARDRAIL.md:40-43 | petgraph-backed node, custom trait — research.md:70-76,101-108 | `Concept, Claim, Entity, Method, Source, ExternalSource, Evidence` — README.md:65 |
| Edge | `(issue, depends_on, type)`; 4 blocking types, open custom types ≤50 chars; blocking-cycle rejected at write — SPEC.md:222-244 | **Edge is a first-class iota** (`kind: edge`), directed, carries `edge_type,from,to` + optional rationale/**confidence**; removal = tombstone — GUARDRAIL.md:56-61 | typed edges, acyclicity own-enforced — research.md:81-83 | `supports, refutes, qualifies, cites, defines, …` — README.md:67 |
| Label | `labels: string[]`, merge = set union — SPEC.md:156, 524-532 | not modeled (open `kind`/`status` vocab instead) — GUARDRAIL.md:43-44 | — | — |
| Attachment / external ref | `context_refs: {kind: file\|link\|outline\|image\|node, ref, role}`, OR-set, **pointer not content, core does not resolve** — SPEC.md:266-274; ARCHITECTURE.md:118-121 | `external_refs {type,value}` (`url,file,upstream,commit,iota`) validated **lazily**; `kind: attachment` with `blob_hash` (Q-S5 open) — GUARDRAIL.md:46-48 | — | provenance `{page_ref, supporting_quote}` on claim — README.md:58 |
| Namespace / tenant | id `<prefix>-<short>`, one prefix per database; profiles git/cloud-drive/standalone — SPEC.md:246-250, 482-504 | "**Not a multi-tenant database** (one repo = one task graph)" — GUARDRAIL.md:107 | — | — |
| Provenance / confidence | `discovered-from` edge, `source_formula`, `created_by` absent; no confidence — SPEC.md:234-237 | `created_by: session:<id>` on every iota; `kind: session`; optional edge `confidence` — GUARDRAIL.md:84-86, 58 | — | claim = `{claim, scope, hedging, evidence_type, page_ref, quote}`; verdict enum `{well-supported, contested, …}` — README.md:58; research-questions.md:36 |
| Formula | TOML template → pour creates epic + steps + `blocks` edges; **separate crate, no privileged access**; composable search path — SPEC.md:88-125, 359-386 | declarative template, dynamic fan-out, **transactional** expansion — GUARDRAIL.md:101-102 | — | — |
| Gate | node with `gate_condition {human,command,timer,gh:*}`; resolve = close; never auto-close on failure — SPEC.md:327-355 | `kind: gate` + `gate_type auto\|human` + `composition all\|any\|n_of_m`; `satisfies` edge feeds it; nestable — GUARDRAIL.md:95-98 | — | — |
| Journal vs state | **Two layers**: portable iota journal (Lamport + replica_id) = truth; cache (redb default, sqlite opt-in, in-memory) = disposable; LWW per field table-driven, OR-set edges — SPEC.md:402-470, 534-566 | op-log per iota under `refs/iota/<id>` in git object DB; CRDT replay; **DuckDB** projection, regenerable, no daemon — GUARDRAIL.md:29-36, 65-70 | trait w/ in-memory + JSONL v0; "storage trait must support cell-level diff/merge" — research.md:136-138 | graph store undecided (Neo4j/Kuzu/SQLite-CTE) — research-questions.md:23 |
| ID scheme | `<prefix>-<short>`, collision-free, human-quotable — SPEC.md:246-250 | **SHA-256 of first op**, full hash stored, shortest-unique-prefix display — GUARDRAIL.md:32 | — | — |
| Query | structured `Query` struct; string DSL **deferred** — SPEC.md:621-640 | SQL recursive CTEs; "no separate graph-traversal DSL" — GUARDRAIL.md:69 | typed Rust builder canonical; DSL later; **oxigraph "wrong shape; SPARQL is overkill"** — research.md:98, 123 | hybrid graph+embedding+BM25 — README.md:73 |

**2. Conflicts and recommendations**

- *Journal vs materialized state.* No conflict: all three tracker notes converge on event log = truth, index = disposable (**measured**: SPEC.md:415 "The cache is never authoritative"; GUARDRAIL.md:66 "regenerable… not authoritative"). Adopt.
- *Query cache engine (redb vs DuckDB vs sqlite).* ybeads dropped DuckDB (**measured** SPEC.md:552 "DuckDB is dropped … large C++ dependency that fights the all-Rust story"). The brief fixes sqlite + git-object backends as first two, so the cache engine is per-backend. **Recommend**: queries run in Rust over an in-memory petgraph view (ybeads §7.6); the persistent backend only persists the journal and optionally a snapshot. **Inferred**, corroborated by dagmarch research.md:123 (typed Rust builder canonical) and ybeads SPEC.md:539-541.
- *Where the journal lives: files vs git objects.* Conflict. git-work chose git object DB for conflict-free merge + one store across worktrees (**measured** README.md:233); ybeads rejected git-only (**measured** GUARDRAIL.md:121 "shall not assume a git repository"). **Recommend**: both, behind one `Journal` trait — the brief already requires this. The ybeads iota schema (lamport, replica_id, kind, target, payload) is the wire form for both; git-object backend stores it as op blobs under `refs/pim/<ns>/<id>`. **Inferred, uncorroborated** that a single iota schema suffices for both — EXP-002 should test.
- *ID scheme.* Conflict: prefix-short (ybeads) vs content-hash (git-work). git-work's own earlier analysis argued against hash IDs for typeability (**measured** git-bug-comparison.md:67-69), then reversed when files vanished. **Recommend content-hash of the create iota** (dedup-safe across replicas and tenants, no prefix registry for the central store) with display abbreviation; a `namespace` field carries the human prefix. Inferred; corroborated by GUARDRAIL.md:32 reasoning.
- *Node kind: closed enum vs open string.* ybeads closed `work_kind` + facets; git-work open `kind`. Brief says apps are config-driven label sets, so **recommend open kind + facets as labels** (git-work #10) with per-app validation rules. Inferred.
- *Edges: inline vs first-class.* git-work made edges first-class iotas with metadata (confidence) (**measured** GUARDRAIL.md:56). ybeads edge-add/remove iotas are equivalent at the journal layer. Adopt first-class edges with an optional `props` map so claim-atlas confidence rides on edges and nodes alike.
- *Multi-tenant.* git-work explicitly "not a multi-tenant database" (GUARDRAIL.md:107); ybeads one prefix per store. Neither addressed the central store; **this is new ground** — `namespace` must be on every iota, and the git-object backend needs ref-namespace per tenant. Uncorroborated.
- *Provenance/confidence.* Only claim-atlas models it, and only as a design sketch (status: scoping, README.md:127). Nothing measured on storage. Keep as a memory-app label set over `props`, not core fields.
- *SPARQL / DSL.* dagmarch: SPARQL "wrong shape" (research.md:98), Datalog/cozo "steep learning curve" but recursive queries "trivial" (:119); ybeads deferred string DSL (SPEC.md:637); git-work "no DSL, SQL CTEs" (GUARDRAIL.md:69); CONCEPTS.md:220-222 explicitly rejected "Lisp-as-execution-model" (execution, not query). No note evaluated prolog/lisp as a *query* DSL. Leave open as instructed.
- *beads-vs-replacement 060.* Index is a 6-line stub; no verdict exists (**measured**: `cat index.md` returned only frontmatter + title). The go/no-go was never recorded.

**3. Candidate core model (Rust-ish)**

```rust
pub struct NodeId(pub [u8; 32]);          // sha256 of the create iota; display = short prefix
pub struct Namespace(pub String);         // tenant/project; "local" for project-local store
pub struct Iota { lamport: u64, replica: ReplicaId, at: Timestamp /*display only*/,
                  ns: Namespace, target: NodeId, by: Option<ActorId>, op: Op }
pub enum Op { Create{kind: String, props: Props}, Set{field: String, value: Value},
              Close{reason: Option<String>}, Tombstone,
              EdgeAdd(Edge), EdgeRemove(EdgeId), LabelAdd(String), LabelRemove(String),
              RefAdd(ExternalRef), RefRemove(RefId), Comment{body: String},
              GateResolve{by: ActorId} }
pub struct Edge { id: EdgeId, from: NodeId, to: NodeId, ty: String, props: Props } // first-class
pub struct ExternalRef { id: RefId, kind: RefKind /*Url|Path|Node|Commit|Blob|Custom*/,
                         target: String, role: Option<String> }           // pointer, never content
pub struct Node { id, ns, kind: String, status: String, labels: BTreeSet<String>,
                  props: Props /*incl. confidence, evidence_type…*/, edges_out, refs, closed_at }
pub enum Merge { Lww, Union, Max }                    // per-field, table-driven
pub trait Journal { fn append(&mut self, ns:&Namespace, iotas:&[Iota]) -> Result<()>;
                    fn replay(&self, ns:&Namespace) -> Result<Box<dyn Iterator<Item=Iota>>>; }
pub trait Materializer { fn fold(&mut self, iota:&Iota, policy:&MergeTable); }
pub trait Store { fn get(&self, id:&NodeId)->Option<Node>; fn query(&self,q:&Query)->Vec<Node>;
                  fn apply(&mut self, ns:&Namespace, muts:&[Op]) -> Result<ApplyReport>; }
pub struct AppSpec { name: String, kinds: Vec<String>, labels: Vec<LabelSet>, edge_types: Vec<String>,
                     rules: Vec<Rule> /* e.g. blocking edge types, gate semantics, required props */ }
pub struct Gate { kind: GateKind /*Human|Command|Timer|External*/, composition: AllAnyN }
pub trait Formula { fn pour(&self, vars:&Vars, store:&mut dyn Store) -> Result<PourReport>; }
pub struct Readiness; // computed over Node + blocking edge types declared by the AppSpec
```

Backends: `JournalSqlite`, `JournalGitObjects` (iota blobs as commit chain per node under `refs/pim/<ns>/<id>`, index under `.git/pim/`).

**4. Stated hard requirements not to violate**

- Core front-end-free, synchronous API, no `println!`, `Result` everywhere (SPEC.md:55-86; ARCHITECTURE D-7).
- Every mutation is a deterministic graph delta; no model invocation or loop control in core (SPEC.md:35-51; GUARDRAILS GR-027).
- Journal truth, cache disposable; cold-start rebuild must work (SPEC.md:402-416; GUARDRAIL #25).
- `apply`/pour transactional, all-or-nothing (SPEC.md:476-480; GUARDRAIL #47).
- Formula engine uses only public API; assets never caged in the store dir (GR-022, GR-024).
- No git-only assumptions in core; git is one profile (GR-025) — reconcile with git-object backend by keeping it a backend, not the substrate.
- Attached refs are pointers; core never resolves (SPEC.md:266-274; ARCHITECTURE.md:118-121).
- Capability/runtime bindings never stored (GR-026).
- Stable JSON: scalar→object, plural→array, error never on exit 0 (SPEC.md:650-669).
- Blocking-edge cycles rejected at write (SPEC.md:242-244).
- Ephemeral records in a separate feed, never exported (SPEC.md:395-400).
- Persistent must not reference ephemeral (GUARDRAIL #12h).

### Implications for Plan

The storage/journal design is settled by convergence, not conflict; EXP-002 should spend its budget on (a) whether one iota schema serializes cleanly into both sqlite rows and git op-blobs, (b) namespace isolation in the git-object backend (ref prefix per tenant), and (c) content-hash IDs under multi-tenant creates. The open-kind + AppSpec approach is the largest departure from ybeads and is uncorroborated by any note — it needs its own decision record. Research 060 never produced a go verdict; the plan should state that it is proceeding without it.

### Recommendations

1. Write decision records for: journal-as-truth (adopt), content-hash IDs (adopt from git-work), open node kind + AppSpec (new), namespace on every iota (new), DuckDB dropped/queries-in-Rust (adopt from ybeads).
2. EXP-002: implement `Journal` for sqlite and gitoxide with the pseudocode above; test cold-rebuild equivalence between backends on the same iota stream.
3. Record SPARQL/Datalog/lisp-prolog DSL as a deferred question citing dagmarch research.md:98,119 and ybeads SPEC.md:637; do not decide.
4. Mark claim-atlas provenance/confidence as a memory-app label set with `props`, validated by AppSpec rules, not core fields.
