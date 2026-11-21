# Limits and known gaps

This page lists every residual limit recorded in the plan's evidence files
([`docs/plans/edn-native-pim/evidence/`](../plans/edn-native-pim/evidence/)), consolidated and
deduplicated. Each entry names its source phase. A limit that a later phase resolved is listed
under [Resolved during the plan](#resolved-during-the-plan), so nothing silently disappears.
Limits found while writing this documentation (P8) are marked **P8**.

The hard input limits of the language (size, depth, integer range and so on) are in
[reference.md](reference.md#limits).

## Language and compiler

| Limit | Source |
| :-- | :-- |
| **Memory on huge valid documents.** A valid document padded to the 16 MiB limit builds its full syntax tree: peak memory is about 0.95–2.06 GB, and time is linear (≤ 2 s). Hostile non-PIM input peaks at 19–158 MB. The contract sets no memory bound. A suggested fix is to store whitespace and comma runs as ranges; P8 did not attempt it, because it is not a contained change | P1 |
| **App-resolution checks run late.** The name-collision, reserved-label-set and vocabulary-mismatch checks for an app run when a definition is resolved against it, not when the app is compiled | P5 |
| **Ambiguous `issue` app.** An `issue` app passed with `--app-file` that differs from the shipped one (for example the pre-EDN `apps/compat/issue.toml`) needs an `:app_hash` pin, because the shipped `issue` app is always in the catalog (`app_ambiguous` otherwise). An app file that compiles to the shipped canonical TOML is the same entry and needs no pin (pim-68y). This is correct behaviour, but easy to trip over | P5 |
| **Per-app alias tables are proposed.** Only the built-in `issue` and `process` tables exist. `(form ...)` is refused (decision B-3) | P5 |
| **`validate` does not apply AppSpec prop rules to a definition.** It checks the document, the compile step and the process rules; AppSpec prop rules such as `missing_required_prop` are enforced only at `instantiate`/`update` (C3.7). `edit --unset` can remove a required prop and produce such a file without any warning | **P8** |

## Identity and aliases

| Limit | Source |
| :-- | :-- |
| **Alias carriers can be forged (B-8, open).** Generic writes can add, change or remove `pim-alias:` labels and the `pim-alias` edge prop. Forgeries are detected as `ambiguous_alias` or as a malformed carrier. They are not prevented | P2, P3 |
| **Integrity, not authenticity.** Instance digests detect accidental or partial tampering. A self-consistent forged instance, with every digest recomputed, is accepted | P3 |
| **Edge props are immutable** until edge payload updates exist (#28, H1). `update` refuses with `edge_payload_update_unsupported` (B-2) | contracts C4.6, C8.2 |

## Instances, update and export

| Limit | Source |
| :-- | :-- |
| **Older instance files are rejected.** Files written before lineage moved into the journal fail with `incomplete_closure`. No migration is provided; none is required in this architecture phase | P3 |
| **`export --definition` of a closed node** re-instantiates with an equivalent effective status, but not the identical lowering | P3 |
| **No `export --definition` for process instances.** Scoped aliases (`process/element`) cannot be exported as a definition yet (`unsupported`) | P6 |
| **One namespace per definition, one app per namespace.** There are no cross-namespace references, and no whole-document multi-namespace atomicity is claimed | contracts C6.5, C9.2 |
| **Dispatch copies the journal.** Each operation on an in-memory instance builds a fresh dispatch context and copies the journal. This is cheap at document scale but grows with history | P2 |
| **Dispatch rollback checks only the end state.** After a dispatch, PIM checks only that the locator, backend and spec are unchanged at the end, not at every intermediate step | P2 |

## Freeze, restore and frozen stores

Frozen stores are LadybugDB stores since plan `ladybugdb-option-b` (2026-11-17); SQLite is
retired and a pre-existing SQLite frozen file is refused unchanged (`unsupported`). Limits
below that named SQLite are restated for the LadybugDB mechanism.

| Limit | Source |
| :-- | :-- |
| **Generic verbs on a frozen store are unprotected.** `pim --store ladybug:<frozen.db> claim …` and other generic verbs write through the store's owner (one serialized transaction per command) but without the instance closure/frontier checks or a fresh replica. Write frozen stores only through `pim doc --frozen`. The process `run` verb likewise uses the handle's configured replica (default `local`), not a fresh per-session one; this is **P8**-observed, as an extension of the P4 limit. Consequently, if a frozen store is copied (forked) and `pim run` writes to both copies with the same handle replica, the copies can mint the same `(lamport, replica)` stamp with different content; restoring or comparing one into the other is then `restore_conflict`. A later phase could make generic verbs detect the lineage record and warn or refuse | P4 |
| **`format --out` temp files.** A crash during `pim doc format --out F` can leave a `.<name>.fmt-tmp-*` file next to F. F itself is either absent or complete | C8.6 correction |
| **Restore staging is not cleaned up.** A crash before publish can leave the private staging directory of an absent-destination restore. It is never adopted, but it is not removed automatically, because it cannot be told apart from a live restorer's | P4; LadybugDB publication protocol |
| **Frozen operations need exclusive ownership.** `pim doc --frozen` and restores into an existing store take the owner protocol's exclusive lock; a store currently served by a live owner (for example after `pim --store ladybug:DB …`) is `lock_unavailable` until `pim owner stop --store-dir DB` or the owner's idle exit | `ladybugdb-option-b` app-documents |
| **Opening a frozen store does not recompute digests or ids.** It relies on the stored original event payloads (strict decode) plus the closure check. The frozen store is the authority after a freeze | P4 |
| **No merge of forks.** Writing both the instance file and its frozen store forks the instance. Restore into a non-empty, different store is refused (`destination_not_empty`) | contracts C7.5, C11.5 |
| **Git is a parity consumer only.** There is no document writer path to Git, and `pim run` refuses writes on Git | P4, P6 |
| **Concurrent-open error codes.** When a generic-store open loses a concurrent race, the existing "store changed during admission" refusal can surface as `unsupported` or as `invalid_args: unknown command "run"` instead of `conflict`. No state is corrupted. This is pre-existing CLI admission behaviour | P6 |

## Process runs

| Limit | Source |
| :-- | :-- |
| **Bounded profile only.** Acyclic tasks and exclusive gateways; no BPMN conformance. Everything in the [unsupported register](process-profile.md#unsupported-register) is refused. #25, #37, #38 and #40 remain open | P6 |
| **No recovery from `blocked`.** A blocked occurrence has no recovery verb, so its run stays `running` | P6, P7 |
| **No run parameters.** `run-start` records none; Momotron keeps parameter binding and `{param:…}` substitution | P6 |
| **Unguarded low-level facade.** The Node `PimStore` and Python `Store` facades do not guard run state. They are documented as an unvalidated raw path (as with #47) | P6 |
| **`doc run-show` and `pim run show` differ in human text.** `pim run show` appends `(N attempt(s))`, and `doc run-show` does not. The JSON is the same | **P8** |

## Bindings

| Limit | Source |
| :-- | :-- |
| **Python results are plain dicts.** The generated pydantic models cover only the core schema types | P7a |
| **Paths only.** Documents are passed as filesystem paths; there is no in-memory bytes input | P7a |
| **Clap error wording.** For argument errors raised by the CLI parser, the code and exit code match the CLI, but the wording is not byte-identical | P7a |
| **Not published.** No npm or PyPI release | P7a |

## Momotron integration (separate repository)

| Limit | Source |
| :-- | :-- |
| **Uncommitted.** The work lives in the isolated worktree `momotron-pim-edn-p7` (branch `pim-edn-p7`), pending operator review | P7 |
| **Shared default claimant.** With no `MOMOTRON_CLAIMANT` or `--claimant`, CLI sessions on one workspace share the workspace claimant, and PIM treats them as one worker. This is documented but not detected | P7 |
| **Taking over a live worker** can miss that worker's next freshly claimed occurrence, so a second takeover may be needed. No work is lost | P7 |
| **Each process takeover spends one retry**, because PIM has no release or recovery verb | P7 |
| **Plan-task retry budget is Momotron's.** The issue app has no attempt model. This is a documented exception and a candidate for #38 | P7 |
| **Not wired to the PIM backend:** the `command` and `acpx` adapters, sessions, progress, supervision, review and approval, and planning. These stay on the YAML path | P7 |
| **Ready ordering differs** among independent steps: PIM orders by alias, the YAML runner by declaration. Ready *sets* are equal | P7 |
| **Momotron documentation** (README, SPEC, architecture, requirements matrix) was not updated, to avoid conflicting with the operator's edits at the time. This is an operator follow-up | P7 |

## Repository and process

| Limit | Source |
| :-- | :-- |
| **Formatting baseline.** `cargo fmt --all --check` fails on pre-existing `crates/pim-regression` drift, which this plan does not own. CI would fail on it independently | P1 |
| **Uncommitted source.** All P1–P7 PIM source is uncommitted on baseline `d60bacc`, pending operator review | P1–P7 |
| **B-10 notification.** The workspace now enables `serde_json` `float_roundtrip`, which affects all JSON text parsing. The owner of #27 (current-format safety) should be informed | P4 |
| **No formal yf-plan receipts and no upstream tracker.** The plan ran as a standalone execution plan | P0 |
| **Shipped hashes changed (pim-68y).** The shipped apps are now compiled from `apps/*.app.edn`, so their app hashes differ from the pre-EDN raw-TOML hashes. Stored data keeps its own hashes. A definition pinned to an old hash needs `--app-file apps/compat/X.toml`. See [bundled apps](reference.md#bundled-apps) | pim-68y |
| **`app-export --out` lock byproduct.** `pim doc app-export … --out F` leaves an empty `F.lock` file next to the output | pim-68y |
| **Bundled EDN has no comments.** The bundled files are canonical exports, so the design notes of the original TOML apps live only in `apps/compat/*.toml` | pim-68y |
| **Stale fixture comment.** The plan fixture `fixtures/valid/research-process.edn`, and its byte-identical copy under `crates/pim-document/tests/fixtures/`, still say the `process` app is "PROPOSED … not yet an accepted/shipped app". It has since been accepted and shipped. The fixture is integrity-locked, so the comment is historical | **P8** |

## Resolved during the plan

| Earlier limit | Resolved by |
| :-- | :-- |
| No writer coordination between separate handles (K-12, inferred in P0) | P3 document locks with O-02 measured; P4 SQLite write transaction (since `ladybugdb-option-b`: the owner protocol's exclusive lock and one native transaction); P6 `pim run` write transaction (now the owner transaction) |
| G, A and O fixture cases specified but not executed (P0) | executed in P1–P4 |
| `serde_json` float decode drift (B-10; P0, P1) | P4: `float_roundtrip` enabled; measured drift went to 0 |
| Instance metadata after freeze (B-1) | P3: lineage stored on the `_config` binding node |
| §D surface mapping not wired (P2) | P3 |
| "a edge" message typo (P2) | fixed; no occurrence remains in the source |
| `pim doc` and frozen operations CLI-only (P3, P4) | P7a: Node `doc(...)`, Python `pim.doc*` |
| Skill binding table did not mention documents (P7a) | P8: `skills/pim/SKILL.md` updated |
| `surface_smoke` needs `check-h0.sh` inputs (P2) | runs as a `scripts/check-h0.sh` selector |
| No canonical reformatting of a definition file (C8.6 named `format`; first recorded in P8) | 2026-11-15, the C8.6 correction: `pim doc format DEFINITION [--out FILE]` and `doc("format")` / `doc_format` ([reference.md](reference.md#canonical-formatting)) |
