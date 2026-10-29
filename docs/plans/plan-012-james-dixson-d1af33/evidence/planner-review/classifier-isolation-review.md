---
type: Evidence
okf_spec: OKF-PLAN
description: "Independent read-only completion review found bounded harness defects; not a new planning or approval phase."
---
## Verdict: completion blocked by three harness-contract defects

Reviewed worktree commit `00187a966318cfef8741cb3b06eacbd654257e34`. No repository files were changed; probes used disposable stores and reviewer-owned `/tmp/pim-review-xefuGV`. No actual `.beads` or operator stores were accessed.

**Validation:** `manifest_contract` **10/10 passed**, `report_contract` **7/7 passed**. Nevertheless, the adversarial probes below reproduced gaps those tests miss. These findings concern the harness—not demands to repair known production defects #14–#22.

Paths below are relative to the reviewed worktree.

### Blocker 1 — Certifier accepts empty, missing, or invented evidence as current-format safety

**Locations:** `crates/pim-regression/src/result.rs:299–340,360–374`.

`certify` trusts the report’s `bootstrap.exit`, then validates only the selected records. It neither requires the complete applicable assertion set nor binds record family/set/backend/stage metadata to the manifest cell.

Specific bypasses:

- Empty assertion vectors classify as `(ShippedPass, true)`.
- `rejudge` returns **no error** when `evidence.observation` is missing: the `?` at line 364 returns `None`, which means successful validation to its caller.
- Unknown assertion IDs are skipped at lines 366–367.
- Synthesized stage-equivalence/exact/sync assertions are consequently not revalidated.
- Observation hashes and recorded AppSpec/identity metadata are not checked.

**Measured repro:** Generated real records using the compiled harness. The baseline correctly reported D17/D21/D22 as measured defects. For the three cells selected by the existing `current-format-safety` profile, I changed status to `shipped-pass`, retained current corpus/code metadata, and changed the report’s bootstrap exit to zero. Three independent variants then returned **`certify exit=0`**:

1. Replace each selected cell’s assertions with `[]`.
2. Change their verdicts to `shipped-pass` and remove `evidence.observation`.
3. Change verdicts to `shipped-pass` and assertion IDs to `made-up`, retaining the real defect observations.

The baseline had eight explicit missing-CLI/facade setup errors, so this also demonstrates that editing one summary field bypasses failed mandatory bootstrap coverage.

**Required correction:** Validate report structure against manifest identities; require the complete applicable assertion set and observation; recompute supported derived assertions and classification; check evidence digests; and independently validate any bootstrap prerequisite instead of trusting its recorded exit. Add real-path negative tests with `allow_synthetic=false` for these exact mutations.

Repro artifacts: `/tmp/pim-review-xefuGV/probe.py`, `baseline.json`, and the three mutated reports.

### Blocker 2 — Ambient Git settings escape the harness-owned store root

**Locations:** `crates/pim-regression/src/runner.rs:40–46`; subprocess use in `defects.rs`, including its separate `mktree` invocation; `scripts/check-h0.sh:28–29`.

The Git helper disables global/system configuration but inherits the rest of the environment. In particular, `GIT_OBJECT_DIRECTORY` still redirects object writes outside the scratch store. Path checks on repository paths do not constrain Git’s environment-selected object destination. The wrapper script does not remove these Git variables either.

**Measured repro:** Created an empty reviewer-owned directory:

```text
/tmp/pim-review-xefuGV/ambient-objects
```

Ran bootstrap with `GIT_OBJECT_DIRECTORY` pointing there. After bootstrap returned, that directory contained **272 KiB** of Git objects, outside the harness’s temporary root. The run also produced Git missing-object/setup failures. This is a demonstrated write escape and retained external output, not merely an inferred malicious-environment possibility. The destination was disposable reviewer scratch, never an operator repository.

**Required correction:** Establish a controlled Git environment for the entire harness/backend subprocess boundary, including transport subprocesses; reject or remove object-directory, repository, alternate-object, and environment-injected configuration overrides. Add a disposable external sentinel-directory test proving it remains unchanged. This does not require production storage repairs.

### Blocker 3 — Captured-stream admission occurs after stores exist and permits partial replay

**Locations:** `crates/pim-regression/src/loader.rs:249–260`; `crates/pim-regression/src/replay.rs:101–111`; `crates/pim-regression/src/lib.rs`, bootstrap admission/run sequence.

`Corpus::load` verifies stream pins and UTF-8, but retains stream lines without strict decoding. During execution, `replay::run` collects decoding failures, keeps successfully decoded iotas, and then opens SQLite/Git stores and appends that partial stream anyway.

This contradicts the bounded loader contract: unsupported encoding/unknown fields must be refused **before backend creation or writes**, without lossy best-effort fallback.

**Measured repro:** Copied the corpus into reviewer scratch, added an unknown top-level field to the first captured iota, and updated that stream’s SHA pin so the test exercised admission rather than stale-pin rejection. Bootstrap admitted it and produced a report with **82 evaluated cells**, instead of rejecting the corpus before any stores. The probe’s subsequent summary printer failed on a setup-error record, but the completed harness report and evaluated-cell count establish the admission violation.

**Required correction:** Strictly decode and validate the entire captured stream, including its label/reference envelope, during corpus admission. Any invalid line must reject the complete input before `Scratch::new`; do not replay the surviving subset. Add a correctly pinned malformed-stream test asserting that no scratch/store was created.

### Additional actionable finding — Record-set negative controls can “detect” unrelated setup failures

**Location:** `crates/pim-regression/src/controls.rs:137–159`.

The assertion-tampering controls correctly check their untampered subject first. The omitted/duplicate-result controls do not. They merely require the modified report to return exit 2. A baseline already returning exit 2 because of missing cells or setup failures therefore satisfies both controls, regardless of whether the intended omission/duplication caused that result.

**Evidence level:** Direct code-path finding; the report tests supply a deliberately partial record set, and both controls still pass. This is not evidence that the main bootstrap ignores setup errors—it correctly refuses them.

**Correction:** Establish a usable baseline for these controls or require the specific missing/duplicate-cell reason introduced by the mutation. An unrelated setup failure must not count as successful detection.

## Scope conclusions

- Genuine D17/D21/D22 observations remain explicitly owned measured defects; the normal bootstrap did **not** count them as shipped passes.
- Ordinary success/setup-failure cleanup tests passed. The demonstrated cleanup/isolation failure is specifically ambient Git’s external object destination.
- No additional reproducible identity-normalization defect was established in this review; exact replay retains identity checks. Its certification evidence can nevertheless be bypassed under Blocker 1.
- Full CLI/facade execution was not rerun here. Their omitted inputs deliberately produced setup failures, not claimed passes.

These are bounded harness fixes and regression-test additions. They do not require expanding this plan into production lifecycle, migration, BPMN, or storage-repair work.
