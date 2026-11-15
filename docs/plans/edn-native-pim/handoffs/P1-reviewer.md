# P1 independent review — `crates/pim-document` (pim-pan.2)

You are an **independent, read-only reviewer**, launched through acpx by the plan controller. The implementation worker is idle. Review the uncommitted P1 implementation in `/Users/james/workspace/dixson3/pim`:

- `crates/pim-document/**` (untracked)
- the root `Cargo.toml` members line and `Cargo.lock` (`git diff`)

**Read-only:** do not edit, create, stage or delete any file in the repository. Scratch files and experiments may go only under `/tmp/pim-edn-controller-3137c65e/resume/review/`. Probing ideas:

- Copy the crate there, or write a scratch test crate there that depends on `pim-document` by path, built with `CARGO_TARGET_DIR=/tmp/pim-edn-controller-3137c65e/resume/review/target`.
- Running `cargo test -p pim-document` in the repo is allowed.

Do not launch agents or acpx sessions.

## Normative references

`docs/plans/edn-native-pim/contracts.md` (C1, C1.8a/b, C2, C3, C3.5, §G, §L.1–3, §L.5, §D), `parser-selection.md`, `fixture-matrix.md` (every `ready-P1` row) and `evidence/P0.md` (P1 handoff). The worker's brief: `handoffs/P1-worker.md`.

## Challenge in particular (find real defects, not style)

1. **EDN compatibility.** Does anything valid under the PIM subset get mis-read? Does anything outside it get accepted when it should be refused? Cover tokens, escapes, symbols and keywords (`/` rules, `.`, `+`/`-` prefixes, `nil`/`true`/`false` as prefixes such as `nilx`), numbers (`-0`, `+1`, `1e5`, `1E5`, `1.5e-3`, leading zeros in exponents, `-` alone), strings (multiline, `\u` cases, invalid escapes), whitespace (commas, CR/LF, tabs, Unicode whitespace) and discard edge cases (`#_` at end, nested `#_ #_ a b`).
2. **Lossless trivia.** `print(parse(x)) == x` for every accepted input, including CRLF, comments at EOF without a newline, discards in maps, and trivia before the closing delimiter. Does the edit primitive preserve every other byte?
3. **Numbers and identity.** Is C1.8a/b exact? Integer↔float kind preserved, `-0.0`, i64 bounds, no `serde_json` text re-parse, keyword→string, no case conversion. Is the §L.5 semantic form correct (stamps and injected status excluded, authored values kept, sorted) and independent of layout and declaration order? Does F-01's plan match the oracle's 13-step order and props exactly? Is the app hash identical to `pim-app`'s?
4. **Deterministic diagnostics.** Codes and anchors as §D says. The sort order. Are cascade-suppression rules sound, never hiding a real error? Check the worker's listed interpretations (in its final report, summarized in the "Interpretations" list below) for any that contradict a contract.
5. **Hostile input.** Panics, stack overflow, quadratic blowups or unbounded memory on large or deep or adversarial input (long strings, many map entries, duplicate-key scans, 16 MiB of `#_`, long trivia runs, unterminated constructs at EOF).
6. **Acceptance.** Is any `ready-P1` matrix row missing, or does any test assert weakly (for example "an error occurred" rather than the exact code and position)? Do the tests actually exercise the fixtures?
7. **Boundaries.** No `pim-app` dependency, no applying mutations, no reading paths or URLs named inside documents, no tag handlers or evaluation, no process app shipped. Check that the edn-format dev-dependency does not leak into normal builds.

Interpretations the worker declared (assess them, do not take them on trust):

- the detail goes in `message`;
- `process`/`end` are exempted from the structural set when the process vocabulary is active;
- pending `#_` counts toward depth;
- edge semantic props exclude `pim-alias`;
- an unterminated string is `unbalanced_delimiter`;
- a leading `+` on numbers is accepted;
- uppercase hex in `:app_hash` passes the format check and then fails the hash comparison;
- unknown namespace header keys are `unknown_header_key`;
- the alias of a refused form is reserved to suppress cascades;
- `\` ends the previous token.

## Output

Reply with a findings list, most severe first. For each finding give:

- severity: blocker / major / minor / nit;
- file:line;
- the concrete failing input or scenario, and the observed versus expected behaviour (reproduced where possible, with the command);
- the contract clause it violates;
- a suggested fix.

Then list the matrix rows you confirmed and the probes you ran. Say plainly if you found no blocker or major issues. Do not pad the list.
