// Redacting `compress` through the Node binding (issue #76).
//
// The acceptance test writes one synthetic literal as a prop value, a
// comment body and a run attempt's outputs of a temporary `edn:` store,
// with part of the history in a sidecar log, redacts it, and reads every
// file as bytes. The same test runs through Python
// (crates/pim-py/tests/test_redact.py) and the CLI
// (crates/pim-cli/tests/edn_redact_acceptance_cli.rs).
//
// Author: James Dixson (dixson3). License: MIT.
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const addon = require('../pim.node');

const { Pim, REDACTION_MARKER, graphExport, graphImport } = addon;

// A literal no other part of the store or of PIM holds.
const SECRET = 'zqnode-secret-51882-xv';
const URI = 'edn:notes.edn';

// One task whose `note` output the run copies to its own outputs.
const TALLY = `(pim {:format :pim/document :version 1 :role :definition :id "tally"}
  (namespace counts {:app process}
    (process tally {:title "Count things"}
      (start begin)
      (task count {:title "Count" :executor {:kind :agent :role "counter"}})
      (end done {:outputs {:note {:type :string :from :count}}})
      (sequence-flow f1 begin count)
      (sequence-flow f2 count done))))
`;

function tempDir(t, name) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), `pim-node-redact-${name}-`));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  return dir;
}

// The files under `dir` whose bytes hold `literal`.
function holders(dir, literal) {
  return fs
    .readdirSync(dir, { recursive: true })
    .filter((f) => fs.statSync(path.join(dir, f)).isFile())
    .filter((f) => fs.readFileSync(path.join(dir, f)).includes(Buffer.from(literal)))
    .sort();
}

function refused(fn) {
  try {
    fn();
  } catch (e) {
    return e;
  }
  assert.fail('expected the call to throw');
}

// A sidecar-log store with SECRET in a prop value and a comment body
// (folded into the store file by a plain compress) and in a second comment
// and a run attempt's outputs (in the sidecar log).
function build(cwd) {
  const work = Pim.open(URI, 'work', { cwd, create: true, sidecarLog: true });
  const note = work.nodeCreate({ kind: 'note' }).node.id;
  work.nodeUpdate({ id: note, 'set-str': [`body=the key is ${SECRET} today`] });
  work.comment({ id: note, text: `first mention of ${SECRET}` });
  assert.equal(work.compress().sidecar_removed, true);
  assert.deepEqual(holders(cwd, SECRET), ['notes.edn']);

  work.comment({ id: note, text: `second mention of ${SECRET}` });
  fs.writeFileSync(path.join(cwd, 'tally.edn'), TALLY);
  const runs = Pim.open(URI, 'counts', { cwd });
  runs.graphMount({ file: 'tally.edn', as: 'ct' });
  const started = runs.run('run', { op: 'start', target: 'ct#tally' });
  const occurrence = started.actionable[0].occurrence;
  const attempt = runs.run('run', { op: 'claim', target: occurrence }).attempt;
  const outputs = JSON.stringify({ note: `counted with ${SECRET}` });
  runs.run('run', { op: 'complete', target: occurrence, outputs });
  assert.deepEqual(holders(cwd, SECRET), ['notes-log.edn', 'notes.edn']);
  return { note, attempt, run: started.run };
}

// The store in `cwd` opens and shows the marker in each position.
function assertMarked(cwd, ids) {
  const note = Pim.open(URI, 'work', { cwd }).nodeShow({ id: ids.note }).node;
  assert.equal(note.props.body, REDACTION_MARKER);
  assert.deepEqual(note.comments.map((c) => c.body), [REDACTION_MARKER, REDACTION_MARKER]);
  const runs = Pim.open(URI, 'counts', { cwd });
  assert.deepEqual(runs.nodeShow({ id: ids.attempt }).node.props.outputs, { note: REDACTION_MARKER });
  assert.equal(runs.nodeShow({ id: ids.run }).node.props.outputs.note.value, REDACTION_MARKER);
}

test('the marker is an exported constant', () => {
  assert.equal(typeof REDACTION_MARKER, 'string');
  assert.equal(REDACTION_MARKER, '[pim:redacted]');
  assert.equal(require('../index.js').REDACTION_MARKER, REDACTION_MARKER);
});

test('a redaction leaves no copy in the store, an export or a restore', (t) => {
  const outer = tempDir(t, 'accept');
  const cwd = path.join(outer, 'store');
  fs.mkdirSync(cwd);
  const ids = build(cwd);
  // The values file is outside the store directory: it holds the literal.
  const values = path.join(outer, 'values.txt');
  fs.writeFileSync(values, `${SECRET}\n`);

  const result = Pim.open(URI, 'work', { cwd }).compress({ 'redact-values-file': values });
  assert.equal(result.redacted, 5);
  assert.deepEqual(result.matched, [5]);
  assert.equal(result.sidecar_removed, true);
  assert.deepEqual(
    result.positions.map((p) => `${p.node} ${p.field}`).sort(),
    [
      `${ids.note} props.body`,
      `${ids.note} comments[0]`,
      `${ids.note} comments[1]`,
      `${ids.attempt} props.outputs.note`,
      `${ids.run} props.outputs.note.value`,
    ].sort(),
  );
  assert.ok(!JSON.stringify(result).includes(SECRET));

  assert.equal(fs.existsSync(path.join(cwd, 'notes-log.edn')), false);
  assert.deepEqual(holders(cwd, SECRET), []);
  assertMarked(cwd, ids);

  graphExport('file:backup.edn', { store: URI, cwd });
  assert.ok(fs.statSync(path.join(cwd, 'backup.edn')).size > 0);
  assert.deepEqual(holders(cwd, SECRET), []);

  const restored = path.join(outer, 'restored');
  fs.mkdirSync(restored);
  fs.copyFileSync(path.join(cwd, 'backup.edn'), path.join(restored, 'backup.edn'));
  graphImport('file:backup.edn', { store: URI, cwd: restored });
  assert.ok(fs.existsSync(path.join(restored, 'notes.edn')));
  assert.deepEqual(holders(restored, SECRET), []);
  assertMarked(restored, ids);
});

test('a literal list redacts and a plain compress reports as before', (t) => {
  const cwd = tempDir(t, 'list');
  const ids = build(cwd);
  const pim = Pim.open(URI, 'work', { cwd });
  assert.deepEqual(Object.keys(pim.compress()).sort(), [
    'bytes_after',
    'bytes_before',
    'commands',
    'events',
    'log',
    'records',
    'rewritten',
    'sidecar_removed',
    'store',
  ]);
  assert.deepEqual(holders(cwd, SECRET), ['notes.edn']);
  const result = pim.compress({ 'redact-value': [SECRET, 'zqnode-not-in-the-store'] });
  assert.deepEqual(result.matched, [5, 0]);
  assert.equal(result.present_before.length, 2);
  assert.deepEqual(holders(cwd, SECRET), []);
  assertMarked(cwd, ids);
});

test('both arguments combine and dropped history is reported', (t) => {
  const cwd = tempDir(t, 'both');
  const [gone, kept] = ['zqnode-overwritten-118', 'zqnode-current-229'];
  const pim = Pim.open(URI, 'work', { cwd, create: true });
  const node = pim.nodeCreate({ kind: 'note' }).node.id;
  pim.nodeUpdate({ id: node, 'set-str': [`body=old ${gone}`] });
  pim.nodeUpdate({ id: node, 'set-str': ['body=new text', `other=${kept}`] });
  fs.writeFileSync(path.join(cwd, 'values.txt'), `${kept}\n`);
  // The file's literals follow the list's; a relative path is under `cwd`.
  const result = pim.compress({ 'redact-value': [gone], 'redact-values-file': 'values.txt' });
  assert.deepEqual(result.matched, [0, 1]);
  assert.deepEqual(result.present_before, [true, true]);
  assert.deepEqual(result.positions, [{ node, field: 'props.other' }]);
  assert.ok(!fs.readFileSync(path.join(cwd, 'notes.edn')).includes(Buffer.from(gone)));
  assert.deepEqual(pim.nodeShow({ id: node }).node.props, { body: 'new text', other: REDACTION_MARKER });
});

test('a ladybug store is not covered', () => {
  const pim = Pim.open('ladybug-memory:', 'work');
  const error = refused(() => pim.compress({ 'redact-value': [SECRET] }));
  assert.match(error.message, /^\[unsupported\] /);
  assert.ok(!error.message.includes(SECRET));
});

// Everything a caller can read from a refusal.
function shown(error, last) {
  return JSON.stringify([String(error), error.message, error.code, error.details, error.stack, last]);
}

test('a literal in a label is refused without naming it', (t) => {
  const cwd = tempDir(t, 'label');
  const label = `team-${SECRET}-blue`;
  const pim = Pim.open(URI, 'work', { cwd, create: true });
  const node = pim.nodeCreate({ kind: 'note' }).node.id;
  pim.labelAdd({ id: node, label });
  const file = path.join(cwd, 'notes.edn');
  const before = fs.readFileSync(file);
  assert.ok(before.includes(Buffer.from(label)));

  const error = refused(() => pim.compress({ 'redact-value': [SECRET] }));
  assert.match(error.message, /^\[invalid_args\] /);
  const last = pim.lastError();
  assert.equal(last.code, 'invalid_args');
  const text = shown(error, last);
  assert.ok(!text.includes(SECRET), text);
  assert.ok(!text.includes(label), text);
  assert.ok(fs.readFileSync(file).equals(before));
  assert.deepEqual(fs.readdirSync(cwd).filter((f) => f !== 'notes.edn.lock'), ['notes.edn']);
});

test('a literal of the wrong type is refused without quoting it', (t) => {
  const cwd = tempDir(t, 'type');
  const pim = Pim.open(URI, 'work', { cwd, create: true });
  const node = pim.nodeCreate({ kind: 'note' }).node.id;
  pim.nodeUpdate({ id: node, 'set-str': [`body=${SECRET}`] });
  const file = path.join(cwd, 'notes.edn');
  const before = fs.readFileSync(file);

  for (const args of [
    { 'redact-value': SECRET },
    { 'redact-value': { value: SECRET } },
    { 'redact-value': [SECRET, 7] },
    { 'redact-values-file': [SECRET] },
    { 'redact-values-file': { path: SECRET } },
  ]) {
    const error = refused(() => pim.compress(args));
    assert.match(error.message, /^\[invalid_args\] /, JSON.stringify(Object.keys(args)));
    const last = pim.lastError();
    assert.equal(last.code, 'invalid_args');
    assert.ok(!shown(error, last).includes(SECRET), shown(error, last));
    assert.ok(fs.readFileSync(file).equals(before));
  }
});
