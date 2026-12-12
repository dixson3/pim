import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

import { calculate } from './calculator.mjs';

const CLI = fileURLToPath(new URL('./calculator.mjs', import.meta.url));
const README = fileURLToPath(new URL('./README.md', import.meta.url));

function run(...args) {
  const { status, stdout, stderr } = spawnSync(process.execPath, [CLI, ...args], { encoding: 'utf8' });
  return { status, stdout, stderr };
}

function assertRefused(args, pattern) {
  const { status, stdout, stderr } = run(...args);
  const label = `node calculator.mjs ${args.map((arg) => JSON.stringify(arg)).join(' ')}`;
  assert.notEqual(status, 0, `${label} must exit nonzero`);
  assert.equal(typeof status, 'number', `${label} must exit, not die on a signal`);
  assert.equal(stdout, '', `${label} must print nothing on stdout`);
  assert.match(stderr, pattern, `${label} must explain the refusal on stderr`);
}

const HUGE = '9'.repeat(308); // finite on its own, about 1e308
const TOO_HUGE = '9'.repeat(400); // parses to Infinity

// ---------------------------------------------------------------- calculate()

test('calculate: the four operations', () => {
  assert.equal(calculate('add', 2, 3), 5);
  assert.equal(calculate('sub', 2, 3), -1);
  assert.equal(calculate('mul', 4, 3), 12);
  assert.equal(calculate('div', 9, 3), 3);
});

test('calculate: signed decimals', () => {
  assert.equal(calculate('add', -1.5, 0.25), -1.25);
  assert.equal(calculate('sub', -1.5, -2.75), 1.25);
  assert.equal(calculate('mul', -2.5, 4), -10);
  assert.equal(calculate('mul', -2.5, -0.5), 1.25);
  assert.equal(calculate('div', 7.5, -2.5), -3);
  assert.equal(calculate('div', 1, 4), 0.25);
  assert.equal(calculate('div', 0, 5), 0);
});

test('calculate: throws for zero and negative-zero divisors', () => {
  assert.throws(() => calculate('div', 1, 0), { name: 'Error', message: /divide by zero/ });
  assert.throws(() => calculate('div', 1, -0), { name: 'Error', message: /divide by zero/ });
  assert.throws(() => calculate('div', 0, 0), { name: 'Error', message: /divide by zero/ });
});

test('calculate: throws for unknown operations', () => {
  for (const op of ['pow', 'ADD', '+', '', 'toString', 'constructor', '__proto__', undefined, null, 1]) {
    assert.throws(() => calculate(op, 1, 2), { name: 'Error', message: /unknown operation/ }, `op ${String(op)}`);
  }
});

test('calculate: throws for missing arguments', () => {
  assert.throws(() => calculate(), { name: 'Error', message: /3 arguments/ });
  assert.throws(() => calculate('add'), { name: 'Error', message: /3 arguments/ });
  assert.throws(() => calculate('add', 1), { name: 'Error', message: /3 arguments/ });
  assert.throws(() => calculate('add', 1, undefined), { name: 'Error', message: /must be a number/ });
  assert.throws(() => calculate('add', undefined, 1), { name: 'Error', message: /must be a number/ });
});

test('calculate: throws for extra arguments', () => {
  assert.throws(() => calculate('add', 1, 2, 3), { name: 'Error', message: /3 arguments/ });
  assert.throws(() => calculate('add', 1, 2, undefined), { name: 'Error', message: /3 arguments/ });
});

test('calculate: throws for strings and other nonnumeric operands', () => {
  assert.throws(() => calculate('add', '1', 2), { name: 'Error', message: /operand a must be a number/ });
  assert.throws(() => calculate('add', 1, '2'), { name: 'Error', message: /operand b must be a number/ });
  assert.throws(() => calculate('add', '1', '2'), { name: 'Error', message: /must be a number/ });
  for (const bad of [null, true, 1n, [], {}, new Number(1)]) {
    assert.throws(() => calculate('add', bad, 1), { name: 'Error', message: /must be a number/ });
    assert.throws(() => calculate('add', 1, bad), { name: 'Error', message: /must be a number/ });
  }
});

test('calculate: throws for NaN', () => {
  assert.throws(() => calculate('add', NaN, 1), { name: 'Error', message: /finite/ });
  assert.throws(() => calculate('add', 1, NaN), { name: 'Error', message: /finite/ });
});

test('calculate: throws for Infinity', () => {
  assert.throws(() => calculate('add', Infinity, 1), { name: 'Error', message: /finite/ });
  assert.throws(() => calculate('sub', 1, -Infinity), { name: 'Error', message: /finite/ });
  assert.throws(() => calculate('div', 1, Infinity), { name: 'Error', message: /finite/ });
});

test('calculate: throws when the result overflows', () => {
  const max = Number.MAX_VALUE;
  assert.throws(() => calculate('add', max, max), { name: 'Error', message: /too large/ });
  assert.throws(() => calculate('sub', -max, max), { name: 'Error', message: /too large/ });
  assert.throws(() => calculate('mul', max, 2), { name: 'Error', message: /too large/ });
  assert.throws(() => calculate('div', max, 0.5), { name: 'Error', message: /too large/ });
});

// ------------------------------------------------------------------------ CLI

test('CLI: the four operations exit 0 with the result on stdout', () => {
  assert.deepEqual(run('add', '2', '3'), { status: 0, stdout: '5\n', stderr: '' });
  assert.deepEqual(run('sub', '2', '3'), { status: 0, stdout: '-1\n', stderr: '' });
  assert.deepEqual(run('mul', '4', '3'), { status: 0, stdout: '12\n', stderr: '' });
  assert.deepEqual(run('div', '9', '3'), { status: 0, stdout: '3\n', stderr: '' });
});

test('CLI: signed decimal operands', () => {
  assert.deepEqual(run('add', '-1.5', '+0.25'), { status: 0, stdout: '-1.25\n', stderr: '' });
  assert.deepEqual(run('mul', '-2.5', '-0.5'), { status: 0, stdout: '1.25\n', stderr: '' });
  assert.deepEqual(run('div', '7.5', '-2.5'), { status: 0, stdout: '-3\n', stderr: '' });
  assert.deepEqual(run('add', '.5', '-.25'), { status: 0, stdout: '0.25\n', stderr: '' });
  assert.deepEqual(run('mul', '0', '-1'), { status: 0, stdout: '0\n', stderr: '' });
});

test('CLI: refuses zero divisors', () => {
  for (const zero of ['0', '-0', '+0', '0.0', '-0.000', '.0']) {
    assertRefused(['div', '1', zero], /divide by zero/);
  }
});

test('CLI: refuses unknown operations', () => {
  for (const op of ['pow', 'ADD', '+', '', 'toString', '__proto__']) {
    assertRefused([op, '1', '2'], /unknown operation/);
  }
});

test('CLI: refuses an empty operand', () => {
  assertRefused(['add', '', '2'], /invalid operand ""/);
  assertRefused(['add', '1', ''], /invalid operand ""/);
  assertRefused(['add', ' ', '2'], /invalid operand/);
});

test('CLI: refuses nondecimal text', () => {
  for (const bad of ['0x10', '0b11', '0o7', 'abc', 'NaN', 'Infinity', '-Infinity', '1e2', '1E2', '1,5', '1_000', '--1', '+-1', '-', '.', '1.', '1.2.3']) {
    assertRefused(['add', bad, '2'], /invalid operand/);
    assertRefused(['add', '1', bad], /invalid operand/);
  }
});

test('CLI: refuses trailing or leading junk', () => {
  for (const bad of ['2x', '2 ', ' 2', '2\n', '2.5kg', '3-', '2 3']) {
    assertRefused(['add', bad, '1'], /invalid operand/);
    assertRefused(['add', '1', bad], /invalid operand/);
  }
});

test('CLI: refuses too few arguments', () => {
  assertRefused([], /expected 3 arguments, got 0/);
  assertRefused(['add'], /expected 3 arguments, got 1/);
  assertRefused(['add', '1'], /expected 3 arguments, got 2/);
});

test('CLI: refuses extra arguments', () => {
  assertRefused(['add', '1', '2', '3'], /expected 3 arguments, got 4/);
  assertRefused(['add', '1', '2', ''], /expected 3 arguments, got 4/);
});

test('CLI: refuses overflow', () => {
  assertRefused(['mul', HUGE, '10'], /too large/);
  assertRefused(['add', HUGE, HUGE], /too large/);
  assertRefused(['div', HUGE, '0.1'], /too large/);
  assertRefused(['add', TOO_HUGE, '1'], /finite/);
  assertRefused(['add', '1', `-${TOO_HUGE}`], /finite/);
});

test('CLI: errors include a usage line', () => {
  assert.match(run('div', '1', '0').stderr, /^error: cannot divide by zero\nusage: node calculator\.mjs OP A B/);
});

// --------------------------------------------------------------------- README

test('README: the documented success and refusal match real behaviour', () => {
  const readme = readFileSync(README, 'utf8');

  const success = run('div', '-7.5', '2.5');
  assert.deepEqual(success, { status: 0, stdout: '-3\n', stderr: '' });
  assert.ok(readme.includes('$ node calculator.mjs div -7.5 2.5\n-3\n$ echo $?\n0\n'), 'README shows the success example');

  const refusal = run('div', '1', '0');
  assert.equal(refusal.status, 1);
  assert.equal(refusal.stdout, '');
  assert.ok(
    readme.includes(`$ node calculator.mjs div 1 0\n${refusal.stderr}$ echo $?\n1\n`),
    'README shows the refusal example with the exact stderr text',
  );
});
