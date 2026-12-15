// Issue #74: the lock wait of an `edn:` store. `lockTimeoutMs` on the
// handle, `opts.lockTimeoutMs` on one call, `'lock-timeout-ms'` on the module
// functions, and the `db_busy` details `{waited_ms, lock_timeout_ms}`.
// The lock holder is a low-level `PimStore` on the same store: it holds the
// store's exclusive lock until `close()`.
//
// Copyright (c) 2026 James Dixson (dixson3). MIT License.
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { Pim, PimStore, graphExport } = require('../pim.node');

delete process.env.PIM_EDN_LOCK_TIMEOUT_MS;

function store(t) {
  const cwd = fs.mkdtempSync(path.join(os.tmpdir(), 'pim-node-lock-'));
  t.after(() => fs.rmSync(cwd, { recursive: true, force: true }));
  const uri = `edn:${path.join(cwd, 'work.edn')}`;
  const setup = Pim.open(uri, 'iss', { cwd, create: true });
  setup.init(cwd, 'issue');
  return { cwd, uri };
}

// Run `fn`, which must throw a lock-wait `db_busy`; its time and details.
function busy(p, fn) {
  const start = Date.now();
  assert.throws(fn, /\[db_busy\]/);
  const elapsed = Date.now() - start;
  const e = p.lastError();
  assert.equal(e.code, 'db_busy');
  assert.equal(e.exitCode, 5);
  assert.deepEqual(Object.keys(e.details).sort(), ['lock_timeout_ms', 'waited_ms']);
  assert.match(e.message, new RegExp(`waited ${e.details.waited_ms} ms`));
  return { elapsed, ...e.details };
}

test('the handle option and a per-call bound end in db_busy with the wait', (t) => {
  const { cwd, uri } = store(t);
  const bounded = Pim.open(uri, 'iss', { cwd, lockTimeoutMs: 200 });
  const plain = Pim.open(uri, 'iss', { cwd });
  const holder = PimStore.open(uri);
  try {
    for (const call of [
      () => bounded.verb('node_list'),
      () => bounded.run('create', { title: 't' }),
    ]) {
      const b = busy(bounded, call);
      assert.equal(b.lock_timeout_ms, 200);
      assert.ok(b.waited_ms >= 200, `${b.waited_ms}`);
      assert.ok(b.elapsed >= 200 && b.elapsed < 2000, `${b.elapsed}`);
    }
    for (const call of [
      () => plain.verb('node_list', {}, { lockTimeoutMs: 200 }),
      () => plain.run('create', { title: 't' }, undefined, { lockTimeoutMs: 200 }),
      () => plain.builtin('readiness', {}, { lockTimeoutMs: 200 }),
      () => plain.readSession({ lockTimeoutMs: 200 }),
    ]) {
      const b = busy(plain, call);
      assert.equal(b.lock_timeout_ms, 200);
      assert.ok(b.waited_ms >= 200, `${b.waited_ms}`);
      assert.ok(b.elapsed >= 200 && b.elapsed < 2000, `${b.elapsed}`);
    }
    // A per-call 0 fails at once, also over the handle's 200.
    for (const p of [plain, bounded]) {
      const b = busy(p, () => p.verb('node_list', {}, { lockTimeoutMs: 0 }));
      assert.equal(b.lock_timeout_ms, 0);
      assert.ok(b.elapsed < 150, `${b.elapsed}`);
    }
    // The module functions take the wait by its flag name.
    const opts = { store: uri, namespace: 'iss', cwd, 'lock-timeout-ms': 200 };
    const start = Date.now();
    assert.throws(() => graphExport('file:out.edn', opts), (e) => {
      assert.equal(e.code, 'db_busy');
      assert.equal(e.details.lock_timeout_ms, 200);
      assert.ok(e.details.waited_ms >= 200);
      return true;
    });
    assert.ok(Date.now() - start < 2000);
  } finally {
    holder.close();
  }
  // The bound did not persist: an unbounded call on the same handle succeeds.
  assert.equal(plain.verb('node_list').count, 0);
  assert.equal(plain.lastError(), null);
  assert.equal(bounded.verb('node_list').count, 0);
  plain.run('create', { title: 'free' });
  assert.equal(graphExport('file:out.edn', { store: uri, namespace: 'iss', cwd, 'lock-timeout-ms': 200 }).commands > 0, true);
});

test('lock waits that are not whole non-negative milliseconds are refused', (t) => {
  const { cwd, uri } = store(t);
  for (const bad of [-1, 1.5, Number.NaN, Infinity]) {
    assert.throws(() => Pim.open(uri, 'iss', { cwd, lockTimeoutMs: bad }), /\[invalid_args\].*lockTimeoutMs/);
  }
  const p = Pim.open(uri, 'iss', { cwd });
  for (const opts of [{ lockTimeoutMs: -1 }, { lockTimeoutMs: 1.5 }, { lockTimeoutMs: '5' }, { lockTimeout: 5 }, 5]) {
    for (const call of [
      () => p.verb('node_list', {}, opts),
      () => p.run('ready', {}, undefined, opts),
      () => p.builtin('readiness', {}, opts),
      () => p.readSession(opts),
    ]) {
      assert.throws(call, /\[invalid_args\]/, JSON.stringify(opts));
      assert.equal(p.lastError().code, 'invalid_args');
    }
  }
  for (const bad of [-1, 1.5]) {
    assert.throws(() => graphExport('file:x.edn', { store: uri, cwd, 'lock-timeout-ms': bad }), /\[invalid_args\]/);
  }
  // Positional calls without options keep working.
  assert.equal(p.verb('node_list').count, 0);
  assert.ok(p.run('ready'));
  assert.ok(p.builtin('readiness'));
  assert.ok(p.readSession().cursor);
});
