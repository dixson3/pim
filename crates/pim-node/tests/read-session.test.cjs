const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { Pim, ReadSession } = require('..');

function fixture(t) {
  const cwd = fs.mkdtempSync(path.join(os.tmpdir(), 'pim-node-session-'));
  t.after(() => fs.rmSync(cwd, { recursive: true, force: true }));
  const open = ns => Pim.open('edn:work.edn', ns, { cwd, create: true, sidecarLog: true });
  return { cwd, open };
}

test('a session keeps its committed graph across writes and compaction until refreshed', t => {
  const { cwd, open } = fixture(t);
  const writer = open('work');
  writer.init(cwd, 'issue');
  const { id } = writer.nodeCreate({ kind: 'task', 'prop-str': ['title=first'] }).node;
  writer.refAdd({ node: id, kind: 'path', target: 'first.txt' });
  const listed = writer.refList({ node: id });
  const ready = writer.builtin('readiness');
  const guard = writer.guardShow({ id });
  const reader = open('work');
  const session = reader.readSession();
  assert.ok(session instanceof ReadSession);
  const cursor = session.cursor;
  assert.ok(cursor.store_id && cursor.head && Number.isSafeInteger(cursor.seq));

  writer.nodeUpdate({ id, 'set-str': ['title=second'] });
  writer.refAdd({ node: id, kind: 'path', target: 'second.txt' });
  open('notes').nodeCreate({ kind: 'note' });
  writer.compress({ log: 'inline' });

  assert.deepEqual(session.cursor, cursor);
  assert.equal(session.nodeList({ kind: 'task' }).count, 1);
  assert.equal(session.nodeShow({ id }).node.props.title, 'first');
  assert.deepEqual(session.refList({ node: id }), listed);
  assert.deepEqual(session.refShow({ node: id, reference: listed.refs[0].id }), listed.refs[0]);
  assert.deepEqual(session.guardShow({ id }), guard);
  assert.deepEqual(session.readiness(), ready);
  assert.deepEqual(session.graphMounts().mounts, []);
  assert.deepEqual(session.graphMounts({ namespace: 'reviews' }).mounts, []);
  assert.equal(session.nodeList({ namespace: 'notes' }).count, 0);
  for (const name of ['execute', 'batch', 'compress', 'run', 'builtin', 'nodeCreate', 'guardSeal']) {
    assert.equal(session[name], undefined, name);
  }
  const fresh = reader.readSession();
  assert.equal(fresh.cursor.store_id, cursor.store_id);
  assert.notEqual(fresh.cursor.head, cursor.head);
  assert.ok(fresh.cursor.seq > cursor.seq);
  assert.equal(fresh.nodeShow({ id }).node.props.title, 'second');
  assert.equal(fresh.refList({ node: id }).refs.length, 2);
  assert.equal(fresh.nodeList({ namespace: 'notes' }).count, 1);
});

test('readSession reports an unsupported live backend through the normal handle', () => {
  const live = Pim.open('ladybug-memory:', 'work', { create: true });
  assert.throws(() => live.readSession(), /\[unsupported\]/);
  assert.equal(live.lastError().code, 'unsupported');
  assert.equal(live.nodeList().count, 0);
  assert.equal(live.lastError(), null);
});

test('process reads use the selected namespace and match the live run commands', t => {
  const { cwd, open } = fixture(t);
  const reviews = open('reviews');
  reviews.init(cwd, 'process');
  const node = (kind, props = []) => reviews.nodeCreate({ kind, 'prop-str': props }).node.id;
  const process = node('process', ['title=Review']);
  const start = node('start-event');
  const task = node('task', ['executor=reviewer']);
  const end = node('end-event');
  for (const from of [start, task, end]) reviews.edgeAdd({ from, to: process, type: 'element-of' });
  reviews.edgeAdd({ from: start, to: task, type: 'sequence-flow' });
  reviews.edgeAdd({ from: task, to: end, type: 'sequence-flow' });
  const { run } = reviews.run('run', { op: 'start', target: process });
  const session = open('observer').readSession();
  for (const [method, op, args] of [
    ['runShow', 'show', { target: run }],
    ['runReady', 'ready', { target: run }],
    ['invocations', 'invocations', { target: task }],
    ['rounds', 'rounds', { target: task, hook: 'review', plan: 'publication' }],
  ]) {
    assert.deepEqual(session[method]({ ...args, namespace: 'reviews' }), reviews.run('run', { op, ...args }));
  }
});
