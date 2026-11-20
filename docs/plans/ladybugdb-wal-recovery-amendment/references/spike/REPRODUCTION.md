# Reproducing the captured spikes

This directory contains copies of the report, receipts and small probe sources reviewed for feasibility. It is not a product backend or an implementation acceptance suite.

The three Python scripts are self-contained apart from their pinned uv dependencies. Run them from this directory using `uv run probe.py run`, `uv run owner_boundary.py`, and `uv run discovery.py`. They create only temporary synthetic stores; the first run replaces local `receipts/python.json`, so use a copied directory to preserve historical receipts.

For the Rust probe, materialize this entire `spike/` directory at `docs/research/003-ladybugdb-backends/` in a disposable checkout of the PIM source binding, then follow `rust-probe/README.md`. Its `pim-core` path dependency deliberately resolves to that checkout's real crate; it is not standalone without PIM source. Do not run Cargo in this captured bundle directory and infer results from a different relative dependency. The source manifest records the authoring checkout identity and core-file hashes; a changed core is a new measurement, not reproduction of the old one.

The historical native selection was mutable `latest`; its observed archive checksum is retained. An exact rerun requires that same artifact, not merely the crate pin. The implementation plan deliberately requires a fresh immutable native artifact and new acceptance evidence instead of relying on this known limitation.
