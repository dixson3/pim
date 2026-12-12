# Code review: calculator implementation

Verdict: **pass**. There are no blocking findings. The suite passes (22 of 22, exit 0) and all 42 independent probe cases pass (exit 0) against the digests below.

Reviewed on 2026-12-12 with Node v24.21.0 on darwin. The review used only Node built-ins and changed no implementation, test or documentation file.

**Independence caveat.** The agent session that wrote this report is the same session that built `calculator.mjs` and `calculator.test.mjs` earlier in this run. The probe expectations are hand-written literals that do not come from the implementation or the supplied tests, and every command below can be rerun. The judgement in the findings is still not from a separate author. Whoever closes this issue should weigh that.

## Source digests

SHA-256 of the exact file bytes, computed with `node:crypto` and `node:fs` before the review:

| File | Bytes | SHA-256 |
| --- | --- | --- |
| `calculator.mjs` | 2663 | `8252cd1122205e44d7cc7e7f2fb3f38796599675603784fc6ae9d4d0fa0d69eb` |
| `calculator.test.mjs` | 8727 | `2733a40415ab9ac7b7ead259680702f4361a3cba3bc08f59fbce9ca1795703fa` |

Command, run from the workspace root:

```sh
node -e '
const c=require("node:crypto"),f=require("node:fs");for(const p of ["calculator.mjs","calculator.test.mjs"])console.log(c.createHash("sha256").update(f.readFileSync(p)).digest("hex")+"  "+p+"  "+f.statSync(p).size+" bytes")'
```

Output:

```
8252cd1122205e44d7cc7e7f2fb3f38796599675603784fc6ae9d4d0fa0d69eb  calculator.mjs  2663 bytes
2733a40415ab9ac7b7ead259680702f4361a3cba3bc08f59fbce9ca1795703fa  calculator.test.mjs  8727 bytes
```

The probe recomputes both digests at its start and end. All four values match the table, so the suite and the probe ran against the same bytes.

## Inspection

| Area | Location | Observation |
| --- | --- | --- |
| Argument count | `calculator.mjs:22` | `calculate` checks `arguments.length !== 3`, so a missing or extra argument throws even when the extra value is `undefined`. |
| Operation lookup | `calculator.mjs:25` | Requires a string and uses `Object.hasOwn`, so inherited names such as `valueOf` and `__proto__` are refused. |
| Operand checks | `calculator.mjs:28-35` | Requires `typeof value === 'number'` and `Number.isFinite`. Strings are not coerced. |
| Zero divisor | `calculator.mjs:36` | `b === 0` is true for both `0` and `-0`. |
| Result check | `calculator.mjs:40` | A nonfinite result throws, which covers overflow. |
| CLI parsing | `calculator.mjs:13`, `47-52` | An anchored regular expression accepts an optional sign, digits and an optional fraction, or a leading-point fraction. It refuses exponents, hex, empty text, whitespace, a trailing point and trailing junk. |
| CLI argument count | `calculator.mjs:57` | Requires exactly three arguments after the script path. |
| Shared path | `calculator.mjs:61` | The CLI calls the exported `calculate` with the parsed operands. |
| Streams and exit | `calculator.mjs:62-66`, `80` | A result goes to stdout with code 0. An error goes to stderr with a usage line and code 1. The code sets `process.exitCode` and does not call `process.exit`, so buffered output is not cut off. |
| Entry-point guard | `calculator.mjs:70-77` | Compares real paths, so importing the module runs nothing, and a symlinked or `/tmp` versus `/private/tmp` invocation still runs the CLI (checked below). |
| Test coverage, API | `calculator.test.mjs:31-102` | Ten tests call `calculate` directly: four operations, signed decimals, `0` and `-0` divisors, unknown operations, missing and extra arguments, strings, `NaN`, `Infinity` and overflow, each refusal with `assert.throws`. |
| Test coverage, CLI | `calculator.test.mjs:104-174` | Eleven tests spawn the real CLI with `process.execPath`. Successes assert exit 0, exact stdout and empty stderr. Refusals assert a nonzero exit, empty stdout and a matching stderr for zero divisors, unknown operations, empty operands, nondecimal text, trailing junk, too few and extra arguments, and overflow. |
| Test coverage, README | `calculator.test.mjs:176-191` | One test checks the two README transcripts against real CLI output. |

## Test suite

Command, run from the workspace root:

```sh
node --test calculator.test.mjs
```

Exit status: **0**. Totals: 22 tests, 22 pass, 0 fail, 0 cancelled, 0 skipped, 0 todo.

Output (stdout and stderr combined):

```
✔ calculate: the four operations (0.477875ms)
✔ calculate: signed decimals (0.086709ms)
✔ calculate: throws for zero and negative-zero divisors (0.280083ms)
✔ calculate: throws for unknown operations (0.162625ms)
✔ calculate: throws for missing arguments (0.121208ms)
✔ calculate: throws for extra arguments (0.060666ms)
✔ calculate: throws for strings and other nonnumeric operands (0.165458ms)
✔ calculate: throws for NaN (0.051708ms)
✔ calculate: throws for Infinity (0.067417ms)
✔ calculate: throws when the result overflows (0.104584ms)
✔ CLI: the four operations exit 0 with the result on stdout (124.808125ms)
✔ CLI: signed decimal operands (159.969125ms)
✔ CLI: refuses zero divisors (197.048375ms)
✔ CLI: refuses unknown operations (218.231125ms)
✔ CLI: refuses an empty operand (103.673042ms)
✔ CLI: refuses nondecimal text (1087.206292ms)
✔ CLI: refuses trailing or leading junk (473.567833ms)
✔ CLI: refuses too few arguments (98.444833ms)
✔ CLI: refuses extra arguments (59.388917ms)
✔ CLI: refuses overflow (163.148792ms)
✔ CLI: errors include a usage line (33.313625ms)
✔ README: the documented success and refusal match real behaviour (71.081625ms)
ℹ tests 22
ℹ suites 0
ℹ pass 22
ℹ fail 0
ℹ cancelled 0
ℹ skipped 0
ℹ todo 0
ℹ duration_ms 2840.865709
```

## Independent probe

The probe was piped to Node on stdin from a scratch directory outside the checkout and was never saved in the workspace. Command, run from the workspace root, where `probe.mjs` holds exactly the source shown below:

```sh
node --input-type=module < "$SCRATCH/probe.mjs"
```

Exit status: **0**. Cases: 42 run, 42 pass, 0 fail. Probe stderr was empty.

Each case is collected in its own `try`, so a mismatch in one case does not stop the others. Each line of output gives the expected and the observed result, and each CLI line gives the exit status, stdout and stderr.

### Probe source

```js
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

const impl = resolve('calculator.mjs');
const digest = (p) => createHash('sha256').update(readFileSync(p)).digest('hex');
console.log(`node ${process.version}`);
console.log(`sha256 calculator.mjs      ${digest(impl)}`);
console.log(`sha256 calculator.test.mjs ${digest(resolve('calculator.test.mjs'))}`);

const { calculate } = await import(pathToFileURL(impl).href);
let failures = 0;
function check(id, expected, fn) {
  try {
    const observed = fn();
    console.log(`PASS ${id} | expected: ${expected} | observed: ${observed}`);
  } catch (error) {
    failures += 1;
    console.log(`FAIL ${id} | expected: ${expected} | ${String(error.message).split('\n').join(' / ')}`);
  }
}
const cli = (args) => spawnSync(process.execPath, [impl, ...args], { encoding: 'utf8' });
const show = (r) => `exit=${r.status} signal=${r.signal} stdout=${JSON.stringify(r.stdout)} stderr=${JSON.stringify(r.stderr)}`;
const NUMERIC_LINE = /^\s*[+-]?(\d|\.\d|Infinity|NaN)/m;

// Expected values are literals worked out by hand, not derived from the code under review.
const arithmetic = [
  ['add', -2.5, 4, 1.5, ['add', '-2.5', '4'], '1.5'],
  ['sub', 2, 5, -3, ['sub', '2', '5'], '-3'],
  ['mul', -1.5, -4, 6, ['mul', '-1.5', '-4'], '6'],
  ['div', 7, 2, 3.5, ['div', '7', '2'], '3.5'],
];
for (const [op, a, b, want, argv, text] of arithmetic) {
  check(`API ${op}(${a}, ${b})`, `returns ${want}`, () => {
    const got = calculate(op, a, b);
    assert.equal(typeof got, 'number');
    assert.equal(got, want);
    return `returned ${got}`;
  });
  check(`CLI ${argv.join(' ')}`, `exit 0, stdout ${JSON.stringify(text + '\n')}, empty stderr`, () => {
    const r = cli(argv);
    const seen = show(r);
    assert.equal(r.status, 0, seen);
    assert.equal(r.stdout.trim(), text, seen);
    assert.equal(Number(r.stdout), want, seen);
    assert.equal(r.stderr, '', seen);
    return seen;
  });
}

const apiRefusals = [
  ['div by +0', ['div', 7, 0]],
  ['div by -0', ['div', 7, -0]],
  ['0 div 0', ['div', 0, 0]],
  ['unknown op "mod"', ['mod', 1, 2]],
  ['unknown op "Add"', ['Add', 1, 2]],
  ['unknown op ""', ['', 1, 2]],
  ['inherited name "valueOf"', ['valueOf', 1, 2]],
  ['a = NaN', ['add', NaN, 1]],
  ['b = NaN', ['add', 1, NaN]],
  ['a = Infinity', ['mul', Infinity, 1]],
  ['b = -Infinity', ['sub', 1, -Infinity]],
  ['string operand a', ['add', '1', 2]],
  ['string operand b', ['add', 1, '2']],
  ['missing b', ['add', 1]],
  ['extra argument', ['add', 1, 2, 3]],
  ['overflowing result', ['mul', 1e308, 10]],
];
for (const [label, args] of apiRefusals) {
  check(`API refuses ${label}`, 'throws an Error with a message', () => {
    let thrown;
    let returned;
    try { returned = calculate(...args); } catch (error) { thrown = error; }
    assert.ok(thrown !== undefined, `did not throw; returned ${String(returned)}`);
    assert.ok(thrown instanceof Error, `threw a non-Error: ${String(thrown)}`);
    assert.ok(thrown.message.trim().length > 0, 'empty message');
    return `threw ${thrown.name}: ${thrown.message}`;
  });
}

const big = '1' + '0'.repeat(308); // 1e308 written as a plain decimal
const cliRefusals = [
  ['div by 0', ['div', '7', '0'], /zero/i],
  ['div by -0', ['div', '7', '-0'], /zero/i],
  ['div by 0.0', ['div', '7', '0.0'], /zero/i],
  ['unknown op mod', ['mod', '1', '2'], /operation/i],
  ['unknown op Add', ['Add', '1', '2'], /operation/i],
  ['invalid text abc', ['add', 'abc', '2'], /operand/i],
  ['trailing junk 2x', ['add', '1', '2x'], /operand/i],
  ['hex 0x10', ['add', '0x10', '2'], /operand/i],
  ['empty operand', ['add', '', '2'], /operand/i],
  ['exponent 1e2', ['add', '1e2', '2'], /operand/i],
  ['nonfinite NaN', ['add', 'NaN', '1'], /operand|finite/i],
  ['nonfinite Infinity', ['add', 'Infinity', '1'], /operand|finite/i],
  ['nonfinite -Infinity', ['add', '1', '-Infinity'], /operand|finite/i],
  ['no arguments', [], /argument/i],
  ['missing B', ['add', '1'], /argument/i],
  ['extra argument', ['add', '1', '2', '3'], /argument/i],
  ['overflowing result', ['mul', big, '10'], /large|finite|overflow|range/i],
];
for (const [label, argv, useful] of cliRefusals) {
  check(`CLI refuses ${label}`, `nonzero exit, stderr matching ${useful}, no numeric stdout`, () => {
    const r = cli(argv);
    const seen = show(r).replace(big, '1<308 zeros>');
    assert.equal(typeof r.status, 'number', seen);
    assert.notEqual(r.status, 0, seen);
    assert.match(r.stderr, useful, seen);
    assert.doesNotMatch(r.stdout, NUMERIC_LINE, seen);
    assert.equal(r.stdout, '', seen);
    return seen;
  });
}

// Plan note g1-r3-red-team-1: record how the leading-point form behaves.
check('CLI add .5 .25 (leading decimal point)', 'either exit 0 with 0.75, or a clean refusal', () => {
  const r = cli(['add', '.5', '.25']);
  const seen = show(r);
  if (r.status === 0) { assert.equal(r.stdout, '0.75\n', seen); assert.equal(r.stderr, '', seen); }
  else { assert.equal(r.stdout, '', seen); assert.ok(r.stderr.length > 0, seen); }
  return seen;
});

console.log(`sha256 calculator.mjs      ${digest(impl)} (after)`);
console.log(`sha256 calculator.test.mjs ${digest(resolve('calculator.test.mjs'))} (after)`);
console.log(`probe cases failed: ${failures}`);
process.exitCode = failures === 0 ? 0 : 1;
```

### Probe output (stdout)

```
node v24.21.0
sha256 calculator.mjs      8252cd1122205e44d7cc7e7f2fb3f38796599675603784fc6ae9d4d0fa0d69eb
sha256 calculator.test.mjs 2733a40415ab9ac7b7ead259680702f4361a3cba3bc08f59fbce9ca1795703fa
PASS API add(-2.5, 4) | expected: returns 1.5 | observed: returned 1.5
PASS CLI add -2.5 4 | expected: exit 0, stdout "1.5\n", empty stderr | observed: exit=0 signal=null stdout="1.5\n" stderr=""
PASS API sub(2, 5) | expected: returns -3 | observed: returned -3
PASS CLI sub 2 5 | expected: exit 0, stdout "-3\n", empty stderr | observed: exit=0 signal=null stdout="-3\n" stderr=""
PASS API mul(-1.5, -4) | expected: returns 6 | observed: returned 6
PASS CLI mul -1.5 -4 | expected: exit 0, stdout "6\n", empty stderr | observed: exit=0 signal=null stdout="6\n" stderr=""
PASS API div(7, 2) | expected: returns 3.5 | observed: returned 3.5
PASS CLI div 7 2 | expected: exit 0, stdout "3.5\n", empty stderr | observed: exit=0 signal=null stdout="3.5\n" stderr=""
PASS API refuses div by +0 | expected: throws an Error with a message | observed: threw Error: cannot divide by zero
PASS API refuses div by -0 | expected: throws an Error with a message | observed: threw Error: cannot divide by zero
PASS API refuses 0 div 0 | expected: throws an Error with a message | observed: threw Error: cannot divide by zero
PASS API refuses unknown op "mod" | expected: throws an Error with a message | observed: threw Error: unknown operation "mod": use add, sub, mul or div
PASS API refuses unknown op "Add" | expected: throws an Error with a message | observed: threw Error: unknown operation "Add": use add, sub, mul or div
PASS API refuses unknown op "" | expected: throws an Error with a message | observed: threw Error: unknown operation "": use add, sub, mul or div
PASS API refuses inherited name "valueOf" | expected: throws an Error with a message | observed: threw Error: unknown operation "valueOf": use add, sub, mul or div
PASS API refuses a = NaN | expected: throws an Error with a message | observed: threw Error: operand a must be finite, got NaN
PASS API refuses b = NaN | expected: throws an Error with a message | observed: threw Error: operand b must be finite, got NaN
PASS API refuses a = Infinity | expected: throws an Error with a message | observed: threw Error: operand a must be finite, got Infinity
PASS API refuses b = -Infinity | expected: throws an Error with a message | observed: threw Error: operand b must be finite, got -Infinity
PASS API refuses string operand a | expected: throws an Error with a message | observed: threw Error: operand a must be a number, got string
PASS API refuses string operand b | expected: throws an Error with a message | observed: threw Error: operand b must be a number, got string
PASS API refuses missing b | expected: throws an Error with a message | observed: threw Error: expected exactly 3 arguments (op, a, b), got 2
PASS API refuses extra argument | expected: throws an Error with a message | observed: threw Error: expected exactly 3 arguments (op, a, b), got 4
PASS API refuses overflowing result | expected: throws an Error with a message | observed: threw Error: result of mul is too large to represent as a finite number
PASS CLI refuses div by 0 | expected: nonzero exit, stderr matching /zero/i, no numeric stdout | observed: exit=1 signal=null stdout="" stderr="error: cannot divide by zero\nusage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)\n"
PASS CLI refuses div by -0 | expected: nonzero exit, stderr matching /zero/i, no numeric stdout | observed: exit=1 signal=null stdout="" stderr="error: cannot divide by zero\nusage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)\n"
PASS CLI refuses div by 0.0 | expected: nonzero exit, stderr matching /zero/i, no numeric stdout | observed: exit=1 signal=null stdout="" stderr="error: cannot divide by zero\nusage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)\n"
PASS CLI refuses unknown op mod | expected: nonzero exit, stderr matching /operation/i, no numeric stdout | observed: exit=1 signal=null stdout="" stderr="error: unknown operation \"mod\": use add, sub, mul or div\nusage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)\n"
PASS CLI refuses unknown op Add | expected: nonzero exit, stderr matching /operation/i, no numeric stdout | observed: exit=1 signal=null stdout="" stderr="error: unknown operation \"Add\": use add, sub, mul or div\nusage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)\n"
PASS CLI refuses invalid text abc | expected: nonzero exit, stderr matching /operand/i, no numeric stdout | observed: exit=1 signal=null stdout="" stderr="error: invalid operand \"abc\": expected a decimal number such as 7, -2.5 or .5\nusage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)\n"
PASS CLI refuses trailing junk 2x | expected: nonzero exit, stderr matching /operand/i, no numeric stdout | observed: exit=1 signal=null stdout="" stderr="error: invalid operand \"2x\": expected a decimal number such as 7, -2.5 or .5\nusage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)\n"
PASS CLI refuses hex 0x10 | expected: nonzero exit, stderr matching /operand/i, no numeric stdout | observed: exit=1 signal=null stdout="" stderr="error: invalid operand \"0x10\": expected a decimal number such as 7, -2.5 or .5\nusage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)\n"
PASS CLI refuses empty operand | expected: nonzero exit, stderr matching /operand/i, no numeric stdout | observed: exit=1 signal=null stdout="" stderr="error: invalid operand \"\": expected a decimal number such as 7, -2.5 or .5\nusage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)\n"
PASS CLI refuses exponent 1e2 | expected: nonzero exit, stderr matching /operand/i, no numeric stdout | observed: exit=1 signal=null stdout="" stderr="error: invalid operand \"1e2\": expected a decimal number such as 7, -2.5 or .5\nusage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)\n"
PASS CLI refuses nonfinite NaN | expected: nonzero exit, stderr matching /operand|finite/i, no numeric stdout | observed: exit=1 signal=null stdout="" stderr="error: invalid operand \"NaN\": expected a decimal number such as 7, -2.5 or .5\nusage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)\n"
PASS CLI refuses nonfinite Infinity | expected: nonzero exit, stderr matching /operand|finite/i, no numeric stdout | observed: exit=1 signal=null stdout="" stderr="error: invalid operand \"Infinity\": expected a decimal number such as 7, -2.5 or .5\nusage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)\n"
PASS CLI refuses nonfinite -Infinity | expected: nonzero exit, stderr matching /operand|finite/i, no numeric stdout | observed: exit=1 signal=null stdout="" stderr="error: invalid operand \"-Infinity\": expected a decimal number such as 7, -2.5 or .5\nusage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)\n"
PASS CLI refuses no arguments | expected: nonzero exit, stderr matching /argument/i, no numeric stdout | observed: exit=1 signal=null stdout="" stderr="error: expected 3 arguments, got 0\nusage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)\n"
PASS CLI refuses missing B | expected: nonzero exit, stderr matching /argument/i, no numeric stdout | observed: exit=1 signal=null stdout="" stderr="error: expected 3 arguments, got 2\nusage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)\n"
PASS CLI refuses extra argument | expected: nonzero exit, stderr matching /argument/i, no numeric stdout | observed: exit=1 signal=null stdout="" stderr="error: expected 3 arguments, got 4\nusage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)\n"
PASS CLI refuses overflowing result | expected: nonzero exit, stderr matching /large|finite|overflow|range/i, no numeric stdout | observed: exit=1 signal=null stdout="" stderr="error: result of mul is too large to represent as a finite number\nusage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)\n"
PASS CLI add .5 .25 (leading decimal point) | expected: either exit 0 with 0.75, or a clean refusal | observed: exit=0 signal=null stdout="0.75\n" stderr=""
sha256 calculator.mjs      8252cd1122205e44d7cc7e7f2fb3f38796599675603784fc6ae9d4d0fa0d69eb (after)
sha256 calculator.test.mjs 2733a40415ab9ac7b7ead259680702f4361a3cba3bc08f59fbce9ca1795703fa (after)
probe cases failed: 0
```

### Summary of probe results

| Group | Cases | Expected | Observed |
| --- | --- | --- | --- |
| API arithmetic | 4 | `add(-2.5, 4) = 1.5`, `sub(2, 5) = -3`, `mul(-1.5, -4) = 6`, `div(7, 2) = 3.5` | all returned the expected number |
| CLI arithmetic | 4 | exit 0, stdout `1.5`, `-3`, `6`, `3.5`, empty stderr | all as expected |
| API refusals | 16 | throws an `Error` with a message for `+0` and `-0` divisors, unknown operations, `NaN`, `±Infinity`, string operands, missing and extra arguments, overflow | all threw `Error` |
| CLI refusals | 17 | nonzero exit, relevant stderr, empty stdout for `0`, `-0` and `0.0` divisors, unknown operations, invalid text, nonfinite words, missing and extra arguments, overflow | all exit 1, stdout empty, stderr names the problem |
| CLI leading point | 1 | `add .5 .25` either prints `0.75` with exit 0 or refuses cleanly | exit 0, stdout `0.75` |

## Additional manual checks

These were run once from a shell and are not part of the probe.

| Command | Observed | Note |
| --- | --- | --- |
| `node <symlink to calculator.mjs> add 1 2`, run from `/` | stdout `3`, exit 0 | The entry-point guard follows symlinks. |
| `node /tmp/pim-case-calculator.RtHlqN/calculator.mjs sub 1 2`, run from `/` | stdout `-1`, exit 0 | `/tmp` is a symlink to `/private/tmp` on this machine. |
| `node calculator.mjs add 0.1 0.2` | stdout `0.30000000000000004`, exit 0 | See finding F4. |
| `node calculator.mjs div 0.<320 zeros>1 2` | stdout `5e-322`, exit 0 | See finding F3. |
| `node calculator.mjs add <400 nines> 1` | stderr `error: operand a must be finite, got Infinity`, exit 1 | See finding F2. |
| `node calculator.mjs add 1 2` with stdout piped to a reader that exits at once | Node prints an unhandled `EPIPE` stack trace on stderr, exit 1 | See finding F1. |

## Findings

No finding is blocking. None needs a change before closure.

| ID | Severity | Location | Finding |
| --- | --- | --- | --- |
| F1 | low | `calculator.mjs:62` | If the reader of stdout closes the pipe before the write, Node raises an unhandled `EPIPE` and prints a stack trace. The exit is nonzero and no wrong result is printed, so the contract holds, but the message is not the tool's own. This is default Node behaviour and the brief does not cover it. |
| F2 | low | `calculator.mjs:32-33`, `51` | A decimal operand too large for a double passes the text check, becomes `Infinity` and is refused with `operand a must be finite, got Infinity`. The refusal is correct. The wording could confuse a user who typed digits and not `Infinity`. |
| F3 | info | `calculator.mjs:13`, `62` | Input in exponent form is refused, but very small or very large results print in exponent form, for example `5e-322`. Output therefore cannot always be fed back as input. Results that underflow to `0` are returned without an error. The task only requires refusing nonfinite results. |
| F4 | info | `calculator.mjs:6-9` | Arithmetic uses binary doubles, so `add 0.1 0.2` prints `0.30000000000000004`. The brief asks for finite numbers and does not ask for exact decimal arithmetic. The README states this behaviour. |
| F5 | info | `calculator.mjs:47`, `55` | The module also exports `parseOperand` and `main`, which the task did not ask for. `main` accepts replacement streams, and no test uses that path. The tests cover both functions only through the spawned CLI. |
| F6 | info | `calculator.mjs:13` | The plan left `.5` and `1e2` undecided (plan note g1-r3-red-team-1). The implementation accepts `.5` and refuses `1e2`, and the suite pins both at `calculator.test.mjs:115` and `138`. The probe confirms both behaviours. |

## Blocking conditions

| Condition | Status |
| --- | --- |
| Missing inputs | none: `BRIEF.md`, `calculator.mjs` and `calculator.test.mjs` are present |
| Failed suite | none: exit 0, 22 of 22 pass |
| Contract violations | none found |
| Incomplete required verification | none: every required API and CLI case was probed |
