# P2 independent review: in-memory instantiate (pim-pan.3)

You are an **independent, read-only reviewer**, launched through acpx by the plan controller. The implementation worker is idle.

**What to review.** The P2 changes in `/Users/james/workspace/dixson3/pim`:

- `crates/pim-app/src/document.rs`
- `crates/pim-app/tests/document_p2.rs`
- modifications to `crates/pim-app/src/{store,context,init,lib}.rs`
- `crates/pim-app/Cargo.toml`
- `Cargo.lock` (`git diff`)

P1's `crates/pim-document` is already accepted. Look at it only where P2 depends on it.

**Rules.**

- **Read-only:** do not edit, create, stage or delete any repository file.
- Scratch work goes only under `/tmp/pim-edn-controller-3137c65e/P2/review/`, using `CARGO_TARGET_DIR=/tmp/pim-edn-controller-3137c65e/P2/review/target` for any scratch crate.
- Running the repository's tests is allowed.
- Do not launch agents.

**Normative references:**

- `docs/plans/edn-native-pim/contracts.md`: C4.2–C4.8, C5.1–C5.4, C6.4, C9.2–C9.5, §L.4, §D and §H P2;
- `fixture-matrix.md` (every `ready-P2` row);
- `plan.md` (P2 acceptance);
- `evidence/P1.md`;
- the worker brief `handoffs/P2-worker.md`.

## Challenge

1. **Atomicity and zero partial writes.** Any path where a failure leaves a destination or private store partly written (`_config` written but user apply failed; `instantiate_into` replacing `*dest` before success). Is anything predicted or applied between `predict_create_ids` and `apply`?
2. **Identity.**
   - Stamps and props byte-identical to the existing `pim-app` writes?
   - Ids deterministic under an injected replica, and distinct by default?
   - Replica generation sound (a v4 UUID from `getrandom`)?
   - Does the alias map derive from the store (not the plan), ignore tombstoned or removed carriers, and detect ambiguity?
   - Are edge aliases from edge props correct?
3. **Error location (C9.5).** Does the scratch replay find the right first failing declaration for every class? Can it diverge from the real batch's validation (for example, cross-mutation dependencies or cycle detection that only fails in batch)? Are core error codes and rules passed through unchanged?
4. **Dispatch.** Does `Opened::Memory` change any SQLite or Git behaviour, or open a path by which a memory store could be created from a URI or user input? Is `Instance::context()` misuse a real hazard? Is the spec attached at every verb entry?
5. **Equivalence test.** Does it really prove equivalent app behaviour, or does it compare too little?
6. **Acceptance.**
   - Is any `ready-P2` row missing or weakly asserted?
   - Repeat-load explicit?
   - Is `resume` honestly unsupported?
7. **Boundaries.** No `pim-core`, persistence or `serde_json` feature change. No process app. `pim-document` must not depend on `pim-app`.

## Output

Report findings, most severe first. For each one give:

- severity (blocker, major, minor or nit);
- file:line;
- a concrete reproduction, with the command or scratch path;
- the contract clause involved;
- a fix.

Then list what you confirmed, and a one-line verdict. Do not pad.
