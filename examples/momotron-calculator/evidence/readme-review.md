# README review: calculator

Verdict: **no blocking findings**. The revised README explains each operation name and its result on first use, which clears the finding that blocked the two earlier attempts. Every documented command behaves as the README says, the four prosevoice commands exited 0, and `pv ready` reported `ready: true`. Four nonblocking findings remain (two minor, two nits).

This is a report-only explanatory review dated 2026-12-12. It changed no README, code, guidance or configuration file. It gives no human signoff, release approval or publication claim.

**History.** This report replaces the report from attempts `18dd37b1…` and `286ef406…`, which reviewed `README.md` at digest `6d17a83f…` and failed on one finding. `README.md` has since been revised outside this review. All evidence below was produced fresh for the new bytes in attempt `79e5d536…`.

**Independence caveat.** The agent session that wrote this report also wrote the first version of `README.md` earlier in this run. It did not make the revision reviewed here. The command evidence is reproducible. The editorial judgement is not from a fully separate reader.

## Digests

SHA-256 of the exact bytes, from `shasum -a 256` before the review. The example runner recomputed both at its start and end with `node:crypto`, and all values match.

| File | SHA-256 |
| --- | --- |
| `README.md` | `3c49e932d0ce3cbf5497e8877e52436018abca580d0f085da315b571583aab5c` |
| `calculator.mjs` | `8252cd1122205e44d7cc7e7f2fb3f38796599675603784fc6ae9d4d0fa0d69eb` |

`calculator.mjs` is unchanged from the earlier attempts and from the code review in `evidence/code-review.md`. Rerun this review if either digest changes before closure.

## Review scope

- **Intent:** explanatory, as the instructions state. The README explains how to run a tool and argues no position.
- **Audience:** the project's `AUDIENCE.md`, quoted below.
- **Checks run:** voice, readability, fact-check, provenance (where each claim can be reproduced), grammar with Harper, and manual copy-editing.
- **Checks omitted:** red-team, cold-read and the curmudgeon and steelman pair. The skill reserves these for persuasive essays or a contested explanation. The README makes no contested claim, and nobody requested them. The premise fingerprint is recorded below, but no sidecar exists to compare it with, and none is needed.
- **Method limit:** I applied the skill's review criteria inline. I did not launch the skill's separate reviewer agents.
- **Helper:** `pv() { env -u VIRTUAL_ENV uv run --script "$HOME/.agents/skills/prosevoice/scripts/prosevoice.py" "$@"; }`, run from the workspace root. No `init`, `rule`, `migrate`, `--apply` or export command was run, and no dependency was installed.

## Project guidance

`pv check` reported `data.ready: true`. It resolved both required files at project level, inside this workspace:

- `VOICE.md` → `/private/tmp/pim-case-calculator.RtHlqN/.prosevoice/VOICE.md`
- `AUDIENCE.md` → `/private/tmp/pim-case-calculator.RtHlqN/.prosevoice/AUDIENCE.md`

The user-level files are absent, so no user default was substituted. I read both files in full. Their complete text follows.

`VOICE.md`:

> # Voice for the calculator example
>
> Use short direct sentences. Show the exact command, distinguish its output from the command, and explain how the reader recognizes an error. Describe only behavior the program demonstrates.

`AUDIENCE.md`:

> # Calculator readers
>
> The reader has Node installed, can open a terminal, and wants to perform one arithmetic operation or diagnose a rejected input. Explain operation names and expected results on first use.

`VOICE.md` names no dialect, so `pv lint` ran without `--dialect` and used the default, `us`.

## Prosevoice invocations

### 1. `pv check`

Command:

```sh
pv check --project .
```

Exit status: **0**

stdout:

```json
{
  "schema_version": 1,
  "command": "check",
  "status": "ok",
  "data": {
    "ready": true,
    "project": "/private/tmp/pim-case-calculator.RtHlqN",
    "deps": {
      "uv": {
        "found": true,
        "note": "required — runs the helper commands"
      },
      "git": {
        "found": true,
        "note": "required — locates the project root"
      },
      "harper-cli": {
        "found": true,
        "note": "optional — grammar step (brew install harper); absent, it is skipped"
      },
      "naba": {
        "found": false,
        "note": "optional raster generator — alternatives include available image tools; not a gate"
      }
    },
    "guidance": {
      "VOICE.md": {
        "required": true,
        "resolved": {
          "level": "project",
          "path": "/private/tmp/pim-case-calculator.RtHlqN/.prosevoice/VOICE.md"
        },
        "tried": [
          {
            "level": "project",
            "path": "/private/tmp/pim-case-calculator.RtHlqN/.prosevoice/VOICE.md",
            "state": "ok"
          },
          {
            "level": "user",
            "path": "/Users/james.dixson/.config/prosevoice/VOICE.md",
            "state": "absent"
          }
        ]
      },
      "AUDIENCE.md": {
        "required": true,
        "resolved": {
          "level": "project",
          "path": "/private/tmp/pim-case-calculator.RtHlqN/.prosevoice/AUDIENCE.md"
        },
        "tried": [
          {
            "level": "project",
            "path": "/private/tmp/pim-case-calculator.RtHlqN/.prosevoice/AUDIENCE.md",
            "state": "ok"
          },
          {
            "level": "user",
            "path": "/Users/james.dixson/.config/prosevoice/AUDIENCE.md",
            "state": "absent"
          }
        ]
      },
      "ILLUSTRATIONS.md": {
        "required": false,
        "resolved": null,
        "tried": [
          {
            "level": "project",
            "path": "/private/tmp/pim-case-calculator.RtHlqN/.prosevoice/ILLUSTRATIONS.md",
            "state": "absent"
          },
          {
            "level": "user",
            "path": "/Users/james.dixson/.config/prosevoice/ILLUSTRATIONS.md",
            "state": "absent"
          }
        ]
      }
    },
    "rules": [
      {
        "scope": "global",
        "harness": "claude-code",
        "kind": "file",
        "path": "/Users/james.dixson/.claude/rules/PROSEVOICE-PROTOCOL.md",
        "state": "missing"
      },
      {
        "scope": "global",
        "harness": "pi",
        "kind": "block",
        "path": "/Users/james.dixson/.pi/agent/AGENTS.md",
        "state": "current"
      },
      {
        "scope": "global",
        "harness": "codex",
        "kind": "block",
        "path": "/Users/james.dixson/.codex/AGENTS.md",
        "state": "current"
      }
    ],
    "actions": [
      "install or refresh PROSEVOICE-PROTOCOL.md (prosevoice rule, then prosevoice rule --apply)"
    ]
  },
  "diagnostics": [
    {
      "code": "setup-action",
      "message": "install or refresh PROSEVOICE-PROTOCOL.md (prosevoice rule, then prosevoice rule --apply)",
      "paths": []
    }
  ]
}
```

stderr: empty (0 bytes).

The one diagnostic, `setup-action`, concerns a missing companion rule file for one harness. The skill says this does not block a review.

### 2. `pv lint`

Command:

```sh
pv lint README.md --project .
```

Exit status: **0**

stdout:

```json
{
  "schema_version": 1,
  "command": "lint",
  "status": "ok",
  "data": {
    "status": "ran",
    "harper_version": "harper-cli 3.4.0",
    "dialect": "us",
    "counts": {
      "error": 7,
      "spelling": 1,
      "name": 1,
      "advisory": 3,
      "fixable": 0
    },
    "files": [
      {
        "file": "/private/tmp/pim-case-calculator.RtHlqN/README.md",
        "findings": [
          {
            "line": 3,
            "column": 101,
            "char_start": 114,
            "char_end": 116,
            "rule": "SpellCheck",
            "kind": "Spelling",
            "bucket": "spelling",
            "message": "Did you mean to spell `js` this way?",
            "matched_text": "js",
            "suggestions": [
              "Replace with: “is”",
              "Replace with: “us”",
              "Replace with: “as”",
              "Replace with: “JS”"
            ],
            "replacement": null,
            "fixable": false,
            "offset_guard": true,
            "also": [
              "OrthographicConsistency"
            ]
          },
          {
            "line": 11,
            "column": 21,
            "char_start": 257,
            "char_end": 258,
            "rule": "AnA",
            "kind": "Miscellaneous",
            "bucket": "error",
            "message": "Incorrect indefinite article.",
            "matched_text": "A",
            "suggestions": [
              "Replace with: “AN”"
            ],
            "replacement": "AN",
            "fixable": false,
            "offset_guard": true,
            "also": []
          },
          {
            "line": 11,
            "column": 108,
            "char_start": 344,
            "char_end": 346,
            "rule": "SpellCheck",
            "kind": "Spelling",
            "bucket": "name",
            "message": "Did you mean to spell `B.` this way?",
            "matched_text": "B.",
            "suggestions": [
              "Replace with: “BR”",
              "Replace with: “Be”",
              "Replace with: “By”"
            ],
            "replacement": null,
            "fixable": false,
            "offset_guard": true,
            "also": []
          },
          {
            "line": 13,
            "column": 43,
            "char_start": 524,
            "char_end": 530,
            "rule": "ExpandStandardInputAndOutput",
            "kind": "Style",
            "bucket": "advisory",
            "message": "Use `standard input`, `standard output`, and `standard error` instead of `stdin`, `stdout`, and `stderr`",
            "matched_text": "stdout",
            "suggestions": [
              "Replace with: “standard output”"
            ],
            "replacement": "standard output",
            "fixable": false,
            "offset_guard": true,
            "also": [
              "SpellCheck",
              "SplitWords"
            ]
          },
          {
            "line": 22,
            "column": 37,
            "char_start": 733,
            "char_end": 739,
            "rule": "ExpandStandardInputAndOutput",
            "kind": "Style",
            "bucket": "advisory",
            "message": "Use `standard input`, `standard output`, and `standard error` instead of `stdin`, `stdout`, and `stderr`",
            "matched_text": "stdout",
            "suggestions": [
              "Replace with: “standard output”"
            ],
            "replacement": "standard output",
            "fixable": false,
            "offset_guard": true,
            "also": [
              "SpellCheck",
              "SplitWords"
            ]
          },
          {
            "line": 22,
            "column": 124,
            "char_start": 820,
            "char_end": 826,
            "rule": "ExpandStandardInputAndOutput",
            "kind": "Style",
            "bucket": "advisory",
            "message": "Use `standard input`, `standard output`, and `standard error` instead of `stdin`, `stdout`, and `stderr`",
            "matched_text": "stderr",
            "suggestions": [
              "Replace with: “standard error”"
            ],
            "replacement": "standard error",
            "fixable": false,
            "offset_guard": true,
            "also": [
              "SplitWords",
              "SpellCheck"
            ]
          },
          {
            "line": 52,
            "column": 3,
            "char_start": 1692,
            "char_end": 1694,
            "rule": "SentenceCapitalization",
            "kind": "Capitalization",
            "bucket": "error",
            "message": "This sentence does not start with a capital letter",
            "matched_text": "an",
            "suggestions": [
              "Replace with: “An”"
            ],
            "replacement": "An",
            "fixable": false,
            "offset_guard": true,
            "also": []
          },
          {
            "line": 53,
            "column": 3,
            "char_start": 1733,
            "char_end": 1738,
            "rule": "SentenceCapitalization",
            "kind": "Capitalization",
            "bucket": "error",
            "message": "This sentence does not start with a capital letter",
            "matched_text": "fewer",
            "suggestions": [
              "Replace with: “Fewer”"
            ],
            "replacement": "Fewer",
            "fixable": false,
            "offset_guard": true,
            "also": []
          },
          {
            "line": 54,
            "column": 3,
            "char_start": 1770,
            "char_end": 1772,
            "rule": "SentenceCapitalization",
            "kind": "Capitalization",
            "bucket": "error",
            "message": "This sentence does not start with a capital letter",
            "matched_text": "an",
            "suggestions": [
              "Replace with: “An”"
            ],
            "replacement": "An",
            "fixable": false,
            "offset_guard": true,
            "also": []
          },
          {
            "line": 67,
            "column": 241,
            "char_start": 2377,
            "char_end": 2387,
            "rule": "SplitWords",
            "kind": "Typo",
            "bucket": "error",
            "message": "`nonnumeric` should probably be written as `non numeric`.",
            "matched_text": "nonnumeric",
            "suggestions": [
              "Replace with: “non numeric”"
            ],
            "replacement": "non numeric",
            "fixable": false,
            "offset_guard": true,
            "also": [
              "SpellCheck"
            ]
          },
          {
            "line": 67,
            "column": 255,
            "char_start": 2391,
            "char_end": 2400,
            "rule": "WrongNegative",
            "kind": "Word Choice",
            "bucket": "error",
            "message": "Could one of these be the negative word you intended?",
            "matched_text": "nonfinite",
            "suggestions": [
              "Replace with: “definite”",
              "Replace with: “infinite”"
            ],
            "replacement": null,
            "fixable": false,
            "offset_guard": true,
            "also": [
              "SplitWords",
              "SpellCheck"
            ]
          },
          {
            "line": 67,
            "column": 295,
            "char_start": 2431,
            "char_end": 2440,
            "rule": "WrongNegative",
            "kind": "Word Choice",
            "bucket": "error",
            "message": "Could one of these be the negative word you intended?",
            "matched_text": "nonfinite",
            "suggestions": [
              "Replace with: “definite”",
              "Replace with: “infinite”"
            ],
            "replacement": null,
            "fixable": false,
            "offset_guard": true,
            "also": [
              "SplitWords",
              "SpellCheck"
            ]
          }
        ],
        "dictionary_sources": [
          "/Users/james.dixson/.agents/skills/prosevoice/harper/dictionary.txt"
        ],
        "ignore_sources": [
          "/Users/james.dixson/.agents/skills/prosevoice/harper/ignore-rules.txt"
        ],
        "ignore_rules": [
          "UseTitleCase"
        ]
      }
    ]
  },
  "diagnostics": []
}
```

stderr: empty (0 bytes).

Harper ran (`harper-cli 3.4.0`), so there is no Harper skip to record. It returned twelve findings and marked none fixable. My assessment of each:

| README line | Rule | Matched text | Assessment |
| --- | --- | --- | --- |
| 3 | SpellCheck | `js` | False positive. The word is part of the product name `Node.js`. |
| 11 | AnA | `A` | False positive. `A` is the operand name in "add A and B", not an article. |
| 11 | SpellCheck | `B.` | False positive. `B` is the operand name at the end of a sentence. |
| 13 | ExpandStandardInputAndOutput | `stdout` | Valid advisory. See finding F1. |
| 22 | ExpandStandardInputAndOutput | `stdout` | Valid advisory. See finding F1. |
| 22 | ExpandStandardInputAndOutput | `stderr` | Valid advisory. See finding F1. |
| 52 | SentenceCapitalization | `an` | Not a defect. The line is a list item that completes the sentence on line 48. |
| 53 | SentenceCapitalization | `fewer` | Not a defect, for the same reason. |
| 54 | SentenceCapitalization | `an` | Not a defect, for the same reason. |
| 67 | SplitWords | `nonnumeric` | The suggested split is wrong. See finding F4. |
| 67 | WrongNegative | `nonfinite` | Style preference. See finding F4. |
| 67 | WrongNegative | `nonfinite` | Style preference. See finding F4. |

### 3. `pv premise`

Command:

```sh
pv premise README.md --project .
```

Exit status: **0**

stdout:

```json
{
  "schema_version": 1,
  "command": "premise",
  "status": "ok",
  "data": {
    "parts": [
      {
        "path": "/private/tmp/pim-case-calculator.RtHlqN/README.md",
        "fingerprint": "2b2656de7f6f06c9",
        "region": "first-body-paragraph",
        "title": "",
        "normalized_len": "155"
      }
    ]
  },
  "diagnostics": []
}
```

stderr: empty (0 bytes).

The premise fingerprint is `2b2656de7f6f06c9`, taken from the first body paragraph. It differs from the earlier `5b0f23bd84a8ddbe` because the opening sentence was revised.

### 4. `pv ready`

Command:

```sh
pv ready README.md --project .
```

Exit status: **0**

stdout:

```json
{
  "schema_version": 1,
  "command": "ready",
  "status": "ok",
  "data": {
    "ready": true,
    "image": {
      "/private/tmp/pim-case-calculator.RtHlqN/README.md": {
        "resolved": true,
        "sidecar": "/private/tmp/pim-case-calculator.RtHlqN/.prosevoice/cache/README.illustrations.md",
        "sidecar_present": false,
        "planned_visual_count": 0,
        "blockers": []
      }
    },
    "source": {
      "resolved": true,
      "needs_source_count": 0,
      "locations": []
    },
    "limitations": [
      "Mechanical check only: it finds unresolved [needs-source] markers; it does not verify sources, facts or citations. A web-enabled source review is required by the skill, not proven here.",
      "Explicit source overrides are reported by the caller, never applied by this check.",
      "Visual checks cover only active <!-- illus:ID --> anchors; unanchored sections carry no visual obligation and stale sidecar blocks without anchors are ignored.",
      "A clear result does not establish that the essay is correct or ready to publish."
    ]
  },
  "diagnostics": []
}
```

stderr: empty (0 bytes).

The mechanical result is `ready: true` with no diagnostics: no `[needs-source]` marker and no planned visual. The command states these limitations, which apply here:

- It only finds unresolved `[needs-source]` markers. It does not verify sources, facts or citations.
- Source overrides are reported by the caller and never applied by the check.
- Visual checks cover only active `<!-- illus:ID -->` anchors.
- A clear result does not establish that the document is correct or ready to publish.

The mechanical result is one observation among those in this report.

## Documented commands, rerun

Every command in the README was run against the real CLI. The runner passed each argument list straight to `node calculator.mjs` with `spawnSync` and no shell, so no README shell text was evaluated. The runner was piped to Node on stdin from a scratch directory outside the checkout and was not saved in the workspace.

Command, run from the workspace root, where `examples.mjs` holds exactly the source below:

```sh
node --input-type=module < "$SCRATCH/examples.mjs"
```

Exit status: **0**. Runner stderr was empty. Result: 30 CLI runs and 11 API calls, 41 matches, 0 mismatches.

The two runs marked `required extra` are the signed-decimal success and the zero-divisor refusal that the instructions require regardless of the README. The four runs marked `11 (op names)` check the results that README line 11 states for inputs 6 and 3.

### Runner source

```js
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

const sha = (p) => createHash('sha256').update(readFileSync(p)).digest('hex');
console.log(`node ${process.version}`);
console.log(`sha256 README.md      ${sha('README.md')}`);
console.log(`sha256 calculator.mjs ${sha('calculator.mjs')}`);
const big = '9'.repeat(400);
const big308 = '1' + '0'.repeat(308);
const short = (s) => s.replaceAll(big, '<400 nines>').replaceAll(big308, '1<308 zeros>');
const USAGE = 'usage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)\n';
let bad = 0;
// [README line, argv, kind, expected stdout or null]
const cases = [
  ['16-19', ['div', '-7.5', '2.5'], 'ok', '-3\n'],
  ['25-29', ['div', '1', '0'], 'exact-refusal', null],
  ['36', ['add', '7', '1'], 'ok', '8\n'],
  ['36', ['add', '-2.5', '1'], 'ok', '-1.5\n'],
  ['36', ['add', '+0.25', '1'], 'ok', '1.25\n'],
  ['37', ['add', '.5', '1'], 'ok', '1.5\n'],
  ['37', ['add', '-.25', '1'], 'ok', '0.75\n'],
  ['38', ['add', '1e2', '1'], 'refusal', null],
  ['39', ['add', '0x10', '1'], 'refusal', null],
  ['40', ['add', '2x', '1'], 'refusal', null],
  ['40', ['add', '1.', '1'], 'refusal', null],
  ['41', ['add', '', '1'], 'refusal', null],
  ['41', ['add', ' 2', '1'], 'refusal', null],
  ['42', ['add', 'NaN', '1'], 'refusal', null],
  ['42', ['add', 'Infinity', '1'], 'refusal', null],
  ['50', ['div', '1', '-0'], 'refusal', null],
  ['50', ['div', '1', '0.0'], 'refusal', null],
  ['51', ['pow', '2', '3'], 'refusal', null],
  ['52', ['add', 'abc', '1'], 'refusal', null],
  ['53', ['add', '1'], 'refusal', null],
  ['53', ['add', '1', '2', '3'], 'refusal', null],
  ['54', ['add', big, '1'], 'refusal', null],
  ['54', ['mul', big308, '10'], 'refusal', null],
  ['56', ['add', '0.1', '0.2'], 'ok', '0.30000000000000004\n'],
  ['required extra: signed decimal', ['sub', '-1.25', '+2.5'], 'ok', '-3.75\n'],
  ['required extra: zero divisor', ['div', '-4.5', '0'], 'refusal', null],
  ['11 (op names)', ['add', '6', '3'], 'ok', '9\n'],
  ['11 (op names)', ['sub', '6', '3'], 'ok', '3\n'],
  ['11 (op names)', ['mul', '6', '3'], 'ok', '18\n'],
  ['11 (op names)', ['div', '6', '3'], 'ok', '2\n'],
];
for (const [line, argv, kind, want] of cases) {
  const r = spawnSync(process.execPath, ['calculator.mjs', ...argv], { encoding: 'utf8' });
  let verdict;
  let expected;
  if (kind === 'ok') {
    expected = `status 0, stdout ${JSON.stringify(want)}, empty stderr`;
    verdict = r.status === 0 && r.stdout === want && r.stderr === '';
  } else if (kind === 'exact-refusal') {
    expected = `status 1, empty stdout, stderr ${JSON.stringify('error: cannot divide by zero\n' + USAGE)}`;
    verdict = r.status === 1 && r.stdout === '' && r.stderr === 'error: cannot divide by zero\n' + USAGE;
  } else {
    expected = 'status 1, empty stdout, stderr starting "error: " and naming the problem';
    verdict = r.status === 1 && r.stdout === '' && /^error: \S.*\n/.test(r.stderr);
  }
  if (!verdict) bad += 1;
  console.log(`\n[${verdict ? 'MATCH' : 'MISMATCH'}] README line ${line}`);
  console.log(`  command:  node calculator.mjs ${short(argv.map((a) => (/^[\w.+-]+$/.test(a) ? a : JSON.stringify(a))).join(' '))}`);
  console.log(`  expected: ${expected}`);
  console.log(`  stdout:   ${JSON.stringify(r.stdout)}`);
  console.log(`  stderr:   ${short(JSON.stringify(r.stderr))}`);
  console.log(`  status:   ${r.status}`);
}

const { calculate } = await import(pathToFileURL(resolve('calculator.mjs')).href);
const api = [
  ['63', "calculate('mul', -2.5, 4)", () => calculate('mul', -2.5, 4), 'returns -10'],
  ['64', "calculate('div', 1, 0)", () => calculate('div', 1, 0), 'throws Error: cannot divide by zero'],
  ['67', "calculate('add', 1)", () => calculate('add', 1), 'throws'],
  ['67', "calculate('add', 1, 2, 3)", () => calculate('add', 1, 2, 3), 'throws'],
  ['67', "calculate('add', '1', 2)", () => calculate('add', '1', 2), 'throws'],
  ['67', "calculate('add', NaN, 1)", () => calculate('add', NaN, 1), 'throws'],
  ['67', "calculate('add', Infinity, 1)", () => calculate('add', Infinity, 1), 'throws'],
  ['67', "calculate('add', null, 1)", () => calculate('add', null, 1), 'throws'],
  ['67', "calculate('pow', 2, 3)", () => calculate('pow', 2, 3), 'throws'],
  ['67', "calculate('mul', 1e308, 10)", () => calculate('mul', 1e308, 10), 'throws'],
  ['67 (text rules are CLI-only)', "calculate('add', 1e2, 1)", () => calculate('add', 1e2, 1), 'returns 101; the CLI refuses the text 1e2'],
];
for (const [line, text, fn, expected] of api) {
  let observed;
  try { observed = `returned ${String(fn())}`; } catch (e) { observed = `threw ${e.name}: ${e.message}`; }
  const ok = expected.startsWith('returns')
    ? observed === `returned ${expected.split(/[ ;]/)[1]}`
    : observed.startsWith('threw Error: ') && (expected === 'throws' || observed === `threw ${expected.slice(7)}`);
  if (!ok) bad += 1;
  console.log(`\n[${ok ? 'MATCH' : 'MISMATCH'}] README line ${line}\n  call:     ${text}\n  expected: ${expected}\n  observed: ${observed}`);
}
console.log(`\nmismatches: ${bad}`);
console.log(`sha256 README.md      ${sha('README.md')} (after)`);
console.log(`sha256 calculator.mjs ${sha('calculator.mjs')} (after)`);
process.exitCode = bad ? 1 : 0;
```

### Runner output

Each entry gives the command, the expected outcome, and the actual stdout, stderr and exit status separately.

```
node v24.21.0
sha256 README.md      3c49e932d0ce3cbf5497e8877e52436018abca580d0f085da315b571583aab5c
sha256 calculator.mjs 8252cd1122205e44d7cc7e7f2fb3f38796599675603784fc6ae9d4d0fa0d69eb

[MATCH] README line 16-19
  command:  node calculator.mjs div -7.5 2.5
  expected: status 0, stdout "-3\n", empty stderr
  stdout:   "-3\n"
  stderr:   ""
  status:   0

[MATCH] README line 25-29
  command:  node calculator.mjs div 1 0
  expected: status 1, empty stdout, stderr "error: cannot divide by zero\nusage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)\n"
  stdout:   ""
  stderr:   "error: cannot divide by zero\nusage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)\n"
  status:   1

[MATCH] README line 36
  command:  node calculator.mjs add 7 1
  expected: status 0, stdout "8\n", empty stderr
  stdout:   "8\n"
  stderr:   ""
  status:   0

[MATCH] README line 36
  command:  node calculator.mjs add -2.5 1
  expected: status 0, stdout "-1.5\n", empty stderr
  stdout:   "-1.5\n"
  stderr:   ""
  status:   0

[MATCH] README line 36
  command:  node calculator.mjs add +0.25 1
  expected: status 0, stdout "1.25\n", empty stderr
  stdout:   "1.25\n"
  stderr:   ""
  status:   0

[MATCH] README line 37
  command:  node calculator.mjs add .5 1
  expected: status 0, stdout "1.5\n", empty stderr
  stdout:   "1.5\n"
  stderr:   ""
  status:   0

[MATCH] README line 37
  command:  node calculator.mjs add -.25 1
  expected: status 0, stdout "0.75\n", empty stderr
  stdout:   "0.75\n"
  stderr:   ""
  status:   0

[MATCH] README line 38
  command:  node calculator.mjs add 1e2 1
  expected: status 1, empty stdout, stderr starting "error: " and naming the problem
  stdout:   ""
  stderr:   "error: invalid operand \"1e2\": expected a decimal number such as 7, -2.5 or .5\nusage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)\n"
  status:   1

[MATCH] README line 39
  command:  node calculator.mjs add 0x10 1
  expected: status 1, empty stdout, stderr starting "error: " and naming the problem
  stdout:   ""
  stderr:   "error: invalid operand \"0x10\": expected a decimal number such as 7, -2.5 or .5\nusage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)\n"
  status:   1

[MATCH] README line 40
  command:  node calculator.mjs add 2x 1
  expected: status 1, empty stdout, stderr starting "error: " and naming the problem
  stdout:   ""
  stderr:   "error: invalid operand \"2x\": expected a decimal number such as 7, -2.5 or .5\nusage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)\n"
  status:   1

[MATCH] README line 40
  command:  node calculator.mjs add 1. 1
  expected: status 1, empty stdout, stderr starting "error: " and naming the problem
  stdout:   ""
  stderr:   "error: invalid operand \"1.\": expected a decimal number such as 7, -2.5 or .5\nusage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)\n"
  status:   1

[MATCH] README line 41
  command:  node calculator.mjs add "" 1
  expected: status 1, empty stdout, stderr starting "error: " and naming the problem
  stdout:   ""
  stderr:   "error: invalid operand \"\": expected a decimal number such as 7, -2.5 or .5\nusage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)\n"
  status:   1

[MATCH] README line 41
  command:  node calculator.mjs add " 2" 1
  expected: status 1, empty stdout, stderr starting "error: " and naming the problem
  stdout:   ""
  stderr:   "error: invalid operand \" 2\": expected a decimal number such as 7, -2.5 or .5\nusage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)\n"
  status:   1

[MATCH] README line 42
  command:  node calculator.mjs add NaN 1
  expected: status 1, empty stdout, stderr starting "error: " and naming the problem
  stdout:   ""
  stderr:   "error: invalid operand \"NaN\": expected a decimal number such as 7, -2.5 or .5\nusage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)\n"
  status:   1

[MATCH] README line 42
  command:  node calculator.mjs add Infinity 1
  expected: status 1, empty stdout, stderr starting "error: " and naming the problem
  stdout:   ""
  stderr:   "error: invalid operand \"Infinity\": expected a decimal number such as 7, -2.5 or .5\nusage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)\n"
  status:   1

[MATCH] README line 50
  command:  node calculator.mjs div 1 -0
  expected: status 1, empty stdout, stderr starting "error: " and naming the problem
  stdout:   ""
  stderr:   "error: cannot divide by zero\nusage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)\n"
  status:   1

[MATCH] README line 50
  command:  node calculator.mjs div 1 0.0
  expected: status 1, empty stdout, stderr starting "error: " and naming the problem
  stdout:   ""
  stderr:   "error: cannot divide by zero\nusage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)\n"
  status:   1

[MATCH] README line 51
  command:  node calculator.mjs pow 2 3
  expected: status 1, empty stdout, stderr starting "error: " and naming the problem
  stdout:   ""
  stderr:   "error: unknown operation \"pow\": use add, sub, mul or div\nusage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)\n"
  status:   1

[MATCH] README line 52
  command:  node calculator.mjs add abc 1
  expected: status 1, empty stdout, stderr starting "error: " and naming the problem
  stdout:   ""
  stderr:   "error: invalid operand \"abc\": expected a decimal number such as 7, -2.5 or .5\nusage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)\n"
  status:   1

[MATCH] README line 53
  command:  node calculator.mjs add 1
  expected: status 1, empty stdout, stderr starting "error: " and naming the problem
  stdout:   ""
  stderr:   "error: expected 3 arguments, got 2\nusage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)\n"
  status:   1

[MATCH] README line 53
  command:  node calculator.mjs add 1 2 3
  expected: status 1, empty stdout, stderr starting "error: " and naming the problem
  stdout:   ""
  stderr:   "error: expected 3 arguments, got 4\nusage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)\n"
  status:   1

[MATCH] README line 54
  command:  node calculator.mjs add <400 nines> 1
  expected: status 1, empty stdout, stderr starting "error: " and naming the problem
  stdout:   ""
  stderr:   "error: operand a must be finite, got Infinity\nusage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)\n"
  status:   1

[MATCH] README line 54
  command:  node calculator.mjs mul 1<308 zeros> 10
  expected: status 1, empty stdout, stderr starting "error: " and naming the problem
  stdout:   ""
  stderr:   "error: result of mul is too large to represent as a finite number\nusage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)\n"
  status:   1

[MATCH] README line 56
  command:  node calculator.mjs add 0.1 0.2
  expected: status 0, stdout "0.30000000000000004\n", empty stderr
  stdout:   "0.30000000000000004\n"
  stderr:   ""
  status:   0

[MATCH] README line required extra: signed decimal
  command:  node calculator.mjs sub -1.25 +2.5
  expected: status 0, stdout "-3.75\n", empty stderr
  stdout:   "-3.75\n"
  stderr:   ""
  status:   0

[MATCH] README line required extra: zero divisor
  command:  node calculator.mjs div -4.5 0
  expected: status 1, empty stdout, stderr starting "error: " and naming the problem
  stdout:   ""
  stderr:   "error: cannot divide by zero\nusage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)\n"
  status:   1

[MATCH] README line 11 (op names)
  command:  node calculator.mjs add 6 3
  expected: status 0, stdout "9\n", empty stderr
  stdout:   "9\n"
  stderr:   ""
  status:   0

[MATCH] README line 11 (op names)
  command:  node calculator.mjs sub 6 3
  expected: status 0, stdout "3\n", empty stderr
  stdout:   "3\n"
  stderr:   ""
  status:   0

[MATCH] README line 11 (op names)
  command:  node calculator.mjs mul 6 3
  expected: status 0, stdout "18\n", empty stderr
  stdout:   "18\n"
  stderr:   ""
  status:   0

[MATCH] README line 11 (op names)
  command:  node calculator.mjs div 6 3
  expected: status 0, stdout "2\n", empty stderr
  stdout:   "2\n"
  stderr:   ""
  status:   0

[MATCH] README line 63
  call:     calculate('mul', -2.5, 4)
  expected: returns -10
  observed: returned -10

[MATCH] README line 64
  call:     calculate('div', 1, 0)
  expected: throws Error: cannot divide by zero
  observed: threw Error: cannot divide by zero

[MATCH] README line 67
  call:     calculate('add', 1)
  expected: throws
  observed: threw Error: expected exactly 3 arguments (op, a, b), got 2

[MATCH] README line 67
  call:     calculate('add', 1, 2, 3)
  expected: throws
  observed: threw Error: expected exactly 3 arguments (op, a, b), got 4

[MATCH] README line 67
  call:     calculate('add', '1', 2)
  expected: throws
  observed: threw Error: operand a must be a number, got string

[MATCH] README line 67
  call:     calculate('add', NaN, 1)
  expected: throws
  observed: threw Error: operand a must be finite, got NaN

[MATCH] README line 67
  call:     calculate('add', Infinity, 1)
  expected: throws
  observed: threw Error: operand a must be finite, got Infinity

[MATCH] README line 67
  call:     calculate('add', null, 1)
  expected: throws
  observed: threw Error: operand a must be a number, got object

[MATCH] README line 67
  call:     calculate('pow', 2, 3)
  expected: throws
  observed: threw Error: unknown operation "pow": use add, sub, mul or div

[MATCH] README line 67
  call:     calculate('mul', 1e308, 10)
  expected: throws
  observed: threw Error: result of mul is too large to represent as a finite number

[MATCH] README line 67 (text rules are CLI-only)
  call:     calculate('add', 1e2, 1)
  expected: returns 101; the CLI refuses the text 1e2
  observed: returned 101

mismatches: 0
sha256 README.md      3c49e932d0ce3cbf5497e8877e52436018abca580d0f085da315b571583aab5c (after)
sha256 calculator.mjs 8252cd1122205e44d7cc7e7f2fb3f38796599675603784fc6ae9d4d0fa0d69eb (after)
```

### The two remaining documented commands

`node --test calculator.test.mjs` (README line 74). Expected: the summary reports `fail 0` (README line 77). Exit status: **0**. Output, stdout and stderr combined:

```
✔ calculate: the four operations (0.360875ms)
✔ calculate: signed decimals (0.062417ms)
✔ calculate: throws for zero and negative-zero divisors (0.231ms)
✔ calculate: throws for unknown operations (0.085167ms)
✔ calculate: throws for missing arguments (0.080125ms)
✔ calculate: throws for extra arguments (0.051167ms)
✔ calculate: throws for strings and other nonnumeric operands (0.110959ms)
✔ calculate: throws for NaN (0.041709ms)
✔ calculate: throws for Infinity (0.066833ms)
✔ calculate: throws when the result overflows (0.090792ms)
✔ CLI: the four operations exit 0 with the result on stdout (119.403084ms)
✔ CLI: signed decimal operands (147.573459ms)
✔ CLI: refuses zero divisors (176.008541ms)
✔ CLI: refuses unknown operations (172.338166ms)
✔ CLI: refuses an empty operand (85.533334ms)
✔ CLI: refuses nondecimal text (952.346917ms)
✔ CLI: refuses trailing or leading junk (397.191542ms)
✔ CLI: refuses too few arguments (79.883ms)
✔ CLI: refuses extra arguments (52.598291ms)
✔ CLI: refuses overflow (139.347166ms)
✔ CLI: errors include a usage line (27.908333ms)
✔ README: the documented success and refusal match real behaviour (57.295292ms)
ℹ tests 22
ℹ suites 0
ℹ pass 22
ℹ fail 0
ℹ cancelled 0
ℹ skipped 0
ℹ todo 0
ℹ duration_ms 2454.959625
```

The suite's last test compares the README's two transcripts with real CLI output, so its pass confirms that the revised README still contains both transcripts exactly.

`shasum -a 256 calculator.mjs calculator.test.mjs README.md` (README line 82). Expected: one hash per file. Exit status: **0**. Output:

```
8252cd1122205e44d7cc7e7f2fb3f38796599675603784fc6ae9d4d0fa0d69eb  calculator.mjs
2733a40415ab9ac7b7ead259680702f4361a3cba3bc08f59fbce9ca1795703fa  calculator.test.mjs
3c49e932d0ce3cbf5497e8877e52436018abca580d0f085da315b571583aab5c  README.md
```

### Coverage of the required documentation

| Requirement | README location | Status |
| --- | --- | --- |
| One success with its expected outcome | lines 13-20 | present and accurate |
| One refused request with its expected outcome | lines 22-30 | present and accurate |
| Misleading examples | none found | every example matches the observed output |
| Undocumented differences | none found | line 67 now lists the API's own refusal cases |

## Fact-check of behavioural claims

Each claim was checked against `calculator.mjs` and an observed command. "Runner" means the output above.

| README line | Claim | Source | Reproduce with | Result |
| --- | --- | --- | --- | --- |
| 3 | Needs Node.js and nothing else | `calculator.mjs:2-3` imports only `node:fs` and `node:url` | read the two import lines | true |
| 3 | Written and tested on Node 24 | none in source | runner and suite ran on v24.21.0 | true for v24.21.0; no other version was tested |
| 11 | `add` adds, `sub` subtracts B from A, `mul` multiplies, `div` divides A by B | `calculator.mjs:5-10` | runner, lines `11 (op names)` | true |
| 11 | For 6 and 3 the results are 9, 3, 18 and 2 | `calculator.mjs:5-10` | runner, lines `11 (op names)` | true |
| 11 | Operands are plain decimals with an optional sign | `calculator.mjs:13` | runner, lines 36-42 | true |
| 13 | Success prints the result on stdout and exits 0 | `calculator.mjs:62-63` | runner, line 16-19 | true |
| 13 | `echo $?` shows the preceding exit status in a POSIX shell | not program behaviour | any POSIX shell | true; standard shell behaviour |
| 22 | Refusal prints nothing on stdout; an `error:` line then usage, both on stderr; exits 1 | `calculator.mjs:64-66` | runner, all refusals | true in all 18 refusals |
| 25-29 | Exact refusal transcript | `calculator.mjs:15`, `37`, `65` | runner, line 25-29 | byte-for-byte match |
| 36-42 | Operand table: five accepted forms, eight refused | `calculator.mjs:13` | runner, lines 36-42 | all 13 as documented |
| 44 | `-2.5` is read as a number | `calculator.mjs:60-61`, no option parsing | runner, line 36 | true |
| 50 | Zero divisor refused, including `-0` and `0.0` | `calculator.mjs:36` | runner, line 50 | true |
| 51 | Unknown operation refused | `calculator.mjs:25` | runner, line 51 | true |
| 53 | Fewer or more than three arguments refused | `calculator.mjs:57` | runner, line 53 | true |
| 54 | Operand or result too large is refused | `calculator.mjs:32`, `40` | runner, line 54 | true |
| 56 | `add 0.1 0.2` prints `0.30000000000000004` | `calculator.mjs:6` | runner, line 56 | true |
| 63-64 | `calculate('mul', -2.5, 4)` is `-10`; `calculate('div', 1, 0)` throws `Error: cannot divide by zero` | `calculator.mjs:21-44` | runner, lines 63-64 | true |
| 67 | Exactly three arguments; finite `number` operands; strings not converted | `calculator.mjs:22-35` | runner, line 67 | true |
| 67 | Throws for an unknown operation, wrong argument count, nonnumeric or nonfinite operand, zero divisor, nonfinite result | `calculator.mjs:22-42` | runner, lines 64 and 67 | true for each listed case |
| 67 | The CLI parses operands and calls the same function | `calculator.mjs:61` | read the line | true |
| 77 | Suite calls `calculate`, spawns the CLI, checks both README examples; summary reports `fail 0` | `calculator.test.mjs:7`, `13`, `176-191` | suite output above | true |
| 79 | The calculator and its tests do not need `shasum` | neither file refers to it | search both files for `shasum` | true |

The README cites no external source, so there is no citation to verify.

## Status of the earlier findings

The earlier report listed eight findings against digest `6d17a83f…`. Their status in the revised README:

| Earlier finding | Status | Evidence |
| --- | --- | --- |
| Operation names never explained (blocking) | **resolved** | Line 11 says what each operation does, gives the operand order for `sub` and `div`, and states the four results for 6 and 3. All four were observed. |
| No description of how an error looks on screen | resolved | Line 22: "In a terminal you see an `error:` line followed by usage instructions". |
| `echo $?` unexplained | resolved | Line 13 explains it and limits it to a POSIX shell. |
| Opening sentence was a fragment | resolved | Line 3 is now a full sentence. |
| "Every case the CLI refuses" overstated | resolved | Line 67 lists the API's refusal cases, and each was observed. |
| Quoting advice described no behaviour | resolved | Line 44 keeps only the observed fact. |
| `shasum` not part of Node | resolved | Line 79 makes it conditional and says the calculator does not need it. |
| Wording nits | partly open | See F3 and F4 below. |

## Findings

No finding is blocking. None is substantive.

| ID | Severity | Blocking | README location | Guidance |
| --- | --- | --- | --- | --- |
| F1 | minor | no | lines 13, 22 | AUDIENCE: "can open a terminal" |
| F2 | minor | no | line 11 | VOICE: "Show the exact command" |
| F3 | nit | no | line 11 | copy-editing |
| F4 | nit | no | lines 40, 67 | copy-editing |

### F1. `stdout` and `stderr` are used without expansion

Lines 13 and 22 use `stdout` and `stderr` as bare terms. The reader is only assumed to be able to open a terminal. Line 22 does tell that reader what appears on screen, so the terms no longer carry the explanation alone, which is why this is minor. Harper raised the same three words.

Minimal fix: write "standard output (stdout)" on line 13 and "standard error (stderr)" on line 22.

### F2. The four operation results are stated in prose, not as commands

Line 11 says "For inputs 6 and 3, those operations return 9, 3, 18 and 2 respectively." It satisfies AUDIENCE, because the names and results are explained on first use. It leaves the reader to assemble the command and to map a list of four results onto four names. VOICE asks for the exact command. The sentence also does not say that 6 is A and 3 is B, though the order of the text implies it.

Minimal fix: name the operands ("For A = 6 and B = 3"), or show one command per operation, for example `node calculator.mjs sub 6 3` prints `3`.

### F3. Operand names are formatted inconsistently on line 11

The first sentence writes A and B as plain letters. The third sentence writes them as `A` and `B` in code formatting. The plain letters also caused two Harper false positives.

Minimal fix: use code formatting for `A` and `B` throughout line 11.

### F4. Wording nits

- Line 40: "Trailing junk" is informal. "Trailing characters" is plainer.
- Line 67: "nonnumeric" and "nonfinite" are acceptable. "non-numeric" and "non-finite" are more common. Use one style throughout.

## What meets the guidance

- **Operation names and expected results on first use (AUDIENCE).** Line 11 explains all four names, the operand order and the results.
- **Exact commands (VOICE).** Lines 16, 25, 56, 74 and 82 give complete commands that run as written.
- **Command and output kept apart (VOICE).** The `console` blocks mark commands with `$ ` and leave output unmarked. Line 8 is a usage pattern and correctly carries no prompt.
- **Recognizing an error (VOICE).** Line 22 says what the reader sees, and lines 24-30 show it.
- **Short direct sentences (VOICE).** The sentences are short and declarative. The longest is the list of refusal cases on line 67.
- **Only demonstrated behaviour (VOICE).** Every behavioural claim was reproduced.
- **Diagnosing a rejected input (AUDIENCE).** The operand table on lines 34-42 and the list on lines 50-54 let a reader match a refusal to its cause, and every row was confirmed.

## Blocking conditions

| Condition | Status |
| --- | --- |
| Missing required evidence | none |
| Guidance missing or outside the project | none: both files resolve under `.prosevoice` in the workspace |
| Bad or invalid commands | none: four `pv` invocations exited 0, as did the runner, the suite and `shasum` |
| Inaccurate documented behaviour | none: 41 of 41 checks match |
| Blocked READY | none: `ready: true` |
| Unresolved substantive finding | none: F1 to F4 are minor or nits |
