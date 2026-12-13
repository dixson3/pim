// #86: PimStore.query filters on props and refuses malformed queries.
const { test } = require('node:test');
const assert = require('node:assert/strict');
const { PimStore } = require('../pim.node');

const ids = (nodes) => nodes.map((n) => n.id).sort();

test('PimStore.query filters on props', () => {
  const store = PimStore.open(':memory:');
  const num = store.create('issue', { n: 1 });
  const text = store.create('issue', { n: '1' });
  const nulled = store.create('issue', { k: null });
  // One property; JSON equality with no coercion.
  assert.deepEqual(ids(store.query({ props: { n: 1 } })), [num]);
  assert.deepEqual(ids(store.query({ props: { n: '1' } })), [text]);
  // null matches a property that is unset or stored as null.
  assert.deepEqual(ids(store.query({ props: { k: null } })), ids([{ id: num }, { id: text }, { id: nulled }]));
  assert.deepEqual(ids(store.query({ props: { n: null } })), [nulled]);
  // null for any key means absent.
  assert.equal(store.query({ kind: null, props: null, limit: null }).length, 3);
  store.close();
});

test('PimStore.query refuses malformed queries', () => {
  const store = PimStore.open(':memory:');
  store.create('issue');
  const cases = [
    [{ kind: 1 }, /\[invalid_args\].*"kind" must be a string/],
    [{ prop: { n: 1 } }, /\[invalid_args\].*unknown key "prop"/],
    [{ limit: -1 }, /\[invalid_args\].*"limit"/],
    [{ limit: 1.5 }, /\[invalid_args\].*"limit"/],
    [{ props: [1] }, /\[invalid_args\].*"props" must be an object/],
  ];
  for (const [q, re] of cases) assert.throws(() => store.query(q), re);
  // A JS integer above u32::MAX reaches Rust as a whole-valued float.
  assert.equal(store.query({ limit: 2 ** 32 }).length, 1);
  store.close();
});
