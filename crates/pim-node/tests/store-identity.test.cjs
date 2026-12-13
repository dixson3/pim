// `Pim.storeIdentity()` on `edn:`, `offline:` and `ladybug-memory:` stores.
// A debug napi build has no bundled owner, so the `ladybug:` case runs in
// Rust (crates/pim-node/tests/ladybug_bindings.rs) and Python.
//
// Author: James Dixson (dixson3). License: MIT.
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const pim = require('../pim.node');
const { Pim } = pim;

function tempDir(t) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'pim-node-identity-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  return dir;
}

const task = (p, title) => p.nodeCreate({ kind: 'task', 'prop-str': [`title=${title}`] });

test('edn identity matches the cursor, the file header, the export and a fork', (t) => {
  const cwd = tempDir(t);
  const p = Pim.open('edn:work.edn', 'work', { cwd, create: true, actor: 'tester' });
  p.init(cwd, 'issue');
  task(p, 'one');

  const id = p.storeIdentity();
  const { cursor } = p.readSession();
  assert.equal(id.backend, 'edn');
  assert.deepEqual({ store_id: id.store_id, head: id.head, seq: id.seq }, cursor);
  assert.equal(typeof id.head, 'string');
  const header = fs.readFileSync(path.join(cwd, 'work.edn'), 'utf8').split('\n')[0];
  assert.equal(id.store_id, /:id "([^"]+)"/.exec(header)[1]);
  assert.ok(id.journal_id && id.journal_id !== id.store_id);
  assert.equal(p.lastCommand(), null);

  task(p, 'two');
  const after = p.storeIdentity();
  assert.equal(after.store_id, id.store_id);
  assert.equal(after.journal_id, id.journal_id);
  assert.notEqual(after.head, id.head);
  assert.equal(after.seq, id.seq + 1);

  const exported = pim.graphExport('file:out.edn', { store: 'edn:work.edn', cwd });
  assert.equal(exported.head, after.head);
  assert.equal(exported.journal_id, after.journal_id);
  pim.graphFork('file:out.edn', { store: 'edn:forked.edn', cwd });
  assert.notEqual(Pim.open('edn:forked.edn', 'work', { cwd }).storeIdentity().store_id, after.store_id);

  const offline = Pim.open('offline:work.edn', 'work', { cwd }).storeIdentity();
  assert.deepEqual(offline, { ...after, backend: 'offline' });
});

test('ladybug-memory identity matches the receipt of the last committing call', (t) => {
  const cwd = tempDir(t);
  const p = Pim.open('ladybug-memory:', 'work', { cwd, create: true, actor: 'tester' });
  p.init(cwd, 'issue');
  task(p, 'one');
  const receipt = p.lastCommand();
  assert.ok(receipt);
  const id = p.storeIdentity();
  assert.equal(p.lastCommand(), null, 'a read clears the receipt');
  assert.equal(id.backend, 'ladybug-memory');
  assert.equal(id.journal_id, receipt.journal_id);
  assert.deepEqual(id.head, receipt.head);
  assert.equal(id.seq, id.head.sequence);
  assert.ok(id.store_id && id.store_id !== id.journal_id);
});

test('a call refused before it reaches the handle clears the receipt', (t) => {
  const cwd = tempDir(t);
  const p = Pim.open('ladybug-memory:', 'work', { cwd, create: true, actor: 'tester' });
  p.init(cwd, 'issue');
  task(p, 'one');
  assert.ok(p.lastCommand());
  assert.throws(() => p.run('create', { title: 1 }), /\[invalid_args\]/);
  assert.equal(p.lastCommand(), null, 'an argument coercion failure');
  task(p, 'two');
  assert.ok(p.lastCommand());
  assert.throws(() => p.cancelRun('r', { nope: 'x' }), /\[invalid_args\]/);
  assert.equal(p.lastCommand(), null, 'a helper-options refusal');
});

test('appList, namespaceList and status ignore extra arguments', (t) => {
  const cwd = tempDir(t);
  const p = Pim.open('edn:work.edn', 'work', { cwd, create: true, actor: 'tester' });
  p.init(cwd, 'issue');
  assert.deepEqual(p.appList('extra'), p.appList());
  assert.deepEqual(p.namespaceList('extra', 1), p.namespaceList());
  assert.deepEqual(require('../pim.node').status('extra'), require('../pim.node').status());
});
