// Bounded review rounds through the Node binding (ADR 0018): `repeat`,
// `rounds` and `runOutcome`.
//
// Reproduces crates/pim-py/tests/test_repeat.py
// (test_review_revise_independent_review_and_stale_accept) on
// docs/tutorial/review-rounds.edn, on an `edn:` store with one handle per actor.
//
// Author: James Dixson (dixson3). License: MIT.
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { Pim } = require('../pim.node');

const ROOT = path.resolve(__dirname, '../../..');
const ROUNDS = path.join(ROOT, 'docs/tutorial/review-rounds.edn');

function refused(fn) {
  try {
    fn();
  } catch (e) {
    return e;
  }
  assert.fail('expected the call to throw');
}

test('review, revise, independent review and stale accept', (t) => {
  const cwd = fs.mkdtempSync(path.join(os.tmpdir(), 'pim-node-repeat-'));
  t.after(() => fs.rmSync(cwd, { recursive: true, force: true }));
  fs.copyFileSync(ROUNDS, path.join(cwd, 'rounds.edn'));
  const store = `edn:${path.join(cwd, 'store.edn')}`;

  const handles = new Map();
  const handle = (actor) => {
    if (!handles.has(actor)) {
      handles.set(actor, Pim.open(store, 'reviews', { actor, create: true, cwd }));
    }
    return handles.get(actor);
  };

  handle('editor').graphMount({ file: 'rounds.edn', as: 'rv' });
  const article = handle('editor').run('run', { op: 'start', target: 'rv#article' }).run;
  const owner = `${article}:rv#article/review-loop`;
  handle('editor').run('run', { op: 'claim', target: owner });

  const advance = (subject) => handle('editor').repeat('rv#round', { owner, hook: 'review', subject });
  const review = (roundRun, actor, verdict) => {
    const occ = `${roundRun}:rv#round/review`;
    const h = handle(actor);
    h.run('run', { op: 'claim', target: occ });
    h.run('run', { op: 'complete', target: occ, outputs: JSON.stringify({ verdict }) });
  };

  const r1 = advance('rev-1').current;
  let e = refused(() => handle('editor').run('run', { op: 'claim', target: `${r1}:rv#round/review` }));
  assert.match(e.message, /reviewer_not_independent/);
  review(r1, 'alice', 'revise');
  e = refused(() => advance('rev-1'));
  assert.match(e.message, /revision_required/);
  assert.equal(handle('editor').lastError().code, 'conflict');

  const r2 = advance('rev-2').current;
  review(r2, 'bob', 'accept');
  // Revised after the accept but before the decision: stale, another round.
  let s = advance('rev-3');
  assert.equal(s.status, 'open');
  assert.equal(s.rounds[1].decision.decision, 'continue');
  const r3 = s.current;
  review(r3, 'carol', 'accept');
  s = advance('rev-3');
  assert.equal(s.status, 'accepted');
  assert.deepEqual(s.rounds.map((r) => r.decision.decision), ['continue', 'continue', 'accept']);
  assert.deepEqual(s.rounds.map((r) => r.reviewers), [['alice'], ['bob'], ['carol']]);
  assert.deepEqual(handle('editor').rounds(owner, { hook: 'review' }).rounds, s.rounds);
  assert.equal(handle('editor').runOutcome(article).outputs.subject.value, 'rev-3');
  assert.equal(handle('editor').runOutcome(article).outcome, 'succeeded');
});
