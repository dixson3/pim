---
type: Finding
okf_spec: OKF-PLAN
description: All thirteen operations and Iota envelopes silently drop unknown typed fields; strict shared journal shapes repair #21 without migration or blanket hash validation.
---
## Finding: #21 is shared typed-wire loss, not a migration requirement

### Approach Tested

Read-only investigator `51e23209-06ec-4e8` read the full current issue snapshot, original plan-006 compatibility probe/evidence, production identity/decode code, backend consumers and H0 controls. Source was unchanged from published `0c3b247` when the investigation began. The primary later inspected `crates/pim-core/src/model.rs` independently. No candidate repair was implemented.

The investigator ran the original frozen compatibility suite and an external Rust consumer importing unchanged production crates. Sources and logs are retained in `assets/exp-002-wire/`. Its Cargo paths describe the local experimental checkout, not a portable build command; to repeat, recreate `src/main.rs` in an owned scratch crate and point dependency paths to a fresh clone's crates.

```bash
TMPDIR=/tmp PIM_PROBES_TARGET_DIR=/tmp/pim-exp002-target bash docs/plans/plan-006-james-dixson-f3ddb6/probes/run.sh compatibility
CARGO_TARGET_DIR=/tmp/pim-exp002-target cargo run --offline --manifest-path /tmp/pim-exp002-wire/Cargo.toml
```

### Result

**measured:** Original probe exit 0: `CASES-SUMMARY target=compatibility run=33 passed=33 failed=0`. These assert existing behavior, not correctness. Unknown SQLite comment/create fields are dropped; the future-writer create's stored ID `a397ae7ea431...` differs from recomputed birth ID `2371a9ee0c6d...`. Git WAL retains raw unknown fields while decode and subsequent snapshot omit them. FIX-000/FIX-999 verified the frozen files. Repro source: `docs/plans/plan-006-james-dixson-f3ddb6/probes/tests/compatibility.rs:1809–1880,1999–2074`.

**measured:** Disposable consumer reports `unknown_dropped=true` for every current Op variant: create, set, close, reopen, tombstone, edge_add, edge_remove, label_add, label_remove, ref_add, ref_remove, comment, gate_resolve. It reports `nested_props_roundtrip=true birth_identity=true`, `iota_unknown_dropped=true`, `git_chunk_iota_unknown_dropped=true`, and `patch_target_equals_birth=true patch_target_equals_rehash=false`. Duplicate typed `body` is already rejected; duplicate free-form property keys collapse to the latter value. Uppercase IDs are accepted and normalized.

**inferred**, corroborated by these probes and declarations in `crates/pim-core/src/model.rs:45–76,100–163,197–282`: strict unknown-field refusal belongs on Iota, all Op shapes, Edge and ExternalRef. Props and Set.value are intentionally arbitrary JSON; RefKind::Custom remains supported. Do not blindly compare whole JSON input/output: optional/defaulted members and ID case normalization are legitimate current behavior. Do not require a patch target to equal a patch hash. Create/EdgeAdd/RefAdd zero different birth-ID positions; `at` is display-only and excluded, while actor/ns/replica/Lamport participate.

**inferred**, independently corroborated by original real-backend reproductions and source: SQLite reconstructs Iota from columns and only deserializes Op (`crates/pim-sqlite/src/lib.rs:214–253`); strict Iota alone cannot fix it. Git WAL decodes `Vec<Iota>` through decode_chunk (`crates/pim-git/src/lib.rs:293–305,519–520`), while snapshot replay separately decodes `Vec<Iota>` at 319–347. Snapshot creation replays before writing (163–191), so decode refusal prevents demonstrated lossy replacement. Warm Store rebuild stages a fresh projection and swaps only on success (`crates/pim-core/src/store.rs:252–265`). App opening calls Store::open (`crates/pim-app/src/store.rs:429–455`). No claim of sync admission or #22 fallback follows.

**measured adjacent gap:** `parse_mutation` accepts outer `unknown`, `by:42` and `target:42`, treating malformed optional provenance/target as absent. Source: `crates/pim-node/src/facade.rs:158–193`, shared with low-level Python apply (`crates/pim-py/src/lib.rs:132–135`). Inner strict Op decode reaches this facade, but outer-envelope validation is a distinct boundary. CLI generic argument structs already deny unknown fields.

### Implications for Plan

The narrow #21 repair is closed typed journal shapes with backend rejection and valid semantic/identity/provenance controls. Include unit and flattened variants explicitly. Leave arbitrary app JSON extensible. Refused bytes remain preserved; do not rewrite a bad journal or manufacture a clean snapshot. #19/#20 write fencing and #22 recovery remain separate defective owners. Current H0 D21 expectations and controls must change honestly, not historical fixtures.

No candidate fix, native runtime or CLI process was tested in this investigation. Duplicate CBOR keys, non-JSON CBOR and numeric edge cases are not exhaustively covered. Consumer propagation is source evidence, not runtime certification.

### Recommendations

Include strict shared shapes and before/after backend tests. Do not broaden #21 into universal raw duplicate-key validation or all-known-field birth-hash validation: those are additional contracts, and a Value input cannot recover keys lost upstream. Preserve valid birth identity and patch targets in positive controls. Primary recommends leaving the adjacent outer low-level mutation-envelope fix out of this bounded slice, with an explicit limitation and master disposition, rather than claiming all binding inputs are lossless. This scope boundary is recorded for master verification, not silently accepted as a universal safety policy.
