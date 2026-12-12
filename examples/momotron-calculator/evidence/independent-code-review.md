# Independent calculator code review

**External verification outside the Momotron run. Verdict: FAIL on one API refusal.** All 22 supplied tests passed. The CLI passed all 15 independent probes. The plan requires `calculate` to throw an `Error` for an unknown operation. One direct API probe caught a string.

## Finding and reproduction

`calculator.mjs:26` calls `JSON.stringify(op)` while constructing the unknown-operation error. For an object with a `toJSON` method, this calls that method before the calculator creates its `Error`. Reproduce from `/tmp/pim-case-calculator.RtHlqN` with Node v24.21.0:

```sh
node --input-type=module <<'NODE'
import { calculate } from './calculator.mjs';
try {
  calculate({ toJSON() { throw 'sentinel'; } }, 1, 2);
} catch (e) {
  console.log(typeof e, e instanceof Error, e);
}
NODE
```

Observed `string false sentinel`. The expected `e instanceof Error` is `true`. A related probe with `calculate(7n, 1, 2)` threw a `TypeError` with the message `Do not know how to serialize a BigInt`. A generic diagnostic for non-string operations would avoid invoking caller code. The existing unknown-operation tests cover ordinary invalid values and inherited property names.

## Commands and observations

Ran `node --test calculator.test.mjs` from the candidate directory. Exit 0, 22 passed, 0 failed or skipped. The suite also checked the README transcripts.

Ran two independent `node --input-type=module` probe batches with `node:assert/strict`. One imported `calculate` directly. The other used `spawnSync(process.execPath, ['calculator.mjs', ...args])` for each case and checked exit status and both streams.

| Interface | Cases | Observed |
| --- | --- | --- |
| API success | `add(-.75, 2)`, `sub(.5, 2)`, `mul(-3, -.25)`, `div(-9, 4)` | Exact numbers `1.25`, `-1.5`, `.75`, `-2.25` |
| API refusal | Divide by `0` and `-0`, unknown `valueOf`, boolean or string operand, `NaN`, `-Infinity`, missing or extra operand, `Number.MAX_VALUE / .25` | All 10 threw an `Error` with a reason matching the case. The two additional operation-type probes are recorded above. |
| CLI success | `add -.75 +02`, `sub +.5 02`, `mul -3 -.25`, `div -9 4` | Exit 0, exact stdout `1.25`, `-1.5`, `0.75`, `-2.25` respectively, each followed by one newline. Empty stderr. |
| CLI refusal | Divisors `+0.00` and `-.000`, unknown `valueOf`, empty operand, `0xFF`, trailing tab, `+1e3`, missing or extra operand, 310 nines as input, decimal `10^308` multiplied by `9` | All 11 exited 1 with empty stdout and the corresponding reason on stderr. The overflow input was `1` followed by 308 zeroes. |

## Reviewed file SHA-256

`shasum -a 256` returned the same four digests before and after execution. Paths are relative to `/tmp/pim-case-calculator.RtHlqN`.

| File | SHA-256 |
| --- | --- |
| `BRIEF.md` | `3071bbd036aa03ffedcef6f6bd48ae04d10d18a12cbec76b6217bb6dbe07b17d` |
| `.momotron/plans/calculator/plan.edn` | `a34634746c89db8f95b8cd13392ff351f3aa185a72dca5a5a8ca302a00a18d10` |
| `calculator.mjs` | `8252cd1122205e44d7cc7e7f2fb3f38796599675603784fc6ae9d4d0fa0d69eb` |
| `calculator.test.mjs` | `2733a40415ab9ac7b7ead259680702f4361a3cba3bc08f59fbce9ca1795703fa` |

Scope was the four named files, supplied tests and independent probes on Node v24.21.0. README evidence is limited to the supplied transcript test. The worker report was excluded. The observer wrote only this external review and took no Momotron run action.
