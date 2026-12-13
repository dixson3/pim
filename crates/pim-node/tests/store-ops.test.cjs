// The operations with no generic verb, through the Node binding, against
// the CLI: module functions `status`, `prime`, `graphExport`, `graphImport`
// and `graphFork`; handle methods `appImport`, `appExport`, `appList`,
// `appUnbind`, `namespaceCreate`, `namespaceDefault` and `refRm`.
//
// Each side gets its own `edn:` store under a temporary directory, prepared
// the same way through the CLI. The CLI runs each operation on one store and
// the binding on the other, and their `data` must be equal after masking what
// differs between two stores: the rules of scripts/binding-parity.sh (64-hex
// `id` values numbered by first appearance, `*_at` keys, `store`, the side's
// temp dir) plus the store identity keys `store_id`, `source_store_id`,
// `journal_id`, `head` and `file`. The setup builds the CLI they run,
// target/debug/pim (`cargo build -p pim-cli`); a failed build fails the tests.
//
// Author: James Dixson (dixson3). License: MIT.
const { test, before } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const pim = require('../pim.node');
const { Pim } = pim;

const ROOT = path.resolve(__dirname, '../../..');
const CLI = path.join(ROOT, 'target/debug/pim');
const VERSION = require('../package.json').version;
const IDENTITY = new Set(['store_id', 'source_store_id', 'journal_id', 'head', 'file']);
const HEX = /^[0-9a-f]{64}$/;

before(() => {
  const r = spawnSync('cargo', ['build', '-q', '-p', 'pim-cli'], { cwd: ROOT, encoding: 'utf8' });
  assert.equal(r.error, undefined, `cargo build -p pim-cli: ${r.error}`);
  assert.equal(r.status, 0, `cargo build -p pim-cli exited ${r.status}:\n${r.stderr}`);
});

function tempDir(t, tag) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), `pim-node-ops-${tag}-`));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  return dir;
}

/** `pim --json --namespace work [--store edn:store.edn] ARGS` in `cwd`: the envelope. */
function cli(cwd, args, store = 'edn:store.edn') {
  assert.ok(fs.existsSync(CLI), `${CLI} is not built (cargo build -p pim-cli)`);
  const r = spawnSync(CLI, ['--json', '--store', store, '--namespace', 'work', ...args], {
    cwd,
    env: { ...process.env, PIM_ACTOR: 'parity' },
    encoding: 'utf8',
  });
  return JSON.parse(r.stdout);
}

function cliData(cwd, args, store) {
  const env = cli(cwd, args, store);
  assert.ok(env.ok, JSON.stringify(env.error));
  return env.data;
}

/** The masking rules (see the file comment), applied to one side's value. */
function normalize(value, dir) {
  const dirs = [fs.realpathSync(dir), dir].sort((a, b) => b.length - a.length);
  const ids = new Map();
  const collect = (v) => {
    if (Array.isArray(v)) v.forEach(collect);
    else if (v && typeof v === 'object') {
      for (const [k, x] of Object.entries(v)) {
        if (k === 'id' && typeof x === 'string' && HEX.test(x) && !ids.has(x)) ids.set(x, `<id:${ids.size}>`);
        collect(x);
      }
    }
  };
  collect(value);
  const walk = (v, key) => {
    if (key !== undefined && (key.endsWith('_at'))) return '<ts>';
    if (key === 'store') return '<store>';
    if (key !== undefined && IDENTITY.has(key)) return '<identity>';
    if (Array.isArray(v)) return v.map((x) => walk(x));
    if (v && typeof v === 'object') {
      return Object.fromEntries(Object.entries(v).map(([k, x]) => [k, walk(x, k)]));
    }
    if (typeof v === 'string') {
      if (ids.has(v)) return ids.get(v);
      let s = v;
      for (const [hex, label] of ids) s = s.split(hex).join(label);
      for (const d of dirs) s = s.split(d).join('<tmp>');
      return s;
    }
    return v;
  };
  return walk(value);
}

/** A store prepared through the CLI: the issue app on `work`, one task with one reference. */
function prepare(dir) {
  cliData(dir, ['init', '--app', 'issue']);
  const node = cliData(dir, ['node', 'create', '--kind', 'task', '--prop-str', 'title=t']).node.id;
  const reference = cliData(dir, ['ref', 'add', node, '--kind', 'url', '--target', 'https://example.com']).added.id;
  return { node, reference };
}

/** Node and edge content of the store `store` in `dir`, read through the CLI. */
function content(dir, store) {
  const nodes = cliData(dir, ['node', 'list'], store).nodes;
  const edges = nodes.map((n) => cliData(dir, ['edge', 'list', n.id], store).edges);
  return { nodes, edges };
}

test('status reports this package version and the CLI schema version', () => {
  const s = pim.status();
  assert.equal(s.version, VERSION);
  const c = cliData(os.tmpdir(), ['status']);
  const { version: _v, ...rest } = s;
  const { version: _c, ...cliRest } = c;
  assert.deepEqual(rest, cliRest);
});

test('the handle and module operations return the CLI data', (t) => {
  const a = tempDir(t, 'cli');
  const b = tempDir(t, 'bin');
  const ca = prepare(a);
  const cb = prepare(b);
  const p = Pim.open('edn:store.edn', 'work', { cwd: b, actor: 'parity' });
  const same = (name, cliArgs, bin) => {
    assert.deepEqual(normalize(bin, b), normalize(cliData(a, cliArgs), a), name);
  };

  const primed = pim.prime({ store: 'edn:store.edn', namespace: 'work', cwd: b });
  assert.equal(primed.version, VERSION);
  same('prime', ['prime'], primed);

  same('namespaceCreate', ['namespace', 'create', 'extra'], p.namespaceCreate({ ns: 'extra' }));
  same('namespaceDefault set', ['namespace', 'default', 'extra'], p.namespaceDefault({ ns: 'extra' }));
  same('namespaceDefault show', ['namespace', 'default'], p.namespaceDefault());
  same('namespaceDefault restore', ['namespace', 'default', 'work'], p.namespaceDefault({ ns: 'work' }));
  same('appList', ['app', 'list'], p.appList());
  same('appExport', ['app', 'export', 'issue', '-o', 'issue.toml'], p.appExport({ app: 'issue', output: 'issue.toml' }));
  same('appImport', ['app', 'import', 'issue.toml'], p.appImport({ file: 'issue.toml' }));
  same('appBind', ['app', 'bind', 'extra', 'issue'], p.appBind({ ns: 'extra', app: 'issue' }));
  same('appUnbind', ['app', 'unbind', 'extra'], p.appUnbind({ ns: 'extra' }));
  same('refRm', ['ref', 'rm', ca.node, ca.reference], p.refRm({ node: cb.node, reference: cb.reference }));
  assert.equal(p.lastError(), null);
  assert.throws(() => p.refRm({ node: cb.node }), /\[invalid_args\]/);
  assert.equal(p.lastError().code, 'invalid_args');

  const opts = { store: 'edn:store.edn', namespace: 'work', cwd: b };
  const exported = pim.graphExport('file:out.edn', opts);
  same('graphExport', ['graph', 'export', 'file:out.edn'], exported);
  // Import and fork write a new store, so both sides name it.
  const imported = pim.graphImport('file:out.edn', { ...opts, store: 'edn:imported.edn' });
  const cliImport = cliData(a, ['graph', 'import', 'file:out.edn'], 'edn:imported.edn');
  assert.deepEqual(normalize(imported, b), normalize(cliImport, a), 'graphImport');
  assert.equal(imported.forked, false);
  assert.equal(imported.store_id, exported.store_id);
  const forked = pim.graphFork('file:out.edn', { ...opts, store: 'edn:forked.edn' });
  const cliFork = cliData(a, ['graph', 'import', '--fork', 'file:out.edn'], 'edn:forked.edn');
  assert.deepEqual(normalize(forked, b), normalize(cliFork, a));
  assert.equal(forked.forked, true);
  assert.notEqual(forked.store_id, forked.source_store_id);
  assert.equal(forked.source_store_id, exported.store_id);
  assert.deepEqual(content(b, 'edn:forked.edn'), content(b, 'edn:store.edn'));
});

test('a binding export imports through the CLI and a CLI export through the binding', (t) => {
  const dir = tempDir(t, 'cross');
  prepare(dir);
  const opts = { store: 'edn:store.edn', cwd: dir };
  const fromBinding = pim.graphExport('file:bin.edn', opts);
  const fromCli = cliData(dir, ['graph', 'export', 'file:cli.edn']);
  assert.equal(fromBinding.store_id, fromCli.store_id);

  const viaCli = cliData(dir, ['graph', 'import', 'file:bin.edn'], 'edn:via-cli.edn');
  const viaBinding = pim.graphImport('file:cli.edn', { ...opts, store: 'edn:via-binding.edn' });
  assert.equal(viaCli.store_id, fromBinding.store_id);
  assert.equal(viaBinding.store_id, fromCli.store_id);
  const original = content(dir, 'edn:store.edn');
  assert.ok(original.nodes.length > 0);
  assert.deepEqual(content(dir, 'edn:via-cli.edn'), original);
  assert.deepEqual(content(dir, 'edn:via-binding.edn'), original);
});

test("graphImport with 'sidecar-log' records a sidecar log as --sidecar-log does", (t) => {
  const dir = tempDir(t, 'sidecar');
  prepare(dir);
  pim.graphExport('file:out.edn', { store: 'edn:store.edn', cwd: dir });
  const viaBinding = pim.graphImport('file:out.edn', { store: 'edn:bin.edn', 'sidecar-log': true, cwd: dir });
  const viaCli = cliData(dir, ['--sidecar-log', 'graph', 'import', 'file:out.edn'], 'edn:cli.edn');
  assert.equal(viaCli.log, 'sidecar');
  assert.equal(viaBinding.log, 'sidecar');
  const plain = pim.graphImport('file:out.edn', { store: 'edn:plain.edn', cwd: dir });
  assert.equal(plain.log, 'inline');
  assert.match(fs.readFileSync(path.join(dir, 'bin.edn'), 'utf8'), /:log :sidecar/);
});

test('a refused graphExport carries code, details and exitCode as fields', (t) => {
  const dir = tempDir(t, 'refused');
  prepare(dir);
  const opts = { store: 'edn:store.edn', cwd: dir };
  pim.graphExport('file:out.edn', opts);
  let err;
  try {
    pim.graphExport('file:out.edn', opts);
  } catch (e) {
    err = e;
  }
  assert.ok(err instanceof Error);
  assert.equal(err.code, 'conflict');
  assert.equal(err.exitCode, 4);
  assert.deepEqual(err.details, {});
  assert.match(err.message, /^\[conflict\] .*destination_not_empty/);
  const c = cli(dir, ['graph', 'export', 'file:out.edn']);
  assert.equal(c.error.code, err.code);
  assert.deepEqual(c.error.details, err.details);
  assert.throws(() => pim.graphExport('out.edn', opts), (e) => e.code === 'invalid_args' && e.exitCode === 2);
  assert.throws(() => pim.prime({ stor: 'x' }), (e) => e.code === 'invalid_args');
});
