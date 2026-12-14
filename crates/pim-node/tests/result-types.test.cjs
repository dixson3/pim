// The generated result types against docs/contract/data.schema.json and real
// output (issue #11):
//
// - the committed dts-header.d.ts is what scripts/gen_result_types.py writes;
// - every method of `Pim`, `ReadSession` and `PimStore` and every exported
//   function in index.d.ts is typed from `x-operations` or listed in
//   `x-untyped`, no other one returns `any`, and each typed one names exactly
//   the Node definition the table assigns it;
// - one operation of each family on an `edn:` store returns exactly the keys
//   its definition lists.
//
// The receipt and the Ladybug store identity variant are not reachable on
// `edn:`; crates/pim-py/tests/test_data_schema.py validates them, and both
// bindings return the same pim-embed value for them.
//
// Author: James Dixson (dixson3). License: MIT.
const { test } = require('node:test');
const assert = require('node:assert/strict');
const { spawnSync } = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const pim = require('../pim.node');
const { Pim, PimStore } = pim;

const ROOT = path.resolve(__dirname, '..', '..', '..');
const SCHEMA = JSON.parse(fs.readFileSync(path.join(ROOT, 'docs/contract/data.schema.json'), 'utf8'));
const DEFS = SCHEMA.$defs;
const DTS = fs.readFileSync(path.join(__dirname, '..', 'index.d.ts'), 'utf8');
const FORMS = Object.entries(SCHEMA['x-operations']).flatMap(([op, row]) => row.node.map((f) => ({ op, ...f })));
const UNTYPED = new Set(SCHEMA['x-untyped'].map((u) => u.node).filter(Boolean));

const returnType = (f) => `${f.definition}${f.array ? '[]' : ''}${f.nullable ? ' | null' : ''}`;

test('the committed dts header is current', () => {
  const script = path.join(ROOT, 'scripts', 'gen_result_types.py');
  const r = spawnSync('uv', ['run', '--no-project', script, 'typescript', '--check'], { encoding: 'utf8' });
  if (r.error && r.error.code === 'ENOENT') {
    assert.fail('`uv` is not on PATH: this test runs `uv run scripts/gen_result_types.py typescript --check`. Install uv (https://docs.astral.sh/uv/).');
  }
  assert.ifError(r.error);
  assert.equal(r.status, 0, r.stderr || 'run `uv run scripts/gen_result_types.py typescript`');
  const header = fs.readFileSync(path.join(__dirname, '..', 'dts-header.d.ts'), 'utf8');
  assert.ok(DTS.startsWith(header), 'index.d.ts does not start with dts-header.d.ts: run `npm --prefix crates/pim-node run build:debug`');
});

/** `{ "Class.member" | "fn": returnType }` for the declared classes and functions. */
function declared() {
  const out = new Map();
  const overloads = new Map();
  let owner = null;
  let iface = null;
  for (const line of DTS.split('\n')) {
    let m;
    if ((m = /^export declare class (\w+)/.exec(line))) owner = m[1];
    else if ((m = /^export interface (Pim|ReadSession|PimStore) \{/.exec(line))) iface = m[1];
    else if (line.startsWith('}')) owner = iface = null;
    else if ((m = /^export declare function (\w+)\((.*)\): (.+)$/.exec(line))) out.set(m[1], m[3]);
    else if ((m = /^ {2}(static |get )?(\w+)\((.*)\): (.+)$/.exec(line))) {
      if (owner && m[1] !== 'static ') out.set(`${owner}.${m[2]}`, m[4]);
      else if (iface) overloads.set(`${iface}.${m[2]}(${m[3]})`, m[4]);
    }
  }
  return { members: out, overloads };
}

test('every declared method is typed from the table or listed untyped', () => {
  const { members } = declared();
  assert.ok(members.size > 60, `parsed only ${members.size} members`);
  const typed = new Set(FORMS.map((f) => f.method));
  const leftOut = [...members.keys()].filter((n) => !typed.has(n) && !UNTYPED.has(n));
  assert.deepEqual(leftOut, [], 'members neither in x-operations nor in x-untyped');
  const anyButNotUntyped = [...members].filter(([n, t]) => /\bany\b/.test(t) && !UNTYPED.has(n)).map(([n]) => n);
  assert.deepEqual(anyButNotUntyped, [], 'members returning any that x-untyped does not list');
  const unknown = [...typed, ...UNTYPED].filter((n) => !members.has(n));
  assert.deepEqual(unknown, [], 'table names that index.d.ts does not declare');
});

test('each typed method names exactly its table definition', () => {
  const { members, overloads } = declared();
  for (const f of FORMS) {
    if (f.argument) {
      const [[param, value]] = Object.entries(f.argument);
      const hit = [...overloads].find(([sig]) => sig.startsWith(`${f.method}(${param}: ${JSON.stringify(value)},`));
      assert.ok(hit, `${f.method} has no overload for ${param} ${value}`);
      assert.equal(hit[1], returnType(f), `${f.method}(${value}) overload`);
    } else {
      assert.equal(members.get(f.method), returnType(f), `${f.method} (${f.op})`);
    }
  }
});

function tempDir(t) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'pim-node-types-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  return dir;
}

/** The value's keys are its definition's: every required key, nothing unlisted. */
function assertKeys(value, definition, what) {
  const def = DEFS[definition];
  assert.ok(def && def.properties, `${definition} is not an object definition`);
  const keys = Object.keys(value).sort();
  const missing = (def.required || []).filter((k) => !keys.includes(k));
  assert.deepEqual(missing, [], `${what}: required keys of ${definition} missing`);
  if (def.additionalProperties !== true) {
    const extra = keys.filter((k) => !(k in def.properties));
    assert.deepEqual(extra, [], `${what}: keys ${definition} does not list`);
  }
}

test('one operation of each family on edn: returns its definition keys', (t) => {
  const cwd = tempDir(t);
  const p = Pim.open('edn:work.edn', 'work', { cwd, create: true, actor: 'tester' });
  const a = p.nodeCreate({ kind: 'task', 'prop-str': ['title=a'], label: ['x'] });
  assertKeys(a, 'NodeResult', 'nodeCreate');
  assertKeys(a.node, 'StatusNodeRecord', 'nodeCreate .node');
  assert.equal(a.app, null);
  const b = p.nodeCreate({ kind: 'task' }).node.id;
  const listed = p.nodeList();
  assertKeys(listed, 'NodeListResult', 'nodeList');
  const edge = p.edgeAdd({ from: a.node.id, to: b, type: 'relates' });
  assertKeys(edge, 'EdgeAddResult', 'edgeAdd');
  assertKeys(edge.edge, 'EdgeView', 'edgeAdd .edge');
  assertKeys(p.edgeList({ id: a.node.id }), 'EdgeListResult', 'edgeList');
  assertKeys(p.edgeRm({ from: a.node.id, edge: edge.edge.id }), 'EdgeRmResult', 'edgeRm');
  const labelled = p.labelAdd({ id: a.node.id, label: 'l' });
  assertKeys(labelled, 'PlainNodeResult', 'labelAdd');
  assertKeys(labelled.node, 'NodeRecord', 'labelAdd .node');
  assertKeys(p.comment({ id: a.node.id, text: 'hi' }), 'PlainNodeResult', 'comment');
  const ref = p.refAdd({ node: a.node.id, kind: 'url', target: 'https://example.org' });
  assertKeys(ref, 'RefResult', 'refAdd');
  assertKeys(ref.added, 'RefRecord', 'refAdd .added');
  assertKeys(p.refList({ node: a.node.id }), 'RefResult', 'refList');
  const session = p.readSession();
  assertKeys(session.refShow({ node: a.node.id, reference: ref.added.id }), 'RefRecord', 'ReadSession.refShow');
  assertKeys(p.refRm({ node: a.node.id, reference: ref.added.id }), 'RefResult', 'refRm');
  assertKeys(p.storeIdentity(), 'StoreIdentityEdn', 'storeIdentity');
  assert.equal(p.lastCommand(), null, 'edn: issues no receipt');

  assert.throws(() => p.nodeShow({ id: 'f'.repeat(64) }));
  const error = p.lastError();
  assertKeys(error, 'ErrorNode', 'lastError');
  assert.deepEqual(error.details, {});

  p.init(cwd, 'issue');
  const ready = p.builtin('readiness', { explain: true });
  assertKeys(ready, 'ReadinessResult', 'builtin readiness');
  assertKeys(p.readSession().readiness(), 'ReadinessResult', 'ReadSession.readiness');
  assertKeys(pim.status(), 'StatusResult', 'status');
});

test('the low-level store on edn: returns the apply report and plain nodes', (t) => {
  const dir = tempDir(t);
  const st = PimStore.open(`edn:${path.join(dir, 's.edn')}`);
  const report = st.apply([{ op: { op: 'create', kind: 'k', props: { a: 1 } } }]);
  assertKeys(report, 'ApplyResult', 'PimStore.apply');
  assertKeys(st.get(report.created[0]), 'NodeRecord', 'PimStore.get');
  for (const n of st.query({ kind: 'k' })) assertKeys(n, 'NodeRecord', 'PimStore.query');
  st.close();
});
