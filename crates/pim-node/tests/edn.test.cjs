const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { Pim, PimStore } = require('../pim.node');

test('EDN operations use one lock per call', (t) => {
  const cwd = fs.mkdtempSync(path.join(os.tmpdir(), 'pim-node-edn-'));
  t.after(() => fs.rmSync(cwd, { recursive: true, force: true }));
  const uri = 'edn:work.edn';
  const writer = Pim.open(uri, 'work', { cwd, create: true, sidecarLog: true });
  const reader = Pim.open(uri, 'work', { cwd });
  const op = { verb: 'node create', args: { kind: 'task' } };
  const result = writer.batch([op, op]);
  assert.equal(result.count, 2);
  assert.deepEqual(result.results.map(r => r.index), [0, 1]);
  assert.throws(() => writer.batch([op, { verb: 'node create', args: { unknown: true } }]), /batch operation 1/);
  assert.equal(reader.nodeList().count, 2);
  assert.ok(fs.existsSync(path.join(cwd, 'work-log.edn')));
  assert.throws(() => reader.compress({ log: 'unknown' }), /invalid_args/);
  assert.equal(reader.lastError().code, 'invalid_args');
  assert.equal(reader.compress({ log: 'inline' }).sidecar_removed, true);
  const auto = Pim.open(uri, 'work', { cwd, sidecarLog: true, compressOnClose: true });
  auto.nodeCreate({ kind: 'task' });
  assert.equal(fs.existsSync(path.join(cwd, 'work-log.edn')), false);
  assert.equal(writer.compress().commands, 0);
  const raw = PimStore.open(reader.storeUri);
  raw.close();
  raw.close();
  assert.throws(() => raw.query(), /store is closed/);
  assert.equal(reader.nodeList().count, 3);
});

test('PimStore.apply refuses a malformed mutation envelope (#47)', () => {
  const store = PimStore.open(':memory:');
  const a = store.create('issue');
  const b = store.create('issue');
  const label = { op: 'label_add', label: 'x' };
  const cases = [
    [{ op: label, extra: 1 }, /\[invalid_args\].*mutation 1.*unknown key "extra"/],
    [{ by: 42, op: label }, /\[invalid_args\].*mutation 1.*"by"/],
    [{ target: 42, op: label }, /\[invalid_args\].*mutation 1.*"target"/],
    [{ target: 'zz', op: label }, /\[invalid_args\].*mutation 1.*"target"/],
  ];
  for (const [bad, re] of cases) {
    const before = store.query();
    assert.throws(() => store.apply([{ target: a, op: label }, bad]), re);
    assert.deepEqual(store.query(), before);
  }
  // Valid forms behave as before.
  const r = store.apply([
    { op: { op: 'create', kind: 'rule' } },
    { target: a, op: { op: 'label_add', label: 't' } },
    { target: a, by: 'alice', op: { op: 'label_add', label: 'b' } },
    { target: null, by: null, op: { op: 'create', kind: 'rule' } },
    { target: a, op: { op: 'edge_add', to: b, type: 'blocks' } },
    { target: a, op: { op: 'ref_add', kind: 'url', target: 'https://example.com' } },
  ]);
  assert.equal(r.created.length, 2);
  const node = store.get(a);
  assert.deepEqual(node.labels, ['b', 't']);
  assert.equal(node.edges_out[0].to, b);
  assert.equal(node.refs[0].target, 'https://example.com');
  store.close();
});

test('a batch whose last mutation is malformed writes nothing to an edn: store', (t) => {
  const cwd = fs.mkdtempSync(path.join(os.tmpdir(), 'pim-node-env-'));
  t.after(() => fs.rmSync(cwd, { recursive: true, force: true }));
  const file = path.join(cwd, 's.edn');
  const store = PimStore.open(`edn:${file}`);
  const a = store.create('issue');
  const bytes = fs.readFileSync(file);
  assert.throws(
    () => store.apply([
      { op: { op: 'create', kind: 'issue' } },
      { target: a, op: { op: 'label_add', label: 'y' }, extra: true },
    ]),
    /\[invalid_args\].*mutation 1/,
  );
  store.close();
  assert.deepEqual(fs.readFileSync(file), bytes);
});
