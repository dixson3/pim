const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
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
  const original = writer.nodeShow({ id });
  const listed = writer.refList({ node: id });
  const ready = writer.builtin('readiness');
  const guard = writer.guardShow({ id });
  const reader = open('work');
  const session = reader.readSession();
  assert.ok(session instanceof ReadSession);
  const cursor = session.cursor;
  assert.ok(cursor.store_id && cursor.head && Number.isSafeInteger(cursor.seq));

  writer.batch([
    { verb: 'node update', args: { id, 'set-str': ['title=second'] } },
    { verb: 'ref rm', args: { node: id, reference: listed.refs[0].id } },
    { verb: 'ref add', args: { node: id, kind: 'path', target: 'second.txt' } },
  ]);
  open('notes').nodeCreate({ kind: 'note' });
  assert.equal(writer.compress({ log: 'inline' }).sidecar_removed, true);
  const fresh = reader.readSession();

  // A's first node and reference queries occur after the store was replaced.
  assert.deepEqual(session.cursor, cursor);
  assert.equal(session.nodeList({ kind: 'task' }).count, 1);
  assert.deepEqual(session.nodeShow({ id }), original);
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
  assert.equal(fresh.cursor.store_id, cursor.store_id);
  assert.notEqual(fresh.cursor.head, cursor.head);
  assert.equal(fresh.cursor.seq, cursor.seq + 2); // One batch and one notes commit.
  assert.equal(fresh.nodeShow({ id }).node.props.title, 'second');
  const { refs } = fresh.refList({ node: id });
  assert.deepEqual(refs.map(ref => ref.target), ['second.txt']);
  assert.deepEqual(fresh.refShow({ node: id, reference: refs[0].id }), refs[0]);
  assert.throws(() => fresh.refShow({ node: id, reference: listed.refs[0].id }), /\[not_found\]/);
  assert.equal(fresh.nodeList({ namespace: 'notes' }).count, 1);
});

for (const [damage, code] of [['missing', 'not_found'], ['main', 'wal_error'], ['sidecar', 'wal_error']]) {
  test(`failed session open preserves files with ${damage} store damage`, t => {
    const { cwd, open } = fixture(t);
    open('work').nodeCreate({ kind: 'task' });
    const reader = Pim.open('edn:work.edn', 'work', { cwd });
    const store = path.join(cwd, 'work.edn');
    if (damage === 'missing') {
      fs.unlinkSync(store);
    } else {
      const damaged = damage === 'main' ? store : path.join(cwd, 'work-log.edn');
      fs.writeFileSync(damaged, 'invalid EDN header\n');
    }
    const files = () => Object.fromEntries(
      fs.readdirSync(cwd).map(name => [name, fs.readFileSync(path.join(cwd, name))]),
    );
    const before = files();
    assert.throws(() => reader.readSession(), new RegExp(`\\[${code}\\]`));
    assert.equal(reader.lastError().code, code);
    assert.deepEqual(files(), before);
  });
}

test('session queries share one physical capture', t => {
  const { cwd, open } = fixture(t);
  const { id } = open('work').nodeCreate({ kind: 'task' }).node;
  const child = spawnSync(process.execPath, ['-e', `
    const assert = require('node:assert/strict');
    const [modulePath, cwd, id] = process.argv.slice(1);
    const client = require(modulePath).Pim.open('edn:work.edn', 'work', { cwd });
    function queries(handle) {
      let count = 0;
      for (let i = 0; i < 2; i++) {
        assert.equal(handle.nodeList().count, 1);
        assert.equal(handle.nodeShow({ id }).node.id, id);
        assert.deepEqual(handle.refList({ node: id }).refs, []);
        count += 3;
      }
      return count;
    }
    process.env.PIM_EDN_LOAD_TRACE = '1';
    console.log(JSON.stringify([queries(client), queries(client.readSession())]));
  `, require.resolve('..'), cwd, id], {
    env: { ...process.env, PIM_EDN_LOAD_TRACE: '0' }, encoding: 'utf8',
  });
  assert.equal(child.status, 0, child.stderr);
  const counts = JSON.parse(child.stdout);
  assert.deepEqual(counts, [6, 6]);
  const traces = child.stderr.split(/\r?\n/).filter(line =>
    line === 'pim-edn-load live' || line === 'pim-edn-load capture');
  assert.deepEqual(traces, [...Array(counts[0]).fill('pim-edn-load live'), 'pim-edn-load capture']);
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
