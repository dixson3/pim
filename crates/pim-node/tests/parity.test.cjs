// The consumer-contract parity fixture through the Node binding (ADR 0020).
//
// docs/contract/parity.scenario.json is driven with the Node `Pim` API, op
// for op as crates/pim-py/tests/test_parity.py drives it with Python. The
// recorded answers must equal docs/contract/parity.expected.json, the
// transcript the CLI driver (crates/pim-cli/tests/parity_cli.rs) produces:
// on an `edn:` store, whose queries are then replayed on `offline:`, and on a
// `ladybug:` store served by its owner.
//
// The Ladybug leg needs the verified owner bundle beside the addon, which a
// debug napi build does not place. The setup builds it here: `cargo build -p
// pim-owner --bin pim-owner` (and `cargo build -p pim-cli`, for the CLI the
// capability test compares against), then copies the addon (`../pim.node`, from `npm
// run build:debug` or `npm run build`) and the owner into a temporary
// directory with the manifest the owner's `manifest` subcommand prints, and
// loads the addon from there, so nothing is written beside crates/pim-node.
// Owners run with private, short runtime and state directories and every
// owner this file starts is stopped at the end. A step that cannot run fails
// the test; nothing is skipped.
//
// Node `Pim` has no `close()`: at a disconnect the driver drops its handle
// references and, on Ladybug, kills the owner (SIGKILL) and opens new
// handles. Unlike the Python driver, the dropped handles may still be alive
// until garbage collection.
//
// Author: James Dixson (dixson3). License: MIT.
const { test, before, after } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');

const ROOT = path.resolve(__dirname, '../../..');
const SCENARIO = JSON.parse(fs.readFileSync(path.join(ROOT, 'docs/contract/parity.scenario.json'), 'utf8'));
const EXPECTED = JSON.parse(fs.readFileSync(path.join(ROOT, 'docs/contract/parity.expected.json'), 'utf8'));
const CLI = path.join(ROOT, 'target/debug/pim');

// Private, short owner runtime and state directories (Unix socket paths are bounded).
const OWNER_BASE = fs.mkdtempSync('/tmp/pim-nt-');
for (const d of ['rt', 'st']) fs.mkdirSync(path.join(OWNER_BASE, d), { mode: 0o700 });
process.env.PIM_OWNER_RUNTIME_DIR = path.join(OWNER_BASE, 'rt');
process.env.PIM_OWNER_STATE_DIR = path.join(OWNER_BASE, 'st');

let pim; // the addon, loaded from the bundle directory in `before`
let OWNER; // the bundled pim-owner beside it
const ownedStores = new Set();

/** Stop the owner serving `store`, if this file started one (idempotent). */
function stopOwner(store) {
  if (OWNER && ownedStores.delete(store)) {
    const r = spawnSync(OWNER, ['stop', '--store-dir', store], { encoding: 'utf8', timeout: 60000 });
    assert.equal(r.error, undefined, `pim-owner stop ${store}: ${r.error}`);
    assert.equal(r.status, 0, `pim-owner stop ${store} exited ${r.status}:\n${r.stdout}${r.stderr}`);
  }
}

/** `pim-owner status` for `store` (never starts one): `running` or `stopped`. */
function ownerState(store) {
  const env = JSON.parse(run(OWNER, ['status', '--store-dir', store]));
  assert.ok(env.ok, `pim-owner status ${store}: ${JSON.stringify(env.error)}`);
  return env.data.state;
}

function run(cmd, args, opts = {}) {
  const r = spawnSync(cmd, args, { encoding: 'utf8', ...opts });
  if (r.error) throw new Error(`${cmd} ${args.join(' ')}: ${r.error.message}`);
  if (r.status !== 0) throw new Error(`${cmd} ${args.join(' ')} exited ${r.status}:\n${r.stderr}`);
  return r.stdout;
}

before(() => {
  const addon = path.resolve(__dirname, '../pim.node');
  assert.ok(fs.existsSync(addon), `${addon} is missing: run npm --prefix crates/pim-node run build:debug`);
  run('cargo', ['build', '-q', '-p', 'pim-owner', '--bin', 'pim-owner'], { cwd: ROOT, stdio: ['ignore', 'pipe', 'pipe'] });
  run('cargo', ['build', '-q', '-p', 'pim-cli'], { cwd: ROOT, stdio: ['ignore', 'pipe', 'pipe'] });
  const bundle = path.join(OWNER_BASE, 'addon');
  fs.mkdirSync(bundle);
  fs.copyFileSync(addon, path.join(bundle, 'pim.node'));
  OWNER = path.join(bundle, 'pim-owner');
  fs.copyFileSync(path.join(ROOT, 'target/debug/pim-owner'), OWNER);
  fs.chmodSync(OWNER, 0o755);
  const env = JSON.parse(run(OWNER, ['manifest']));
  assert.ok(env.ok, `pim-owner manifest failed: ${JSON.stringify(env)}`);
  fs.writeFileSync(path.join(bundle, 'pim-owner.manifest.json'), `${JSON.stringify(env.data, null, 2)}\n`);
  pim = require(path.join(bundle, 'pim.node'));
});

after(() => {
  for (const store of [...ownedStores]) stopOwner(store);
  fs.rmSync(OWNER_BASE, { recursive: true, force: true });
});

/** `a.b.0.c`; `*` maps over an array, `#` is an array's length. */
function get(v, p) {
  const walk = (v, parts) => {
    if (parts.length === 0) return v === undefined ? null : v;
    const [h, ...rest] = parts;
    if (h === '*') return (Array.isArray(v) ? v : []).map((x) => walk(x, rest));
    if (h === '#') return Array.isArray(v) ? v.length : 0;
    if (/^\d+$/.test(h)) return walk(Array.isArray(v) && Number(h) < v.length ? v[Number(h)] : null, rest);
    return walk(v && typeof v === 'object' && !Array.isArray(v) ? v[h] : null, rest);
  };
  return walk(v, p.split('.'));
}

const subst = (s, vars) => Object.entries(vars).reduce((acc, [k, v]) => acc.split('${' + k + '}').join(v), s);

class Driver {
  constructor(tmp, backend, storePath) {
    this.tmp = tmp;
    this.backend = backend;
    this.storeDir = storePath;
    this.store = `${backend}:${storePath}`;
    this.handles = new Map();
  }

  handle(ns) {
    if (!this.handles.has(ns)) {
      const opts = { actor: 'lead', create: this.backend !== 'offline', cwd: this.tmp };
      this.handles.set(ns, pim.Pim.open(this.store, ns, opts));
    }
    return this.handles.get(ns);
  }

  close() {
    // Drop every reference; Node frees the native handles at garbage collection.
    this.handles.clear();
  }

  disconnect() {
    this.close();
    if (this.backend === 'edn') return;
    const status = JSON.parse(run(OWNER, ['status', '--store-dir', this.storeDir]));
    const pid = status.data.endpoint.pid;
    process.kill(pid, 'SIGKILL');
    for (let i = 0; i < 200; i++) {
      try {
        process.kill(pid, 0);
      } catch {
        return;
      }
      spawnSync('sleep', ['0.025']);
    }
    assert.fail(`owner ${pid} did not exit`);
  }

  call(step, vars) {
    const s = (k) => subst(step[k] ?? '', vars);
    const op = step.op;
    if (op === 'capabilities') {
      const args = {};
      if (step.require_contract != null) args['require-contract'] = step.require_contract;
      if (step.require && step.require.length) args.require = step.require;
      return [true, pim.capabilities(args)];
    }
    const h = this.handle(s('ns'));
    try {
      if (op === 'init') return [true, h.init(this.tmp, s('app'))];
      if (op === 'mount') return [true, h.graphMount({ file: s('file'), as: s('as') })];
      if (op === 'guard') {
        if (step.sub === 'enable') return [true, h.guardEnable({ id: s('id') })];
        if (step.sub === 'seal') {
          const args = { id: s('id'), hook: step.hooks ?? [], none: false };
          if (step.plan != null) args.plan = step.plan;
          return [true, h.guardSeal(args)];
        }
        return [true, h.guardShow({ id: s('id') })];
      }
      if (op === 'node_show') return [true, h.nodeShow({ id: s('id') })];
      if (op === 'cmd') {
        const args = Object.fromEntries(
          (step.args ?? []).map((a) => [a[0], typeof a[1] === 'string' ? subst(a[1], vars) : a[1]]),
        );
        return [true, h.run(step.command, args, step.by ?? undefined)];
      }
    } catch (e) {
      const err = h.lastError();
      assert.ok(err, `${step.name}: ${e.message} left no lastError()`);
      return [false, { code: err.code, message: err.message, details: err.details }];
    }
    assert.fail(`unknown op ${op}`);
  }

  runSnapshot(step, vars) {
    if ('unchanged_run' in step) {
      return this.handle(step.ns).run('run', { op: 'show', target: subst(step.unchanged_run, vars) });
    }
    return null;
  }

  drive(steps, vars) {
    const transcript = [];
    for (const step of steps) {
      const name = step.name;
      if (step.op === 'disconnect') {
        this.disconnect();
        transcript.push({ name, ok: true });
        continue;
      }
      const before = this.runSnapshot(step, vars);
      const [ok, v] = this.call(step, vars);
      assert.deepEqual(this.runSnapshot(step, vars), before, `${name}: run state changed`);
      if ('error' in step) {
        assert.ok(!ok, `${name}: expected ${JSON.stringify(step.error)}, got ${JSON.stringify(v)}`);
        if (typeof step.error === 'object') {
          const error = { code: v.code, details: v.details };
          assert.deepEqual(error, step.error, `${name}: ${JSON.stringify(v)}`);
          transcript.push({ name, ok: false, error });
          continue;
        }
        assert.ok(v.message.includes(step.error), `${name}: ${JSON.stringify(v)}`);
        transcript.push({ name, ok: false, code: v.code, error: step.error });
        continue;
      }
      assert.ok(ok, `${name}: ${JSON.stringify(v)}`);
      for (const [k, p] of Object.entries(step.save ?? {})) {
        vars[k] = get(v, p);
        assert.equal(typeof vars[k], 'string', `${name}: ${p} is ${JSON.stringify(vars[k])}`);
      }
      for (const [p, want] of Object.entries(step.expect ?? {})) {
        assert.deepEqual(get(v, p), subst(want, vars), `${name}: ${p}`);
      }
      const values = Object.fromEntries((step.record ?? []).map((p) => [p, get(v, p)]));
      transcript.push({ name, ok: true, values });
    }
    return transcript;
  }
}

/** Compare step by step, so a difference names its step. */
function sameTranscript(got, want, leg) {
  assert.equal(got.length, want.length, `${leg}: transcript length`);
  got.forEach((g, i) => assert.deepEqual(g, want[i], `${leg}: step ${i} (${want[i].name})`));
}

function tempDir(t, tag) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), `pim-node-parity-${tag}-`));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  return dir;
}

for (const backend of ['edn', 'ladybug']) {
  test(`the parity scenario on ${backend}: matches the CLI transcript`, (t) => {
    const tmp = tempDir(t, backend);
    fs.copyFileSync(path.join(ROOT, SCENARIO.definition), path.join(tmp, 'rounds.edn'));
    const source = path.join(tmp, backend === 'edn' ? 'store.edn' : 'store');
    if (backend === 'ladybug') ownedStores.add(source);
    const d = new Driver(tmp, backend, source);
    const vars = {};
    let queries;
    try {
      const steps = d.drive(SCENARIO.steps, vars);
      queries = d.drive(SCENARIO.queries, vars);
      sameTranscript([...steps, ...queries], EXPECTED, backend);
    } finally {
      d.close();
      // Before the temporary directory goes: `stop` needs the store directory.
      stopOwner(source);
    }
    if (backend === 'edn') {
      const offline = new Driver(tmp, 'offline', source);
      sameTranscript(offline.drive(SCENARIO.queries, { ...vars }), queries, 'offline');
      offline.close();
    }
  });
}

test('prime and graphExport on a ladybug: store start the bundled owner', (t) => {
  const tmp = tempDir(t, 'module');
  const store = path.join(tmp, 'store');
  const uri = `ladybug:${store}`;
  ownedStores.add(store);
  try {
    const p = pim.Pim.open(uri, 'work', { actor: 'parity', create: true, cwd: tmp });
    p.init(tmp, 'issue');
    p.nodeCreate({ kind: 'task', 'prop-str': ['title=t'] });
    // With the handle's owner stopped, the module functions must start the
    // bundled one themselves.
    stopOwner(store);
    ownedStores.add(store);
    assert.equal(ownerState(store), 'stopped');
    const primed = pim.prime({ store: uri, namespace: 'work', cwd: tmp });
    assert.equal(primed.version, require('../package.json').version);
    assert.equal(ownerState(store), 'running');
    const exported = pim.graphExport('file:out.edn', { store: uri, cwd: tmp });
    assert.ok(exported.store_id);
    assert.equal(exported.store_id, p.storeIdentity().store_id);
    assert.ok(fs.existsSync(path.join(tmp, 'out.edn')));
  } finally {
    stopOwner(store);
  }
});

test('the capability manifest is identical to the CLI', () => {
  assert.ok(fs.existsSync(CLI), `${CLI} is not built (cargo build -p pim-cli)`);
  const out = JSON.parse(run(CLI, ['--json', 'capabilities']));
  assert.deepEqual(pim.capabilities(), out.data);
});
