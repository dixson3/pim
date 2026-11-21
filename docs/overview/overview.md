# PIM, explained

Shared memory for agents: what exists, what has been decided, and what still needs design.

Source baseline: `7fc06d32c869c70aad6bf4614c501b2595d503c5`. No live store connection. Tab 10 describes reviewed PIM EDN documents and bounded process runs after this overview's pinned shipped baseline. The PIM implementation, including EDN-authored bundled apps, LadybugDB storage and journal authority, is included in tested candidate ead5512, which has been pushed; main consolidation is underway. The Momotron integration was committed separately as 296cc44 (branch pim-edn-p7). Formal performance, fault-campaign and final acceptance remain incomplete; publication is not production acceptance.

## A memory system, not just a task list

PIM lets people and agents keep connected records of work, guidance and evidence. The important distinction is between the shared machinery that remembers things and the apps that give those things meaning.

### What you can use today

**Shipped · 7fc06d3**

PIM is a Rust library with a command-line interface and language bindings. It ships three memory apps: issue tracking, guidance, and provenance (claims, evidence and sources). A task, a rule and a claim can all be remembered without pretending they have the same life cycle.

Sources: [readme](index.html#src-readme), [app-layer](index.html#src-app-layer), [provenance](index.html#src-provenance).

### Core keeps the records; apps supply the rules

**Shipped · 7fc06d3**

Core provides nodes, relationships, changes and history. An app specification declares allowed kinds of record, states, relationships and commands; core checks those rules when applying local changes. The application layer selects the store, namespace and app. The command line and language bindings provide ways to use it. An app is not a separate database or a full business-process engine.

Sources: [core](index.html#src-core), [appspec](index.html#src-appspec), [app-layer](index.html#src-app-layer).

### How to read this overview

**Scope / reading guide**

Shipped means present in the source at 7fc06d3, not a promise that every behavior is correct. Accepted, not implemented means an operator decision exists but the new behavior is not shipped. Proposed or unresolved means a desired direction or question, not an accepted model. A completed investigation is not a completed implementation.

Sources: [lifecycle-decisions](index.html#src-lifecycle-decisions), [deletion-decisions](index.html#src-deletion-decisions), [operator-scope](index.html#src-operator-scope).

[Core and app responsibilities](diagrams/core-app.html)

Read left to right: a request enters through an interface, the application layer selects its context, and core checks app rules and appends history. This is a responsibility map, not a deployment diagram.

## Things, relationships and their history

A useful record needs more than text. It needs a stable way to identify it, describe it, connect it and explain how it changed.

### Nodes: the things you remember

**Shipped · 7fc06d3**

A node is a record, such as a task or a claim. Its kind says what it is. Properties hold details; labels help organize it; comments preserve discussion. Its identity comes from its creation record, not its current title. Renaming a task does not create a new task.

Sources: [model](index.html#src-model).

### Edges: specific assertions, not just drawn lines

**Shipped · 7fc06d3**

An edge is a directed, typed relationship with its own identity and properties. Two people can assert the same relationship separately. In the issue app, A —blocks→ B means A waits for B, not the other way around. Child —parent-child→ parent points toward the parent. The provenance app uses evidence —supports/refutes→ claim, with confidence on the relationship.

Sources: [model](index.html#src-model), [issue](index.html#src-issue), [provenance](index.html#src-provenance).

### Keep identity while changing an assertion

**Accepted · not implemented**

The accepted post-plan-006 direction keeps an edge's birth identity through payload updates, merges separate top-level properties independently, and keeps endpoints and type fixed. A different relationship requires a new instance. Removal and participation are separate concerns; a concurrent payload update must not silently restore a removed edge. These upgrades are not a shipped public update/restore API. The original plan-006 proposal is historical; the later acceptance record controls the accepted direction, not every unresolved clause.

Sources: [edge-proposal](index.html#src-edge-proposal), [edge-accepted](index.html#src-edge-accepted), [model](index.html#src-model).

### Namespaces organize app instances; they are not sealed worlds

**Shipped · 7fc06d3**

A store is one journal; a namespace is an app instance inside it. Namespaces do not mean that external references are forbidden. References can point to URLs, files, commits or other nodes, including another namespace or store. Core treats them as inert pointers: remembering a link does not fetch it, validate it or grant access to its target.

Sources: [readme](index.html#src-readme), [model](index.html#src-model), [core](index.html#src-core).

### History is the source of truth

**Shipped · 7fc06d3**

Changes are appended to a journal. The current view of records is rebuilt from that history rather than being the only surviving copy of state. At this baseline SQLite and Git were the storage options (see the next block for what replaced SQLite). This does not make deletion equivalent to physically erasing history, or promise that all concurrency and replay defects have been solved.

Sources: [readme](index.html#src-readme), [core](index.html#src-core), [deletion-decisions](index.html#src-deletion-decisions).

### Storage now: LadybugDB by default, one owner per store, SQLite retired

**Implemented · reviewed source (baseline d60bacc)**

In the plan ladybugdb-option-b checkout, a store keeps the original history together with an indexed graph rebuilt from it, in an embedded graph database (LadybugDB, pinned to one exact release). Every command commits both together, or neither. Each saved store is served by its own owner process, so several command-line, Node and Python clients can share one store, and separate stores stay independent. Inside a Git repository, all worktrees share one store unless told otherwise; Git storage stays available when chosen explicitly. SQLite stores are refused and left untouched, never silently replaced by a new empty store. Known limits: the owner and packages target macOS on Apple silicon and 64-bit Linux, and Linux has only been tested in emulation. On a 10,000-record test history the default memory setting ran out partway, so the run failed. With a larger setting it completed with the same results, but reads and writes were much slower than the old SQLite path. This blocks acceptance.

Sources: [ladybug-decision](index.html#src-ladybug-decision), [ladybug-discovery](index.html#src-ladybug-discovery), [ladybug-owner](index.html#src-ladybug-owner).

### A command journal decides what committed: built, not yet fully measured

**Accepted · not implemented**

The operator chose a new rule for deciding when a command has really happened. Each command is first written as one complete record to a private Git history, and only then applied to the LadybugDB graph, which becomes a copy that can be rebuilt from that history. In tested candidate ead5512, which has been pushed, this is built and tested; main consolidation is underway: the durable Git history (disk-flush steps, crash checks, refusal of unsupported filesystems), applying each command to the graph, telling the command line, Node and Python clients “committed”, “committed but not yet applied” or “outcome unknown” with the command’s receipt, and making it the default for new stores and frozen documents. Older stores keep their old format and are never converted. A full backup now keeps every command and its result; an event export keeps only the events. Formal performance, fault-campaign and final acceptance remain incomplete. The guarantee covers supported local disks that honour flush requests; it is not a promise about power cuts on arbitrary hardware.

Sources: [journal-authority](index.html#src-journal-authority), [journal-authority-core](index.html#src-journal-authority-core).

## Done, hidden, excluded and deleted are different

Ask separate questions: Has the work finished? Should it appear in this view? Is it included for everyone? Does a relationship still exist? May dependent work proceed? One status cannot safely answer all of these.

### The shipped behavior has an important mismatch

**Shipped · 7fc06d3**

Today's model has both core open/closed state and an app status property; effective status gives core closed precedence. Today's readiness also treats a tombstoned prerequisite as satisfied. That is existing behavior, not the accepted target. Do not use this overview as assurance that deletion already follows the new decisions.

Sources: [appspec](index.html#src-appspec), [readiness](index.html#src-readiness), [model](index.html#src-model).

### Completion belongs to the app

**Accepted · not implemented**

Plan-008 removes competing core workflow authority in the target design: completion, reopening and close reason become app state. A completed issue is not an excluded issue. An accepted claim is not a universally completed task. Optional progress classes may be derived from app state; there is no universal Included/Active/Excluded life cycle.

Sources: [lifecycle-decisions](index.html#src-lifecycle-decisions).

### Visibility and participation have different jobs

**Accepted · not implemented**

Views select what a reader sees without changing records. Shared view definitions and an agent's local narrowing are distinct. P-style participation is the accepted app-opt-in direction for shared, independent Included/Excluded decisions on individual nodes and edges. It is not a universal core register, a close action or a tombstone. This shared curation is required but not shipped.

Sources: [lifecycle-decisions](index.html#src-lifecycle-decisions).

### Hiding unfinished work must not release its dependents

**Accepted · not implemented**

Visibility and participation do not feed readiness. An unfinished prerequisite still blocks even when hidden or excluded. Completion or explicit, named, journaled edge removal can release dependent work. Plan-009 also allows parent-propagated release to inherit its actual underlying completion/removal mechanism, including across namespaces; it does not authorize arbitrary foreign writes.

Sources: [lifecycle-decisions](index.html#src-lifecycle-decisions), [deletion-decisions](index.html#src-deletion-decisions).

### Deletion is not success; restore is not guaranteed safe

**Accepted · not implemented**

Plan-009 selects previewed, operation-named blocking-edge removals, with authority limits, unresolved foreign effects and retained nonblocking lineage. AD-8a was rejected: a node tombstone does not itself remove every incident edge. Completion, cancellation, exclusion, edge removal and physical purge must not be conflated. None of this is a shipped deletion/restore upgrade.

Sources: [deletion-decisions](index.html#src-deletion-decisions).

### The concurrent restore gap remains open

**Proposed / unresolved**

PR1-1j remains unresolved: a replica that has not seen a concurrent restore can retry deletion and leave a live node with its old relationship still removed after merge. Re-adding creates a new identity, not recovery of the original relationship. D4 (irreversible-first versus restore-enabled delivery) and D5 (app cancellation/cascade policy) remain undecided; production preview/apply enforcement also needs design.

Sources: [deletion-decisions](index.html#src-deletion-decisions).

## A reusable definition is not one execution of it

Keep the instructions for doing work separate from a particular attempt to do that work. PIM already has formulas, but that does not settle a general process model.

### App specifications and formulas define different things

**Shipped · 7fc06d3**

An AppSpec defines the vocabulary and rules for records. A formula is a reusable template of steps and dependencies. Preparing it substitutes variables, evaluates conditions and expands bounded loops; pouring it creates concrete nodes, relationships and gates. The default vocabulary fits the issue app.

Sources: [appspec](index.html#src-appspec), [formula-model](index.html#src-formula-model), [formula-pour](index.html#src-formula-pour).

### A pour creates work; it does not finish it

**Shipped · 7fc06d3**

A pour writes its creations and relationships as one transactional batch. Pouring the same formula twice creates fresh subgraphs: there is no automatic update-in-place or duplicate suppression. A gate can hold a step until its condition is satisfied. These are useful primitives, not a claim that PIM orchestrates every business process or owns every cross-app completion decision.

Sources: [formula-pour](index.html#src-formula-pour), [formula-model](index.html#src-formula-model).

### The desired process vocabulary is still a proposal

**Proposed / unresolved**

For future planning processes, distinguish a process definition (reusable instructions), a process instance or run (one attempt), and a step occurrence (one performance of a step, including repeats). This is an illustrative distinction to investigate, not an accepted BPMN-to-PIM model. How a run owns work, links evidence, repeats steps, cancels or completes across apps still needs decisions.

Sources: [operator-direction](index.html#src-operator-direction), [deletion-decisions](index.html#src-deletion-decisions).

### Investigation targets, not conclusions

**Proposed / unresolved**

BPMN is a target for investigating process definitions and execution semantics. OWL 2 is a target for investigating ontology concepts and relationships. Neither has been adopted here as the PIM model or implemented as an engine. An ontology app is desired, but is not one of the three shipped apps and is not implemented in this scope.

Sources: [operator-direction](index.html#src-operator-direction), [readme](index.html#src-readme).

## Planning a change, tracking work, assessing evidence

Illustrative desired experience: a team wants to decide whether a proposed reminder feature is useful. The names below are examples, not records written to a real store or an accepted workflow schema.

### 1. Define the process; start one attempt

**Proposed / unresolved**

A reusable planning definition could ask for a problem statement, evidence, review and a decision. One run concerns the reminder feature. Another run could concern a different feature without overwriting the first. A repeated review would need its own occurrence rather than pretending the original review happened only once.

Sources: [operator-scope](index.html#src-operator-scope).

### 2. Track the work separately

**Proposed / unresolved**

Issue records could track Draft proposal, Gather evidence and Review proposal. Review waits for the necessary earlier work. The shipped issue app already supplies task states and dependency roles, and formulas can create such work. The proposed process app's ownership of these issues and its overall completion rule are not yet settled.

Sources: [issue](index.html#src-issue), [formula-pour](index.html#src-formula-pour), [operator-scope](index.html#src-operator-scope).

### 3. Keep claims and their support inspectable

**Proposed / unresolved**

The claim might be “Reminders reduce missed appointments.” Evidence could describe observations, linked to a source record with a document pointer. Each fact should also link to the task that produced it and the particular process-step occurrence. Support and refutation should stay distinguishable, with confidence attached to each assertion. The provenance app supplies these record types, but not every desired confidence threshold or cross-record rule is enforced by its current AppSpec.

Sources: [provenance](index.html#src-provenance), [model](index.html#src-model), [operator-scope](index.html#src-operator-scope), [operator-direction](index.html#src-operator-direction).

### 4. Make the decision without confusing its evidence

**Proposed / unresolved**

Finishing Review proposal means the review work finished; it does not prove the claim true. A run could end with a decision not to build the feature. Hiding inconvenient evidence must not rewrite that decision's history. Cross-app ownership, cancellation, evidence requirements and process completion are future design work, not an extra engine implemented by this overview.

Sources: [operator-scope](index.html#src-operator-scope), [lifecycle-decisions](index.html#src-lifecycle-decisions), [deletion-decisions](index.html#src-deletion-decisions).

[Illustrative process, issue work and evidence interaction](diagrams/desired-process.html)

Read the arrows as intended interactions, not accepted PIM relationship types. The example uses existing issue and provenance concepts while leaving process orchestration explicitly proposed.

## Beads: track work and claim it safely

Proposed AppSpec qualification: issue vocabulary, dependency readiness, availability, atomic claims and CLI compatibility. The chapter includes a diagram and identifies the conformance obligations against gastownhall/beads.

**Design proposal · not implemented.** [Read the full chapter, AppSpec qualification and diagram](appspec-use-cases/index.html#beads-work-alike).


## BPMN: distinguish ready work from execution

Proposed P0 profile: separate definitions, runs, activations, occurrences and attempts; advance atomically; hand effects to a host through durable intents and receipts. This is not a BPMN conformance claim.

**Design proposal · not implemented.** [Read the full chapter, AppSpec qualification and diagram](appspec-use-cases/index.html#bpmn-process-executor).


## Ontology: preserve assertions, mappings and evidence

Proposed AppSpec qualification: asserted and inferred knowledge remain distinct, mapping does not silently merge identities, and contrary evidence can challenge an earlier decision. The chapter includes a proposed YAML sketch.

**Design proposal · not implemented.** [Read the full chapter, AppSpec qualification and diagram](appspec-use-cases/index.html#ontology-mapper-knowledge-tracker).


## Guidance: select applicable rules and explain conflicts

Proposed AppSpec qualification: explicit context, authority, scope and validity determine applicable guidance. Decisions pin exact revisions; relevance alone grants no execution permission. The chapter includes a proposed YAML sketch.

**Design proposal · not implemented.** [Read the full chapter, AppSpec qualification and diagram](appspec-use-cases/index.html#guidance-system).


## PIM EDN documents and bounded process runs

PIM can now read and write its graphs as declarative EDN documents, operate on them as self-contained files, freeze them into SQLite, and run a bounded kind of process. All of this exists only in a reviewed working tree on d60bacc that has not been committed yet, so it is labelled separately from the shipped baseline above. Nothing here changes the earlier tabs or the AppSpec YAML proposals.

### Write plans as declarations, not data dumps

**Implemented · reviewed source (baseline d60bacc)**

A PIM EDN document is a Lispy text file such as (issue research {...}) and (depends-on decide research). It is data: nothing in it is evaluated, and loading it never runs a command, reads another file or touches the network. A definition names one namespace and the app that gives it meaning, which is resolved only from the shipped apps or app files you pass explicitly. Errors point at the exact file, line and column. Formatting, comments and the choice of convenience versus generic forms do not change a definition's meaning hash.

Sources: [edn-language](index.html#src-edn-language), [edn-docs](index.html#src-edn-docs).

### One file holds a running instance

**Implemented · reviewed source (baseline d60bacc)**

Instantiating a definition creates a new instance file that carries its own app and its complete journal: every recorded change, verbatim, with digests. Each operation (ready, claim, close, set, update) re-reads the file under a lock, applies the change through the app's own rules, and replaces the file only on success. A revision value lets a caller refuse to act on a stale read, so two stale claimers cannot both succeed. A definition file changes only through an explicit, byte-preserving edit.

Sources: [edn-runtime](index.html#src-edn-runtime), [edn-commands](index.html#src-edn-commands).

### Freeze into a store and continue

**Implemented · reviewed source (baseline d60bacc)**

Freezing copies an instance's journal exactly into a saved store: the same records, ids, actors and times, nothing re-created. After that, the store is the instance's authority and the same operations continue against it, one at a time, under the store's exclusive lock. Restore checks a document completely before touching the destination, refuses conflicts and different existing data without changing anything, and treats an identical store as already restored. The command line, Node and Python share one code path. Frozen stores were SQLite files when this tab was first written; in the plan ladybugdb-option-b checkout they are LadybugDB stores, and an old SQLite frozen file is refused unchanged.

Sources: [edn-frozen](index.html#src-edn-frozen), [edn-commands](index.html#src-edn-commands), [edn-limits-p4](index.html#src-edn-limits-p4), [ladybug-decision](index.html#src-ladybug-decision).

### A bounded process app, kept apart from readiness

**Implemented · reviewed source (baseline d60bacc)**

A fourth shipped app, process, stores process definitions (start, tasks, exclusive gateways, end) and runs them. Each run gets its own occurrence of every step, and each try is a separate attempt, so retries and parallel runs never overwrite each other. A gateway takes the route a previous step reported, else its default. Which steps are actionable is decided by process activation, a separate algorithm from dependency readiness. Runs are pinned to the definition they started with. PIM only records results; an external executor such as Momotron runs the work. This is the slice the operator accepted for this plan only; the broader process vocabulary on tab 4 is still a proposal.

Sources: [process-app](index.html#src-process-app), [process-activation](index.html#src-process-activation), [edn-decisions](index.html#src-edn-decisions).

### What the process profile refuses

**Implemented · reviewed source (baseline d60bacc)**

Only acyclic flows with exclusive gateways are supported. Parallel and inclusive gateways, loops, timers, messages, sub-processes, approval gates, data objects and collaboration constructs are refused by name, never silently dropped. A loop in the flow is refused, while a failed task may be retried within a declared bound. Full BPMN conformance is not claimed.

Sources: [edn-contracts](index.html#src-edn-contracts), [process-activation](index.html#src-process-activation).

### Formats: apps authored in EDN, stored as TOML; YAML retained

**Implemented · reviewed source (baseline d60bacc)**

The shipped apps, including the internal _config app, are now authored as EDN app definitions (apps/*.app.edn). Each compiles to the existing canonical AppSpec TOML, which is still the stored and hashed form. Because the stored document is now the compiled TOML, the shipped app hashes changed. Existing stores and instance files keep their own stored bytes and are never rebound. A definition pinned to an old hash needs the old TOML, kept under apps/compat, passed explicitly. Explicit TOML input still works, and no TOML or YAML entry point is removed; removal would need a separate operator decision. Momotron gains an optional PIM backend committed on branch pim-edn-p7 (296cc44), and its YAML path remains the default. Treating an AppSpec as a graph, and a _schema app, remain proposals.

Sources: [process-app](index.html#src-process-app), [edn-contracts](index.html#src-edn-contracts), [edn-decisions](index.html#src-edn-decisions).

### Still open

**Proposed / unresolved**

The process investigations on run ownership, BPMN semantics, core-versus-app factoring and profile hydration (#25, #37, #38, #40) remain open; this slice is an input to them and may be superseded. Per-app authoring aliases, protecting alias records from generic writes, edge payload updates and AppSpec v2 are not decided. Known limits include no recovery for a blocked step, unguarded low-level binding paths, and unprotected generic writes to a frozen store.

Sources: [edn-limits-p6](index.html#src-edn-limits-p6), [edn-limits-p4](index.html#src-edn-limits-p4), [edn-decisions](index.html#src-edn-decisions).

### Where to read more

**Scope / reading guide**

The product documentation in docs/pim-edn covers the language reference, commands with tested examples, the process profile, document roles and persistence, the format transition and every recorded limit. It distinguishes reviewed implementation, accepted-unimplemented behavior and proposals. Plan contracts and evidence remain the authority; neither this tab nor those pages are ADRs.

Sources: [edn-docs](index.html#src-edn-docs), [edn-contracts](index.html#src-edn-contracts).

Follow-up scopes (not completion claims): [Run ownership and identity · issue #25](https://github.com/dixson3/pim/issues/25) · [BPMN semantics study · issue #37](https://github.com/dixson3/pim/issues/37) · [Process factoring · issue #38](https://github.com/dixson3/pim/issues/38) · [BPMN profile hydration · issue #40](https://github.com/dixson3/pim/issues/40)

## Status, glossary and evidence

The implementation snapshot is fixed at 7fc06d3. Sources marked as working-tree files, used by tab 10, and sources marked as changed since the baseline are hash-pinned to their current bytes instead. Current operator requirements are separately hash-pinned, not implementation evidence from that commit. The source excerpts below travel with this page; optional repository and issue links need a network connection. Issue #42 owns the maintained overview; #37 owns the future BPMN/formalism study. These links identify work scopes, not completed capabilities.

### Current development policy

**Scope / reading guide**

During architecture hydration, backward compatibility and forward migrations are not required. Reloadable regression datasets should preserve ADR semantics, rather than forcing a permanent compatibility chain. Real beads and existing datastores must remain untouched. This is the operator's policy for current development, not a claim that historical migration recommendations were already implemented or rewritten. Each ADR or hydration milestone must trigger an overview impact check: update the explanation or record why no change is needed.

Sources: [operator-direction](index.html#src-operator-direction), [edge-accepted](index.html#src-edge-accepted).

### Where authority lives

**Scope / reading guide**

For edge identity, use the later acceptance of the plan-006 direction, not its original proposed header alone. For life-cycle separation, use plan-008 operator-decisions. For deletion and its unresolved restore limit, use plan-009 operator-decisions. A source describes only its own scope: an accepted recommendation does not authorize implementation, and model probes are not production guarantees.

Sources: [edge-accepted](index.html#src-edge-accepted), [lifecycle-decisions](index.html#src-lifecycle-decisions), [deletion-decisions](index.html#src-deletion-decisions).

Follow-up scopes (not completion claims): [Maintained PIM overview · issue #42](https://github.com/dixson3/pim/issues/42) · [BPMN/formalism investigation · issue #37](https://github.com/dixson3/pim/issues/37)

### Glossary

- **Node:** One remembered thing: a task, rule, claim or source.
- **Edge / assertion instance:** One specific typed relationship, with its own identity and details.
- **Namespace:** An app instance within a store, not a ban on external pointers.
- **Journal / projection:** Recorded changes / the current view reconstructed from them.
- **AppSpec:** An app's declared vocabulary and rules.
- **Formula / pour:** A reusable work template / creation of concrete work from it.
- **View / participation:** What a reader sees / shared inclusion decisions in the accepted target.
- **Completion / readiness:** App-defined finishing / whether prerequisites permit action now.
- **Tombstone / purge:** A deletion marker / physical erasure; neither means successful completion.
- **PIM EDN definition / instance:** An authored, reusable document / one running copy that carries its whole history.
- **Process run / occurrence / attempt:** One execution of a process / one step within that execution / one try at that step.
- **Accepted decision / accepted claim:** Operator approval of a design direction / a provenance app state. Neither alone proves implementation or truth.

[Pinned source excerpts](index.html#sources) · [Machine-readable pins](sources.json)
