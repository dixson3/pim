// Live-handle methods Node shares with Python's `Pim`: `verb`, `namespace`,
// `graphMount`, `graphMounts`, the module's `resultDigest`, the strict
// options object of the process helpers and `lastError` for argument errors.
//
// Author: James Dixson (dixson3). License: MIT.
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { Pim, resultDigest } = require('../pim.node');

const ROOT = path.resolve(__dirname, '../../..');
const ROUNDS = path.join(ROOT, 'docs/tutorial/review-rounds.edn');

function tempDir(t) {
  const cwd = fs.mkdtempSync(path.join(os.tmpdir(), 'pim-node-surface-'));
  t.after(() => fs.rmSync(cwd, { recursive: true, force: true }));
  return cwd;
}

test('namespace is the namespace the handle was opened on', (t) => {
  const cwd = tempDir(t);
  assert.equal(Pim.open('edn:work.edn', 'work', { cwd, create: true }).namespace, 'work');
  assert.equal(Pim.open('edn:work.edn', undefined, { cwd }).namespace, null);
});

test('verb runs a generic verb and refuses an unknown verb name', (t) => {
  const cwd = tempDir(t);
  const p = Pim.open('edn:work.edn', 'work', { cwd, create: true });
  const created = p.verb('node_create', { kind: 'task', 'prop-str': ['title=t'] });
  assert.equal(p.verb('node_show', { id: created.node.id }).node.props.title, 't');
  assert.equal(p.verb('node_list').count, p.nodeList().count);
  assert.throws(() => p.verb('no_such_verb', {}), /\[invalid_args\]/);
  assert.equal(p.lastError().code, 'invalid_args');
  assert.equal(p.lastError().exitCode, 2);
});

test('graphMount mounts a definition and graphMounts lists it live', (t) => {
  const cwd = tempDir(t);
  fs.copyFileSync(ROUNDS, path.join(cwd, 'rounds.edn'));
  const p = Pim.open('edn:store.edn', 'reviews', { cwd, create: true, actor: 'w' });
  const m = p.graphMount({ file: 'rounds.edn', as: 'rv' });
  assert.equal(m.status, 'mounted');
  assert.equal(m.name, 'rv');
  assert.equal(p.graphMount({ file: 'rounds.edn', as: 'rv' }).status, 'existing');
  const mounts = p.graphMounts();
  assert.deepEqual(mounts, p.verb('graph_mounts'));
  const names = JSON.stringify(mounts);
  assert.ok(names.includes('"rv"') && names.includes(m.sha256), names);
  assert.deepEqual(p.graphMounts({ in: 'reviews' }), mounts);
});

test('resultDigest is the digest pim records', () => {
  const a = resultDigest('complete', { verdict: 'accept' });
  assert.match(a, /^[0-9a-f]{64}$/);
  assert.equal(resultDigest('complete', { verdict: 'accept' }, null, null), a);
  assert.notEqual(resultDigest('complete', { verdict: 'revise' }), a);
  assert.notEqual(resultDigest('fail', null, null, 'late'), resultDigest('fail'));
  assert.throws(() => resultDigest('complete', ['x']), /\[invalid_args\]/);
});

test('process helpers refuse an unknown or mistyped option key', (t) => {
  const cwd = tempDir(t);
  const p = Pim.open('edn:store.edn', 'reviews', { cwd, create: true });
  // Python spelling instead of the camelCase key.
  assert.throws(
    () => p.invoke('rv#round', { owner: 'o', hook: 'review', expect_attempt: 2 }),
    /\[invalid_args\] .*unknown option 'expect_attempt'/,
  );
  assert.equal(p.lastError().code, 'invalid_args');
  assert.throws(() => p.cancelRun('r', { reson: 'typo' }), /unknown option 'reson'/);
  assert.throws(() => p.rounds('o', {}), /missing required option 'hook'/);
  assert.throws(() => p.invoke('rv#round', { owner: 'o', hook: 'h', generation: 1.5 }), /must be an integer/);
  assert.throws(() => p.invoke('rv#round', { owner: 'o', hook: 'h', params: 'x' }), /must be an object/);
});

test('a refused run argument sets lastError, and a success clears it', (t) => {
  const cwd = tempDir(t);
  const p = Pim.open('edn:store.edn', 'work', { cwd, create: true });
  p.nodeList();
  assert.equal(p.lastError(), null);
  assert.throws(() => p.run('create', { n: 1 }), /\[invalid_args\]/);
  const err = p.lastError();
  assert.equal(err.code, 'invalid_args');
  assert.match(err.message, /must be a string or a boolean/);
  assert.throws(() => p.builtin('readiness', { n: 1 }), /\[invalid_args\]/);
  assert.equal(p.lastError().code, 'invalid_args');
  p.nodeList();
  assert.equal(p.lastError(), null);
});
