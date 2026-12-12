const { test } = require('node:test');
const assert = require('node:assert/strict');
const { execFileSync } = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { Pim, capabilities, doc } = require('../pim.node');

function project(t) {
  const cwd = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'pim-discovery-')));
  t.after(() => fs.rmSync(cwd, { recursive: true, force: true }));
  return cwd;
}

test('an unqualified open creates and reopens the project EDN store', (t) => {
  const cwd = project(t);
  const store = path.join(cwd, '.pim', 'store.edn');
  assert.throws(() => Pim.open(undefined, undefined, { cwd }), /not_found/);
  const client = Pim.open(undefined, undefined, { cwd, create: true, sidecarLog: true });
  assert.equal(client.storeUri, `edn:${store}`);
  client.init('.', 'issue');
  const { node } = client.nodeCreate({ kind: 'task', 'prop-str': ['title=local'] });
  assert.ok(fs.existsSync(path.join(cwd, '.pim', 'store-log.edn')));
  const config = JSON.parse(fs.readFileSync(path.join(cwd, '.pim', 'pim.json')));
  assert.equal(config.store, 'edn:.pim/store.edn');

  const previous = process.cwd();
  try {
    process.chdir(cwd);
    const reopened = Pim.open();
    assert.equal(reopened.storeUri, client.storeUri);
    assert.equal(reopened.nodeShow({ id: node.id }).node.id, node.id);
  } finally {
    process.chdir(previous);
  }
});

test('linked worktrees share the default and existing Ladybug takes precedence', (t) => {
  const cwd = project(t);
  const main = path.join(cwd, 'main');
  const linked = path.join(cwd, 'linked');
  execFileSync('git', ['init', '-q', main]);
  execFileSync('git', ['-C', main, '-c', 'user.name=test', '-c', 'user.email=test@example.org',
    '-c', 'commit.gpgsign=false', 'commit', '-qm', 'initial', '--allow-empty']);
  execFileSync('git', ['-C', main, 'worktree', 'add', '-q', '--detach', linked]);

  const client = Pim.open('', 'work', { cwd: linked, create: true });
  const storeDir = path.join(main, '.git', 'pim');
  assert.equal(client.storeUri, `edn:${path.join(storeDir, 'store.edn')}`);
  client.init('.', 'issue');
  assert.ok(!fs.existsSync(path.join(linked, '.pim', 'pim.json')));
  const { node } = client.nodeCreate({ kind: 'task', 'prop-str': ['title=shared'] });
  assert.equal(Pim.open(undefined, 'work', { cwd: main }).nodeShow({ id: node.id }).node.id, node.id);

  fs.mkdirSync(path.join(storeDir, 'store'));
  assert.throws(() => Pim.open(undefined, undefined, { cwd: linked, sidecarLog: true }), /unsupported.*ladybug:/);
  assert.equal(client.nodeShow({ id: node.id }).node.id, node.id);
});

test('document settlement throws structured refusal details in JavaScript', (t) => {
  const cwd = project(t);
  const file = path.join(cwd, 'run.edn');
  const definition = path.resolve(__dirname, '../../pim-document/tests/fixtures/valid/research-process.edn');
  doc('instantiate', { definition, out: file, 'instance-id': 'inst-p' }, { cwd });
  const call = (op, args) => doc(op, { file, ...args }, { cwd });
  const { run } = call('run-start', { process: 'research' }).result;
  const occurrence = `${run}:research/retrieve`;
  const before = fs.readFileSync(file);
  for (const [args, reason] of [[{}, 'not_running'], [{ attempt: '0'.repeat(64) }, 'unknown_attempt']]) {
    assert.throws(() => call('run-fail', { occurrence, reason: 'late', ...args }), error => {
      assert.equal(error.code, 'conflict');
      assert.equal(error.details.contract_code, reason);
      assert.equal(error.details.document_code, 'conflict');
      assert.equal(error.details.diagnostics[0].code, 'conflict');
      return true;
    });
    assert.deepEqual(fs.readFileSync(file), before);
  }
});

test('the manifest advertises only contract 3', () => {
  assert.deepEqual(capabilities({ 'require-contract': 3 }).contract,
    { name: 'pim-plan-contract', version: 3, compatible: [3] });
  assert.throws(() => capabilities({ 'require-contract': 2 }), /contract_unsupported/);
});
