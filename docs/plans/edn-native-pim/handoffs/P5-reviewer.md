# P5 independent review: app definitions in PIM EDN (pim-pan.6)

You are an **independent, read-only reviewer**, launched through acpx by the plan controller. The implementation worker is idle.

**What to review.** The P5 changes in `/Users/james/workspace/dixson3/pim`:

- `crates/pim-document/src/appdef.rs` and the `vocab.rs`, `lib.rs` and `Cargo.toml` changes;
- `crates/pim-document/tests/appdef.rs` and `tests/appdef/issue.app.edn`;
- `crates/pim-app/src/document/appdef.rs`;
- `crates/pim-app/src/config.rs`: `import_spec_with`, `PROP_EDN_SOURCE_SHA256` and `SpecEntry.edn_source_sha256`;
- the P5 parts of `document.rs`, `persist.rs` and `doccmd.rs`;
- `crates/pim-app/tests/document_p5.rs` and the `doc_cli` `p5_app_definitions` test.

P1–P4 are already accepted (`evidence/P1.md`…`evidence/P4.md`).

**Rules.**

- Read-only.
- Scratch files go only under `/tmp/pim-edn-controller-3137c65e/P5/review/`, with `CARGO_TARGET_DIR` set there as well.
- You may run tests and the built `pim` binary on scratch files.
- Do not launch agents.

**Normative references.**

- `contracts.md`: C3.3–C3.5, C5.1/C5.2, C6 (Option A), §G, §V2 (AppSpec v2 **not** adopted), §B B-3/B-4, and the "Amendments" section.
- `plan.md`: the P5 acceptance.
- `handoffs/P5-worker.md`, which includes the controller decisions: B-4 Option A, and B-3 option (c) with `(form …)` refused as proposed.

## Challenge

1. **Fidelity.**
   - Can any field admitted by the closed AppSpec structure be lost, reordered meaningfully or altered by TOML → EDN → TOML or EDN → TOML → AppSpec?
   - Is "semantically equal" truly equal (whole-struct comparison), including commands, templates, `refuse_if` and readiness defaults?
   - Are omitted defaults exactly reconstructible?
2. **Canonical TOML determinism.**
   - Is the generated TOML deterministic and stable?
   - Is the `app_hash` therefore stable?
   - Are escapes and edge-case strings handled correctly?
   - Are there injection risks in the generated TOML, such as a string that breaks out of its quoting?
3. **Pinning and resolution.**
   - Does a resumed or updated instance always use its pinned spec?
   - Is ambiguity between the embedded TOML `issue` app and an EDN `issue` app handled per C6.3?
   - Does `import_spec_with` change `import_spec` behaviour or `_config` output for existing callers?
   - Is the dedup/`edn_source_sha256` gap acceptable?
4. **Refusals and status.**
   - `(form …)` is refused, never dropped.
   - Unknown or unsupported constructs are refused.
   - Nothing implements AppSpec v2 or a process app.
   - Diagnostics are deterministic and located; is it acceptable that spec-level errors are unlocated?
5. **Acceptance.** Is any plan P5 criterion missing or weakly asserted?
6. **Boundaries.** No `pim-core`, `apps/*.toml`, `config_spec` or persistence-format change.

## Output

Findings, most severe first, each with:

- severity: blocker, major, minor or nit;
- file:line;
- a repro;
- the clause it violates;
- a fix.

Then list what you confirmed, and finish with a one-line verdict. Do not pad.
