---
type: Evidence
okf_spec: OKF-PLAN
description: "Independent read-only completion review found bounded harness defects; not a new planning or approval phase."
---
## Verdict: request changes before completion acceptance

Reviewed execution commit **`00187a966318cfef8741cb3b06eacbd654257e34`**, against base `5145a63` and the **primary-checkout approved contracts**. Found **three bounded harness defects**, not requests to implement future capabilities or repair #14–#22.

Paths below are relative to the execution worktree unless stated otherwise.

### Approval-blocking findings

#### 1. Certification accepts empty assertion sets and converts known defects into a certified pass

**Location:** `crates/pim-regression/src/result.rs:149–169, 330–375`.

`classify([])` returns `shipped-pass, true`. Certification does not independently require the complete applicable assertion set. `rejudge()` iterates only the assertions supplied by the report, so an empty array performs no checks.

**Measured reproduction:**

1. Built the committed `pim-regression` binary with an owned temporary `CARGO_TARGET_DIR`.
2. Certified the primary `evidence/bootstrap-report.json` using:
   ```text
   certify --corpus <worktree>/tests/regression
           --report <report>
           --profile current-format-safety
           --code-revision 00187a966318cfef8741cb3b06eacbd654257e34
   ```
   **Original result: exit 1**, correctly identifying D17/D21/D22 as measured defects.
3. In a disposable copy, changed only those three cells:
   ```json
   "assertions": [],
   "semantic_status": "shipped-pass",
   "expectation_match": true
   ```
   Preserved their defect observations, code/corpus identities, fixture/oracle digests and the original report’s bootstrap verdict.
4. Ran the same certification command: **exit 0**.

Thus the current certifier certifies current-format safety while its own evidence still records the three known defects. This directly violates the approved fail-closed certification boundary.

**Required correction:** derive required assertion coverage from the manifest/current oracle and reject empty, omitted, duplicate or inappropriate assertion sets; validate the underlying observations rather than trusting recorded summary fields. Add this exact negative control. No production defect repair is needed.

#### 2. Four CLI cells ignore failed/incompatible JSON envelopes

**Locations:**
- `crates/pim-regression/src/surface.rs:219–237`
- `tests/regression/oracles/G1.json:145–252`
- `tests/regression/oracles/P1.json:162–293`

The adapter records reopening commands’ `exit`, `ok` and `schema_version`, but G1/P1’s oracles check only normalized payloads and load-command exits.

**Measured reproduction:** a temporary Rust probe called the production harness’s `runner::evaluate` against copied recorded CLI observations. For **every reopening query**, it replaced:
```json
"exit": 2,
"ok": false,
"schema_version": 999
```
while retaining payload data.

Results:

| Cell | Assertions still matching |
| :-- | --: |
| G1 SQLite CLI reopen | 3/3 |
| G1 Git CLI reopen | 3/3 |
| P1 SQLite CLI reopen | 3/3 |
| P1 Git CLI reopen | 3/3 |

These cells therefore remain passing even when every reopened command reports failure and an unsupported envelope version. Their payload assertions are substantive, but they do not discharge the approved requirement to verify **JSON envelope/result semantics**.

**Required correction:** assert successful exit, `ok`, supported envelope version and required result shape on each expected-success command; explicitly distinguish intentional refusal commands. Add envelope-corruption negative controls.

#### 3. CLI observations discard identity mappings and omit effective AppSpec digests

**Location:** `crates/pim-regression/src/surface.rs:110–116, 202–216, 239–245`.

All **six** recorded CLI cells have:
```json
"identity_mode": "subprocess",
"label_map": null,
"appspec_digests": {}
```

The adapter already possesses a label→node-ID map, but serializes only its **keys** at line 244. Node normalization drops node IDs; edge/ref normalization also drops their IDs. Consequently the retained report cannot establish which exact CLI objects were queried or verify their retained birth identities across subprocesses. A CLI returning the wrong object with matching normalized properties can escape these assertions.

This is an explicit evidence-contract shortfall: the approved corpus contract requires app-spec digests and logical-ID mappings/exact-stream identity evidence per applicable record. Library records cannot substitute for CLI evidence.

**Required correction:** retain and assert applicable node/edge/ref identities, persist the label mapping, and capture effective app/spec identity for these CLI cells. This requires no new product capability.

### Verified strengths and nonblocking limitations

- **Finite floor is present:** all **21 required families**, plus RF as a separate surface-inventory family; **103 cells**, **92 mandatory**. The eight seed families supply the required **48 library live/reopen/rebuild cells**.
- The committed report has **no empty evaluated assertion arrays**. Loader admission also rejects an evaluated cell with no applicable oracle assertion (`loader.rs:299–310`). Finding 1 concerns the separate report-consumption/certification path, not an assertion that the recorded bootstrap ran empty stages.
- **Reopened binding rejection is substantive.** I1’s two backends resolve the issue binding through `Context::enter_user`, compare the independently pinned spec hash, reject invalid kind and status mutations, and compare journal/projection before and after probes. These are not merely fixture-digest or count-only checks.
- **Stage coverage is meaningful:** fixed expectations cover completion retention, blocking/release, supersession lineage, support/refutation/citation, parallel-edge survival, foreign versus absent endpoints, inert references, legitimate cycles and rejected batches. Stage-equivalence checks supplement those fixed expectations rather than replacing them.
- **Oracle authoring is not observed-output generation:** read the complete authoring generator and relevant adapters/contracts. Regenerated fixtures/oracles in a disposable corpus copy and compared every emitted fixture/oracle byte-for-byte: **zero differences**. Expectations are authored constants/predicates; exact-stream capture supplies frozen identity input, not rewritten expected semantic outcomes.
- **Provenance pins checked:** **55 indexed production/authority/evidence references** matched their recorded SHA-256 values. Independently checked **363 frozen plan-007/008/009 files**: **zero mismatches**.
- **Accepted versus implemented remains separated:** A8’s participation target remains accepted-unimplemented; A9’s tombstone-only-release target remains nonpassing; G2 generic permissiveness and X2 refusal are calibration, not certification of missing policies. D14–D16/D18–D20 remain explicitly historical/current-not-run; fresh D17/D21/D22 stay measured defects. These classifications are consistent with the bounded approved scope.
- Existing Node/Python runtime gaps and the distinction between Rust facade tests, copied-journal replay and native transport are explicit. They are **not completion blockers under this plan**.

### Independent validation and limits

Ran:
```sh
cargo test --locked -p pim-regression \
  --test backend_matrix --test manifest_contract
```
**13 tests passed**, including actual backend matrix execution, reopened invalid-write rejection and the no-empty-applicable-stage admission test.

Did not independently rerun the entire retained-suite/CLI package; inspected its primary evidence and performed the targeted oracle/certification counterexamples above.

No repository files, frozen evidence, queue fields, approvals or production stores were changed. Temporary probes/build outputs were removed; execution worktree remained clean.
