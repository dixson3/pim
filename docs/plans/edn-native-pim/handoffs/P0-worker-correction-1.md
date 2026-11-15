# P0 worker correction 1 (controller review)

Controller review of your turn 1 independently re-ran the anchors script (38/38 matrix positions match), the crate-probe `check` (exit 0) and the issue-plan oracle (exit 0, output byte-identical to `output.txt`). The core contracts are accepted in substance. Fix the following concrete gaps **in the same files you own**. The same ownership override applies: no beads, plan.md, log.md, evidence/, commits, crates/ source, `apps/` files, or agent launches.

1. **Dangling reference.** `contracts.md` C4.3 says "protection is B-10", but §B has no B-10; the alias-carrier protection decision is B-8. Fix it, and scan all three documents for any other reference to a nonexistent section, decision ID or fixture ID.

2. **Make the process-definition example fully determined.** P0 acceptance requires a process-definition example with unambiguous lowering and expected results. F-04's 38-iota lowering currently depends on an unwritten `process` AppSpec, so P5/P6 would still have to invent its status set, initial status, edge roles, label sets and readiness configuration. Do the following:
   - Add a **proposed** AppSpec sketch at `fixtures/sketch/process-app.sketch.toml`. It must be valid for the current `AppSpec::from_toml`: kinds `process`, `start-event`, `end-event`, `task`, `exclusive-gateway`; edge types `sequence-flow` and `element-of`, both non-blocking; an explicit status set, initial status and transitions (or a stated absence of them); and no `readiness` builtin. Mark it proposed (B-6) in a header comment. Do **not** create `apps/process.toml`.
   - Extend the oracle (a new standalone probe such as `probes/process-definition-oracle/`, or a mode of the existing one; same `[workspace]`/`CARGO_TARGET_DIR` rules) to parse that sketch with real `pim-core` and hand-apply F-04's §L.3 plan. Record in its `output.txt` the iota count and order, that no `conflict` arises from the flow and membership edges, the injected initial status, and the behaviour of a cycle among `sequence-flow` edges at the core layer (accepted by core and refused only by C12 profile validation, or otherwise; report what actually happens).
   - Update fixture-matrix F-04 (and S-xx/N-36..38 as relevant) with the oracle-measured results and the exact sketch hash. Keep the status `proposed (B-6)`.

3. **Float and number round-trip exactness** (affects exact restoration and digests). In C1.6/C1.8/C11.6, specify:
   - how a JSON float that has an integral value (for example `1.0`) is printed, so it re-reads as a float and not an integer;
   - `-0.0`;
   - the exponent form;
   - what `serde_json` / `pim_core::model::canonical_json` actually emit for these values in this workspace (cite the Cargo features, for example whether `float_roundtrip` or `arbitrary_precision` is enabled, and measure it in a probe).

   Make sure EDN print → read → canonical JSON is the identity for every iota value that can be represented. Add generated cases (G-12+) for `1.0`, `-0.0`, `0.1`, `1e300`, `5e-324` and `i64::MIN`.

4. **Alias-carrier collision with app label sets.** Per `crates/pim-core/src/appspec.rs:72-76`, a label prefix that names a declared label set is validated. Add to C3.5 that an app declaring a label set named `pim-alias` is refused at app resolution (state the code), and add a matrix case for it.

5. **Instance sketch consistency.**
   - S-02 uses replica `r-6f1c2b9e`, but C4.7 says `pim-doc-<uuid-v4>`. Align them, or say that the sketch value is a placeholder.
   - C11.1 must state whether the per-event `:digest` covers `at`. `Iota::canonical_bytes()` excludes it, and the sketch says "at excluded". State explicitly that `at` integrity rests on the `end` trailer digest, and make the C11.3 checks match.

Then re-run the anchors script, the crate `check`, both oracles and your link/whitespace check, and reply with:
- the files changed;
- the exact commands and their exit statuses;
- any new measured facts (especially the float/`canonical_json` behaviour and the process-oracle results);
- anything you could not settle.

Keep the reply concise.
