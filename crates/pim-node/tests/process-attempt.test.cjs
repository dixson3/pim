// Attempt-identified submissions through the Node binding (ADR 0020):
// `runComplete`, `runFail` and the module's `resultDigest`.
//
// Reproduces crates/pim-py/tests/test_parity.py
// (test_result_digest_matches_the_recorded_ack, the `edn` parameter) on
// docs/tutorial/review-rounds.edn. The Python refusal's `details` is the
// CLI envelope's `details`; Node reads it from `lastError().details`.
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

function refused(p, fn) {
  assert.throws(fn);
  return p.lastError();
}

test('result digest matches the recorded ack', (t) => {
  const cwd = fs.mkdtempSync(path.join(os.tmpdir(), 'pim-node-attempt-'));
  t.after(() => fs.rmSync(cwd, { recursive: true, force: true }));
  fs.copyFileSync(ROUNDS, path.join(cwd, 'rounds.edn'));
  const p = Pim.open(`edn:${path.join(cwd, 'store.edn')}`, 'reviews', { actor: 'w', create: true, cwd });
  p.graphMount({ file: 'rounds.edn', as: 'rv' });
  const run = p.run('run', { op: 'start', target: 'rv#round' }).run;
  const occ = `${run}:rv#round/review`;
  const attempt = p.run('run', { op: 'claim', target: occ }).attempt;
  const digest = resultDigest('complete', { verdict: 'accept' });

  let e = refused(p, () =>
    p.runComplete(occ, { attempt, outputs: { verdict: 'accept' }, resultSha256: '0'.repeat(64) }),
  );
  assert.match(e.message, /result_digest_mismatch/);
  assert.equal(e.code, 'invalid_args');
  assert.deepEqual(e.details, { contract_code: 'result_digest_mismatch' });

  e = refused(p, () => p.run('run', { op: 'claim', target: occ }));
  assert.equal(e.code, 'conflict');
  assert.deepEqual(e.details, {}, 'a claim is outside the attempt contract');

  const first = p.runComplete(occ, { attempt, outputs: { verdict: 'accept' }, resultSha256: digest });
  assert.equal(first.ack.result_sha256, digest);
  assert.equal(first.replayed, false);
  const again = p.runComplete(occ, { attempt, outputs: { verdict: 'accept' } });
  assert.equal(again.replayed, true);
  assert.deepEqual(again.ack, first.ack);
  assert.equal(p.lastCommand(), null, 'a replay commits nothing');

  e = refused(p, () => p.runFail(occ, { attempt, reason: 'late' }));
  assert.equal(e.code, 'conflict');
  assert.match(e.message, /result_conflict/);
  assert.deepEqual(e.details, { contract_code: 'result_conflict' });

  e = refused(p, () => p.run('run', { op: 'fail', target: occ, reason: 'late' }));
  assert.equal(e.code, 'conflict');
  assert.doesNotMatch(e.message, /not_running/);
  assert.deepEqual(e.details, { contract_code: 'not_running' });
});
