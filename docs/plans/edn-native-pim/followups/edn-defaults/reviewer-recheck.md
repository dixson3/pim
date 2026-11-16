# pim-68y reviewer re-check (read-only)

The worker reports these changes since your review:

**Code fixes**
1. `init` without `--force` now runs `precheck_bind` before any write. A refused `init` writes nothing: journal, specs and `.pim/pim.toml` are all unchanged. `--force` keeps its previous behaviour.
2. `check-oracle-mapping.py` re-pin rule is narrowed to an explicit `REPIN_LEAVES` set: the four fresh-init assertions, and only their hash leaves.
3. `apps/README.md` now explains historical-hash recovery and attribution.

**Docs turn**
- Root `README.md`.
- `docs/pim-edn/*`: a bundled-apps section, full old→new hashes, regeneration, C13, limits, and regenerated examples.
- `skills/pim/SKILL.md`.
- Overview:
  - a new renderer `moved` field (with tests);
  - `issue`/`provenance` baseline sources marked as moved to `apps/compat/`;
  - the `process-app` source now points at `apps/process.app.edn`;
  - `readme` drift and the `edn-language` sha refreshed;
  - one EDN-tab block updated.

**Controller verification**
- The overview `--check` passes.
- I inspected the `sources.json` diff: only `process-app`'s excerpt changed.

Rules are unchanged: read-only, with scratch work only under `/tmp/pim-edn-controller-3137c65e/edn-defaults/review/`. Do the following:

1. Re-run your finding-1 repro. Probe `init` edge cases: an unbound namespace with foreign stamps, same-hash re-init, `--force`, and `NAME@hash` pins.
2. Confirm that the narrowed re-pin rule cannot re-pin a stored historical hash.
3. Check the documentation for accuracy:
   - hashes, against actual `pim doc app-compile` output;
   - the store-safety claims;
   - draft-status boundaries;
   - the overview `moved` semantics: does a moved source still verify the moved bytes?
4. Report remaining or new findings (severity, file:line, repro), then a one-line verdict.
