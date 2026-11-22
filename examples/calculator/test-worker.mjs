import { run } from 'node:test';
import { existsSync } from 'node:fs';

// The process worker uses real runner events. Skipped, todo and missing tests
// never enter `passed`, even when the test binary itself would exit zero.
const required = ['adds two numbers', 'divides two numbers', 'rejects zero divisor'];
const file = 'calculator.test.mjs';
const passed = [];
const failed = [];
if (existsSync(file)) {
  for await (const { type, data } of run({ files: [file] })) {
    if (type === 'test:fail') failed.push(data.name);
    if (type === 'test:pass' && !data.skip && !data.todo) passed.push(data.name);
  }
}
const missing = required.filter(name => !passed.includes(name));
console.log(JSON.stringify({ passed, failed, missing }));
process.exitCode = missing.length || failed.length ? 1 : 0;
