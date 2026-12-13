// Run outcomes, output contracts and cancel through the Node binding
// (ADR 0017): `runOutcome` and `cancelRun`.
//
// Reproduces crates/pim-py/tests/test_outcome.py
// (test_outcomes_contract_exhaustion_and_cancel) on an `edn:` store.
//
// Author: James Dixson (dixson3). License: MIT.
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { Pim } = require('../pim.node');

const REVIEW = `(pim {:format :pim/document :version 1 :role :definition :id "review"}
  (namespace reviews {:app process}
    (process rev {:title "Review"}
      (start begin)
      (task draft {:title "Draft" :executor {:kind :agent :role "w"} :rework {:max_cycles 0}})
      (exclusive-gateway decision {:title "Accept?" :outcomes [:accept :reject] :default :reject})
      (end done {:outputs {:report :string}})
      (end rejected {:result :exception})
      (sequence-flow f1 begin draft)
      (sequence-flow f2 draft decision)
      (sequence-flow f3 decision done {:outcome :accept})
      (sequence-flow f4 decision rejected {:outcome :reject}))))
`;

test('outcomes, output contract, exhaustion and cancel', (t) => {
  const cwd = fs.mkdtempSync(path.join(os.tmpdir(), 'pim-node-outcome-'));
  t.after(() => fs.rmSync(cwd, { recursive: true, force: true }));
  fs.writeFileSync(path.join(cwd, 'review.edn'), REVIEW);
  const p = Pim.open(`edn:${path.join(cwd, 'store.edn')}`, 'reviews', { actor: 'momotron', create: true, cwd });
  p.graphMount({ file: 'review.edn', as: 'r1' });

  const start = () => p.run('run', { op: 'start', target: 'r1#rev' }).run;
  const step = (run, el, outputs) => {
    const occ = `${run}:r1#rev/${el}`;
    p.run('run', { op: 'claim', target: occ });
    const args = { op: 'complete', target: occ };
    if (outputs !== undefined) args.outputs = JSON.stringify(outputs);
    return p.run('run', args);
  };

  const ok = start();
  assert.equal(p.runOutcome(ok).outcome, 'created');
  step(ok, 'draft', { route: 'accept', report: 'r.md' });
  step(ok, 'decision');
  const o = p.runOutcome(ok);
  assert.equal(o.outcome, 'succeeded');
  assert.equal(o.end, 'r1#rev/done');
  assert.equal(o.outputs.report.value, 'r.md');

  const missing = start();
  step(missing, 'draft', { route: 'accept' });
  step(missing, 'decision');
  assert.equal(p.runOutcome(missing).outcome, 'exception');

  const rejected = start();
  step(rejected, 'draft', { route: 'reject', report: 'r.md' });
  step(rejected, 'decision');
  assert.equal(p.runOutcome(rejected).end, 'r1#rev/rejected');
  assert.notEqual(p.runOutcome(rejected).outcome, 'succeeded');

  const ex = start();
  p.run('run', { op: 'claim', target: `${ex}:r1#rev/draft` });
  const f = p.run('run', { op: 'fail', target: `${ex}:r1#rev/draft` });
  assert.equal(f.run_status, 'completed');
  assert.equal(f.outcome.outcome, 'exhausted');

  const c = start();
  const v = p.cancelRun(c, { reason: 'superseded', by: 'controller' });
  assert.equal(v.outcome.outcome, 'cancelled');
  assert.equal(v.outcome.cancelled_by, 'controller');
  assert.throws(() => p.cancelRun(c), /^Error: \[conflict\] /);
  assert.equal(p.lastError().code, 'conflict');
});
