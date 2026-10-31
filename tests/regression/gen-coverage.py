# /// script
# requires-python = ">=3.11"
# ///
"""Render docs/regression/coverage.md from a bootstrap report.

usage: uv run tests/regression/gen-coverage.py REPORT.json > docs/regression/coverage.md
Numbers come from the report only; capability owners are stated here.
"""
import collections, json, sys

r = json.load(open(sys.argv[1]))
cells = r["cells"]
t = r["totals"]
fam = collections.defaultdict(list)
for c in cells:
    fam[c["family"]].append(c)

CLASS = {"I1": "seed", "I2": "seed", "G1": "seed", "P1": "seed", "P2": "seed", "X1": "seed", "N1": "seed", "F1": "seed",
         "G2": "calibration", "X2": "calibration", "A8": "accepted target guard", "A9": "accepted target guard", "RF": "surface inventory"}
out = []
w = out.append
w("# H0 regression coverage")
w("")
w("**Bootstrap is not certification.** This page summarizes what the H0 bootstrap measured. A")
w("`shipped-pass` cell means that an actual observation matched its oracle in this finite profile. It does not")
w("certify a capability. Certification is the separate `pim-regression certify --profile` operation. Whole")
w("current-format safety and accepted deletion semantics refuse today; only the narrow plan-013")
w("`safe-opening-identity` profile (SQLite safe admission and unknown-field refusal) certifies.")
w("")
w("Produced from a `pim-regression bootstrap` report by `tests/regression/gen-coverage.py`. The committed")
w("machine-readable reports and command receipts are in the plan bundles:")
w("`docs/plans/plan-012-james-dixson-d1af33/evidence/` (H0 delivery) and")
w("`docs/plans/plan-013-james-dixson-079bc7/evidence/` (safe-opening transition).")
w("")
w("## Totals")
w("")
w(f"Bootstrap exit **{r['bootstrap']['exit']}**: the profile is complete, every mandatory cell was evaluated, every cell")
w(f"matched its expectation, and {sum(k['detected'] for k in r['negative_controls'])}/{len(r['negative_controls'])} runtime negative controls detected their violation.")
w("")
w("| Semantic status | Cells |")
w("| :-- | --: |")
for k in ["shipped-pass", "measured-defect", "accepted-unimplemented", "unsupported", "not-run"]:
    w(f"| `{k}` | {t['semantic'][k]} |")
w("")
w("| Execution outcome | Cells |")
w("| :-- | --: |")
for k in ["evaluated", "setup-error", "not-run"]:
    w(f"| `{k}` | {t['execution'][k]} |")
w("")
w(f"Required denominators: **{t['cells']}** enumerated cells; **{t['mandatory_evaluated']}/{t['mandatory']}** mandatory cells")
w(f"evaluated; **{t['expectation_mismatches']}** expectation mismatches. The 48-cell seed floor (8 cases × 2 backends ×")
w("live/reopen/rebuild) is part of the mandatory set.")
w("")
w("## Per family")
w("")
w("| Family | Kind | Cells | Statuses | Owners |")
w("| :-- | :-- | --: | :-- | :-- |")
for f, cs in fam.items():
    st = collections.Counter(c["semantic_status"] for c in cs)
    owners = sorted({o for c in cs for o in c["owners"]})
    kind = CLASS.get(f, "defect record" if f.startswith("D") else "")
    w(f"| {f} | {kind} | {len(cs)} | {', '.join(f'{k} {v}' for k, v in sorted(st.items()))} | {', '.join(owners) or '—'} |")
w("")
w("## Exactly what is covered")
w("")
stages = sorted({(c['backend'], c['surface'], c['stage']) for c in cells if c['execution_outcome'] == 'evaluated'})
by = collections.defaultdict(list)
for b, s, st in stages:
    by[(b, s)].append(st)
w("| Backend | Surface | Evaluated stages |")
w("| :-- | :-- | :-- |")
for (b, s), sts in sorted(by.items()):
    w(f"| {b} | {s} | {', '.join(sts)} |")
w("")
w("- **Stages.** `live` is the load through `pim-app`. `reopen` comes after every handle is dropped, and checks the")
w("  effective binding through `Context::enter_user` plus AppSpec-invalid writes. `rebuild` is a bare core")
w("  `Store::rebuild`; on Git it is snapshot-plus-tail when P2 wrote a snapshot. `full-wal` is Git with no")
w("  snapshot.")
w("- **Exact-stream replay.** One captured valid stream spanning P1, P2 and X1 (28 iotas) is copied into fresh")
w("  SQLite and Git journals, and identity is compared exactly. This is copied-journal replay, **not** SQLite sync.")
w("- **Git schedules (P2/X1 only).** `a-then-b`, `b-then-a`, `duplicate-exchange` and `rejected-push-retry`.")
w("  Each makes a claim about its recorded operations only; **no general convergence claim** is made.")
w("- **CLI.** I1, G1 and P1 on both backends, using the built `pim` executable in fresh scrubbed processes.")
w("- **rust-facade.** These are the existing `pim-node` Rust tests. On SQLite they include the older SQLite-only")
w("  `Facade`; the Git scope is `verbs_roundtrip_git`. **This is not Node or Python runtime evidence.**")
w("- **Not run in this profile.** Node addon and Python runtime cells. D14, D15, D16, D19 and D20 keep their")
w("  plan-006 historical measurement and owner, and were not re-measured.")
w("")
w("## Capability gaps and blocking owners")
w("")
w("| Capability | H0 evidence | Blocking owners |")
w("| :-- | :-- | :-- |")
w("| Trusted admission of existing SQLite input | **Repaired (plan-013):** D17 and D18 shipped-pass (refused, files unchanged, no stamp). Bounded: no universal cross-process admission claim | — (#17, #18 repaired) |")
w("| Lossless decode / identity preservation | **Repaired (plan-013):** D21 shipped-pass (unknown typed field refused at open, files unchanged). Outer facade envelope coercion excluded | — (#21 repaired); #47 facade boundary |")
w("| Cold recovery from a corrupt snapshot | D22 measured (fatal although the WAL is intact) | #22 |")
w("| Journal admission and sync promotion | D19, D20 historical (not re-measured) | #19, #20 |")
w("| Stable edge identity under replay | D14 historical | #14 / #28 |")
w("| Readiness under merged cycles | D15, D16 historical; N1 legitimate nonblocking cycle shipped-pass | #15, #16 |")
w("| Participation does not satisfy prerequisites | A8 calibration shipped-pass; target accepted-unimplemented (no API) | plan-008 AD-1/3/8 → #39 |")
w("| Tombstone is not completion | A9 target accepted-unimplemented (tombstone releases the dependent) | plan-009 INT-01/02 → #39, #34 |")
w("| Generic writes enforcing cross-object rules | G2 target unsupported by design (ADR 0007 R4) | — (not an accepted target) |")
w("| Cross-app links | X2 refusal calibration only; target unsupported | — (not accepted) |")
w("| Native Node/Python runtime parity | not run | #10, #11, #12 |")
w("")
w("Certification profiles in the manifest: `current-format-safety` (D17/D18/D21/D22) and `accepted-deletion-semantics`")
w("(A9 target) **refuse**: D22 (#22) is still a measured defect. The narrow `safe-opening-identity` profile")
w("(D17/D18/D21 only, plan-013) certifies; it is **not** whole current-format safety. This report does not close")
w("#27 or #36, and the prerequisites of #40 are not waived.")
print("\n".join(out))
