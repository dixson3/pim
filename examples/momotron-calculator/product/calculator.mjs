#!/usr/bin/env node
import { realpathSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const OPERATIONS = {
  add: (a, b) => a + b,
  sub: (a, b) => a - b,
  mul: (a, b) => a * b,
  div: (a, b) => a / b,
};

// Plain signed decimals only: 7, -2.5, +0.25, .5 — no exponents, hex, or trailing dot.
const DECIMAL = /^[+-]?(?:\d+(?:\.\d+)?|\.\d+)$/;

const USAGE = 'usage: node calculator.mjs OP A B   (OP is add, sub, mul or div; A and B are decimals such as 7, -2.5 or .5)';

/**
 * Apply one arithmetic operation to two finite numbers.
 * Throws an Error for any request it cannot answer with a finite number.
 */
export function calculate(op, a, b) {
  if (arguments.length !== 3) {
    throw new Error(`expected exactly 3 arguments (op, a, b), got ${arguments.length}`);
  }
  if (typeof op !== 'string' || !Object.hasOwn(OPERATIONS, op)) {
    throw new Error(`unknown operation ${JSON.stringify(op) ?? String(op)}: use add, sub, mul or div`);
  }
  for (const [name, value] of [['a', a], ['b', b]]) {
    if (typeof value !== 'number') {
      throw new Error(`operand ${name} must be a number, got ${typeof value}`);
    }
    if (!Number.isFinite(value)) {
      throw new Error(`operand ${name} must be finite, got ${value}`);
    }
  }
  if (op === 'div' && b === 0) {
    throw new Error('cannot divide by zero');
  }
  const result = OPERATIONS[op](a, b);
  if (!Number.isFinite(result)) {
    throw new Error(`result of ${op} is too large to represent as a finite number`);
  }
  return result;
}

/** Convert one CLI operand to a number, refusing anything but a plain signed decimal. */
export function parseOperand(text) {
  if (typeof text !== 'string' || !DECIMAL.test(text)) {
    throw new Error(`invalid operand ${JSON.stringify(text)}: expected a decimal number such as 7, -2.5 or .5`);
  }
  return Number(text);
}

/** Run the CLI for the given arguments and return the process exit code. */
export function main(argv, stdout = process.stdout, stderr = process.stderr) {
  try {
    if (argv.length !== 3) {
      throw new Error(`expected 3 arguments, got ${argv.length}`);
    }
    const [op, a, b] = argv;
    const result = calculate(op, parseOperand(a), parseOperand(b));
    stdout.write(`${Object.is(result, -0) ? 0 : result}\n`);
    return 0;
  } catch (error) {
    stderr.write(`error: ${error.message}\n${USAGE}\n`);
    return 1;
  }
}

function isEntryPoint() {
  if (!process.argv[1]) return false;
  try {
    return realpathSync(process.argv[1]) === realpathSync(fileURLToPath(import.meta.url));
  } catch {
    return false;
  }
}

if (isEntryPoint()) {
  process.exitCode = main(process.argv.slice(2));
}
