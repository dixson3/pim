---
type: Reference
okf_spec: OKF-PLAN
description: 'Current locations of three relocated historical raw captures; original round-3 logs and payload bytes remain unchanged.'
---
# Current raw-capture locations

Packaging addendum added after round 3, under explicit operator authorization. Three raw inputs were relocated byte-for-byte into the installed audit's existing fixture subtree. Paths here are relative to the plan bundle root:

| Former location under this counterexamples directory | Current bundle-relative location |
| :-- | :-- |
| h2-gitconfig-hooks/gitconfig | assets/fixtures/round-3-raw-captures/h2-gitconfig-hooks/gitconfig |
| h2-gitconfig-hooks/pre-push | assets/fixtures/round-3-raw-captures/h2-gitconfig-hooks/pre-push |
| h4-null-payload-proxy/pim-proxy | assets/fixtures/round-3-raw-captures/h4-null-payload-proxy/pim-proxy |

See `evidence/packaging-relocation/relocation.md` and `evidence/packaging-relocation/mapping.json` for before/after hashes, preserved executable modes and current reproduction guidance. Existing logs, reports and original command evidence in this directory were not rewritten. Embedded temporary paths inside the captured inputs are historical; do not execute those archived files in place.
