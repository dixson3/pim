Follow-on from plan **plan-005-james-dixson-c37634** (bindings parity), local bead `pim-d6k`.

plan-005 ends with a locally buildable `pim-node` addon (`crates/pim-node/pim.node` via `npm run build`) and an abi3 `pim-py` wheel (`crates/pim-py/scripts/build_native.py`), both tested. Publishing was explicitly out of scope (scoping decision D5, per the ADR 0010 deferral).

Remaining work:

- Publish `pim-node` to npm (prebuilt addons per platform).
- Publish `pim-py` to PyPI (abi3 wheels per platform).
- A Linux/Windows CI build matrix (plan risk R7). Builds are only verified on macOS today. Since ADR 0010 Amendment 1 the bindings link the git backend (release dylib about 7.0 MB, wheel about 3.0 MB), so the matrix must cover gix.

References: `docs/adr/0010-embedding-architecture.md` (Amendment 1), `docs/plans/plan-005-james-dixson-c37634/`.
