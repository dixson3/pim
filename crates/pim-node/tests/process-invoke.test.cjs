// Invocation bindings through the Node binding (ADR 0016): `invoke`,
// `invocations` and `invocationCaller`.
//
// Reproduces crates/pim-py/tests/test_invoke.py
// (test_invoke_ensure_drift_recursion_and_lookup) on an `edn:` store. An
// `edn:` store issues no receipts, so `lastCommand() === null` after the
// retry holds on any call there and does not show that the retry committed
// nothing; the `existing` status and the unchanged run do.
//
// Author: James Dixson (dixson3). License: MIT.
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { Pim } = require('../pim.node');

const ROOT = path.resolve(__dirname, '../../..');
const PUBLICATION = fs.readFileSync(path.join(ROOT, 'docs/tutorial/publication.edn'), 'utf8');
const PLAN = `(pim {:format :pim/document :version 1 :role :definition :id "plan"}
  (namespace work {:app issue}
    (epic e1 {:title "First epic"})
    (epic e2 {:title "Second epic"})))
`;

function refused(fn) {
  try {
    fn();
  } catch (e) {
    return e;
  }
  assert.fail('expected the call to throw');
}

test('invoke ensures, refuses drift and recursion, and is found by lookup', (t) => {
  const cwd = fs.mkdtempSync(path.join(os.tmpdir(), 'pim-node-invoke-'));
  t.after(() => fs.rmSync(cwd, { recursive: true, force: true }));
  fs.writeFileSync(path.join(cwd, 'plan.edn'), PLAN);
  fs.writeFileSync(path.join(cwd, 'a.edn'), PUBLICATION);
  const twice = PUBLICATION.replace('{:title "Review the draft"', '{:title "Review the draft twice"');
  assert.notEqual(twice, PUBLICATION);
  fs.writeFileSync(path.join(cwd, 'b.edn'), twice);
  const store = `edn:${path.join(cwd, 'store.edn')}`;
  const work = Pim.open(store, 'work', { actor: 'momotron', create: true, cwd });
  work.init(cwd, 'issue');
  work.graphMount({ file: 'plan.edn', as: 'plan1' });
  work.graphMount({ file: 'a.edn', as: 'pub' });
  work.graphMount({ file: 'b.edn', as: 'pub-b' });
  const reviews = Pim.open(store, 'reviews', { actor: 'momotron', cwd });

  const ensure = (owner, kw = {}) => {
    const { process = 'pub#publish', ownerNamespace = 'work', params = { draft: 'a.md' }, ...rest } = kw;
    return reviews.invoke(process, { owner, hook: 'review', ownerNamespace, params, ...rest });
  };

  const r1 = ensure('plan1#e1');
  const r2 = ensure('plan1#e2');
  assert.equal(r1.status, 'created');
  assert.equal(r2.status, 'created');
  assert.notEqual(r1.run, r2.run);
  assert.equal(r1.binding.plan, 'plan1');
  assert.equal(r1.binding.generation, 1);

  const again = ensure('plan1#e1', { generation: 1 });
  assert.equal(again.status, 'existing');
  assert.equal(again.run, r1.run);
  assert.equal(reviews.lastCommand(), null, 'a retry commits nothing');

  for (const kw of [{ params: { draft: 'b.md' } }, { process: 'pub-b#publish' }]) {
    const e = refused(() => ensure('plan1#e1', kw));
    assert.match(e.message, /^\[conflict\] /);
    assert.match(e.message, /invocation_drift/);
    assert.equal(reviews.lastError().code, 'conflict');
  }
  let e = refused(() => ensure('plan1#e1', { generation: 2 }));
  assert.match(e.message, /stale_generation/);
  e = refused(() => ensure(`${r1.run}:pub#publish/inspect`, { ownerNamespace: 'reviews' }));
  assert.match(e.message, /recursive_invocation/);

  const listed = reviews.invocations('plan1#e1', { ownerNamespace: 'work' }).invocations;
  assert.deepEqual(listed.map((i) => i.run), [r1.run]);
  const caller = reviews.invocationCaller(r1.run);
  assert.deepEqual(caller.binding.owner, r1.binding.owner);
  assert.deepEqual(caller.binding.params, { draft: 'a.md' });
});
