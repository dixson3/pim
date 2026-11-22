import test from 'node:test';
import assert from 'node:assert/strict';
import { calculate } from './calculator.mjs';

test('adds two numbers', () => assert.equal(calculate(6, 'add', 3), 9));
test('divides two numbers', () => assert.equal(calculate(6, 'divide', 3), 2));
test('rejects zero divisor', () => assert.throws(() => calculate(6, 'divide', 0), RangeError));
