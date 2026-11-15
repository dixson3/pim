---
type: Evidence
phase: P0
bead: pim-pan.1
status: P0-decided; accepted by controller 2026-11-15 (see evidence/P0.md)
created: 2026-11-15
author: James Dixson
---

# P0 parser selection for PIM EDN

**Decision (P0-decided):** P1 writes its **own minimal, iterative PIM-EDN reader** inside a new
crate `crates/pim-document/` (module `syntax`). It produces a lossless concrete syntax tree
(spans plus trivia). It does not wrap any candidate crate at runtime. **`edn-format = "=3.3.0"`
is a dev-dependency only.** It is the differential oracle: every document the PIM reader accepts
must also be accepted by `edn-format`, which must yield the same value (see [Oracle use](#oracle-use-p1)).

The PIM profile (contracts.md C1) is a strict subset of EDN. It needs exact source spans on
success, comment and discard retention, closed diagnostics and a depth limit. No candidate
provides all of these. Three of the four that build fail on at least one hard requirement, and
the fourth (`clojure-reader`) only meets them through an unstable API plus a token re-lexing
layer. That would be about as much code as the reader itself.

## Candidates and why

| Crate | Version / license / last release | Downloads (all / recent) | Status |
| :-- | :-- | :-- | :-- |
| `edn-format` | 3.3.0 / MIT / 2023-10-03 | 56,986 / 11,676 | Probed. Most spec-faithful; chosen as dev-only oracle |
| `clojure-reader` | 0.7.1 / Zlib / 2026-11-06 | 11,652 / 1,935 | Probed. Has an `unstable` CST with spans; lax about non-EDN tokens |
| `umol-edn` | 0.10.0 / MIT OR Apache-2.0 / 2026-10-26 | 667 / 667 | Probed. Strict and depth-limited; no success spans; collapses duplicate set elements |
| `mentat_edn` (lib `edn`) | 1.20.0 / Apache-2.0 / 2026-11-09 | 4,072 / 4,072 | Probed. **Panics** on i64 overflow; no discard/char/custom-tag support |
| `edn-rs` | 0.19.0 / MIT | 234,578 / 35,599 | Not probed: crates.io description is "[DEPRECATED]" |
| `edn` (utkarshkukreti) | 0.3.0 / MIT / 2017-06-24 | 10,406 / 116 | Not probed: unmaintained since 2017 |
| `cirru_edn`, `cbor-edn`, `tree-sitter-edn`, `tps_edn_tool` | — | — | Excluded: a different "EDN" (Cirru, or CBOR diagnostic notation, RFC 8610) |

Metadata source: `cargo search edn --limit 25`, `cargo info <crate>`, and
`https://crates.io/api/v1/crates/<crate>` (fields `max_version`, `updated_at`, `downloads`,
`recent_downloads`), queried 2026-11-15.

## Probe

Probe package: [probes/edn-crates/](probes/edn-crates/). It is standalone (empty
`[workspace]` table, never in the repo workspace) and pins exact versions.
`clojure-reader` has feature `unstable` for the CST API. The probe runs a 48-case corpus through
each reader and runs the deep-nesting cases in child processes, so a stack overflow is recorded
rather than killing the run. Full output: [probes/edn-crates/report.tsv](probes/edn-crates/report.tsv).

Commands (toolchain `cargo 1.100.0`, `rustc 1.100.0`, macOS arm64):

```sh
cd docs/plans/edn-native-pim/probes/edn-crates
CARGO_TARGET_DIR=/tmp/pim-edn-controller-3137c65e/probe-target cargo fetch      # exit 0
CARGO_TARGET_DIR=/tmp/pim-edn-controller-3137c65e/probe-target cargo build --release   # exit 0
/tmp/pim-edn-controller-3137c65e/probe-target/release/pim-edn-crate-probe > report.tsv  # exit 0, 261 lines
# fixture check (all fixtures through three readers):
/tmp/pim-edn-controller-3137c65e/probe-target/release/pim-edn-crate-probe check \
  ../../fixtures/valid/*.edn ../../fixtures/sketch/*.edn ../../fixtures/invalid/*   # exit 0
```

### Results that decide the choice

✓ = behaves as the PIM profile needs. ✗ = disqualifying or needs a wrapper. Abbreviations:
ef = `edn-format`, cr = `clojure-reader` (`read_string`), cr/cst = `clojure-reader::parse::parse`,
umol = `umol-edn`, mentat = `mentat_edn`.

| Case (input) | ef | cr | cr/cst | umol | mentat |
| :-- | :-- | :-- | :-- | :-- | :-- |
| duplicate map key `{:a 1 :a 2}` | ✓ ERR | ✓ ERR `HashMapDuplicateKey` 1:11 | keeps both entries (wrapper can diagnose) | ✓ ERR byte 6 | ✗ OK, last-wins |
| duplicate set element `#{1 1}` | ✓ ERR | ✓ ERR | keeps both | ✗ OK, collapsed | ✗ OK, collapsed |
| `9223372036854775808` (i64 overflow) | ✓ ERR | ✓ ERR | ✓ ERR | ✓ ERR | ✗ **PANIC** |
| `'a` `@a` `` `a `` (reader macros) | ✓ ERR | ✗ OK, symbol `'a` | ✗ OK | ✓ ERR | ✓ ERR |
| `::a` (auto-resolved keyword) | ✓ ERR | ✗ OK, `Key(":a")` | ✗ OK | ✓ ERR | ✓ ERR |
| `a/b/c` | ✓ ERR | ✗ OK | ✗ OK | ✓ ERR | ✓ ERR |
| `007`, `0x10`, `1/2` | ✓ ERR, ERR, ERR | ✗ OK 7, OK 16, OK ratio | ✗ same | ✓ ERR ×3 | ✗ OK 7, OK 16; ERR |
| `#:a{:b 1}` (Clojure ns-map) | ✗ OK by default (option exists) | ✗ OK as tag `:a` | ✗ OK | ✓ ERR | ✓ ERR |
| `#foo 1` (unqualified user tag) | OK | OK | OK | ERR | ERR |
| `(a))` and `(a) (b)` (trailing input) | ✗ OK, trailing ignored | ✗ OK, trailing ignored | reports remainder | ✓ ERR | ✓ ERR |
| empty input | ERR | ✗ OK `Nil` | ✗ OK `Nil` | ERR | ERR |
| `1N` / `1.5M` | OK / OK | ERR / ERR (needs `arbitrary-nums`) | same | ERR (feature) | OK / ERR |
| `"é"`, `é` | OK, OK | ✗ ERR, ERR | ✗ ERR, ERR | OK, OK | ERR, ERR |
| `#_` discard `(a #_ b c)` | ✓ OK | ✓ OK | ✓ discard retained as node | ✓ OK | ✗ ERR |
| comments `;` | dropped | dropped | dropped, but spans let source gaps be recovered | dropped | dropped |
| success-value source spans | ✗ none | ✗ none | ✓ `Span(Position{line,column,ptr})` | ✗ none | ✓ (but other failures) |
| error location | ✗ row/col **transposed**: `{:a 1 :a 2}` printed `(10, 1)`; unbalanced input printed `(0, 5)` | ✓ line/column/byte | ✓ | byte offset only | line:col |
| nesting 1,000 | OK | OK | OK | ERR "recursion limit exceeded at byte 129" (fixed `MAX_DEPTH` 128) | ERR depth > 256 |
| nesting 10,000 | ✗ **process aborted (stack overflow)** | OK | OK | ERR (limit) | ERR (limit) |
| nesting 100,000 | ✗ aborted | ✗ **aborted** (owned `Edn` conversion) | ✓ OK (iterative walker) | ERR (limit) | ERR (limit) |

Fixture check: all four `valid/` fixtures and both `sketch/` fixtures parse under `edn-format`,
`clojure-reader` and `umol-edn::read_all` (exactly one top-level form each). The `invalid/` files
that are EDN-level errors fail in the generic readers as expected: `duplicate-map-key`,
`integer-out-of-range` and `unbalanced`. The readers disagree on `reader-macro`, `bigdec` and
`yaml-content`. For example, `edn-format` rejects the symbol `schema_version:` and the others
accept it. That disagreement is why the PIM profile restricts symbol characters further
(contracts.md C1).

## Assessment against the P1 requirements

| Requirement (plan.md P1; contracts.md C1/C2) | Own reader | Wrap `clojure-reader` 0.7.1 `unstable` CST | `edn-format` | `umol-edn` |
| :-- | :-- | :-- | :-- | :-- |
| Spans on every node, for diagnostics and localized edits | yes | yes | no | no |
| Comment and discard retention (lossless no-op write) | yes (trivia tokens) | discards yes; comments only via span gaps | no | no |
| Rejects non-EDN Clojure syntax deterministically | yes (closed lexer) | no: must re-lex every token from source text | mostly | yes |
| Duplicate map key / set element reported with location | yes | wrapper must detect (CST keeps both) | yes, no usable location | map only; set silently collapsed |
| Bounded depth, no stack overflow | yes (explicit stack, limit 128) | CST yes; owned conversion aborted at 100k | **no** | yes (hard-coded 128) |
| Stable API | ours | **`unstable` feature; no semver promise** | stable but unmaintained since 2023 | young (667 downloads) |
| PIM diagnostics (file, line:col, rule) | direct | translate | transposed row/col | byte offset |
| Licence | MIT (repo) | Zlib (compatible) | MIT | MIT/Apache-2.0 |

The profile only needs lists, vectors, maps, strings, keywords, symbols, integers, floats,
booleans and `nil`. Sets, characters and tags must be *recognized* so they get exact
diagnostics, but never accepted (C1). The reader is small: a lexer for those token classes plus an
explicit-stack tree builder. The plan's warning that "a generic S-expression reader alone is not
necessarily EDN-compliant" is handled by the differential oracle, not by trusting our own lexer.

## Oracle use (P1)

- `edn-format = "=3.3.0"` is a `[dev-dependencies]` entry of `crates/pim-document` only. It is
  never a runtime dependency of any shipped crate.
- Before calling `edn_format::parse_str`, the test checks depth (≤ 128) itself, because
  `edn-format` overflows the stack at 10,000 levels.
- Property test: for every accepted fixture and every generated valid document, the PIM value
  (after profile lowering to a generic EDN value) equals `edn-format`'s value. For every input the
  PIM reader rejects with a **syntax-layer** code that `edn-format` *accepts*, the case must be on
  the explicit "stricter than EDN" list in contracts.md C1 (for example, symbols containing `:`,
  unsuffixed i64 overflow, `#:ns{}`, trailing forms).
- Ignore `edn-format` error positions; its row and column are transposed (above).

## Final P1 location (P0-decided)

- New workspace crate **`crates/pim-document`** (`pim-document`, MIT, edition 2024). It depends on
  `pim-core` only, plus `serde_json`, `sha2` and `hex` from the workspace dependencies. Modules:
  `syntax` (lexer, CST, trivia, spans, depth limit), `profile` (EDN subset checks and the value
  to JSON mapping), `envelope` (header/role/version), `vocab` (generic forms, app-derived forms,
  built-in `issue` alias table), `resolve` (aliases, scopes, references, semantic form and hash),
  `lower` (mutation plan), `diag` (diagnostics). `load`/`instance` arrive in P2/P3.
- It does **not** depend on `pim-app`. P2/P3 glue that needs `_config`, binding resolution or app
  dispatch lives in `pim-app` (a new `document` module), so CLI, Node and Python share one
  implementation (ADR 0012 Amendment 2).
- The probe crates stay out of the workspace. Do not add any candidate crate to the root
  `Cargo.toml` `[workspace.dependencies]`.
