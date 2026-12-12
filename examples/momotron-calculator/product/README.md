# Calculator

This calculator returns one arithmetic result or explains why it refused the request. It needs Node.js and nothing else. It was written and tested on Node 24.

## Use it from a terminal

```
node calculator.mjs OP A B
```

Choose `add` to add A and B, `sub` to subtract B from A, `mul` to multiply A by B, or `div` to divide A by B. For inputs 6 and 3, those operations return 9, 3, 18 and 2 respectively. `A` and `B` are plain decimal numbers with an optional sign.

A successful request prints the result on stdout and exits with status 0. In a POSIX shell, `echo $?` displays the preceding command’s exit status.

```console
$ node calculator.mjs div -7.5 2.5
-3
$ echo $?
0
```

A refused request prints nothing on stdout. In a terminal you see an `error:` line followed by usage instructions, both on stderr. The command exits with status 1.

```console
$ node calculator.mjs div 1 0
error: cannot divide by zero
usage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)
$ echo $?
1
```

### Operands

| Form | Examples | Outcome |
| --- | --- | --- |
| Integer or decimal, optional sign | `7`, `-2.5`, `+0.25` | accepted |
| Leading decimal point | `.5`, `-.25` | accepted |
| Exponent notation | `1e2` | refused |
| Other bases | `0x10` | refused |
| Trailing junk or trailing point | `2x`, `1.` | refused |
| Empty or whitespace | `""`, `" 2"` | refused |
| Words | `NaN`, `Infinity` | refused |

The calculator reads `-2.5` as a number.

### Refusals

The calculator refuses each of the following with exit status 1:

- a zero divisor, including `-0` and `0.0`
- an operation other than `add`, `sub`, `mul` or `div`
- an operand that is not a plain decimal
- fewer or more than three arguments
- an operand or a result too large for a finite JavaScript number

Results are JavaScript double-precision numbers, so `node calculator.mjs add 0.1 0.2` prints `0.30000000000000004`.

## Use it from JavaScript

```js
import { calculate } from './calculator.mjs';

calculate('mul', -2.5, 4); // -10
calculate('div', 1, 0);    // throws Error: cannot divide by zero
```

`calculate(op, a, b)` takes exactly three arguments and returns a finite number. `a` and `b` must be finite values of type `number`. Strings are not converted. It throws an `Error` for an unknown operation name, the wrong argument count, a nonnumeric or nonfinite operand, a zero divisor, or a nonfinite result. The CLI parses its operands and then calls this same function.

## Check it yourself

Run the tests from this directory:

```console
$ node --test calculator.test.mjs
```

The suite calls `calculate` directly, runs the CLI as a child process and checks that both examples above match the real output character for character. It passes when the summary reports `fail 0`.

If you have `shasum` installed, you can also record the hashes alongside the test output. The calculator and its tests do not need this utility.

```console
$ shasum -a 256 calculator.mjs calculator.test.mjs README.md
```
