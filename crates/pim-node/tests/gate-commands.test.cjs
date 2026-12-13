// Gate-command policy (issue #96) through the Node binding: a handle opened
// without `gateCommands` never spawns a gate command.
//
// Author: James Dixson (`dixson3`). License: MIT.

const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { Pim } = require('..');

function setup(t, store, opts = {}) {
  const cwd = fs.mkdtempSync(path.join(os.tmpdir(), 'pim-node-gate-'));
  t.after(() => fs.rmSync(cwd, { recursive: true, force: true }));
  const pim = Pim.open(store, 'work', { cwd, create: true, actor: 'tester', ...opts });
  pim.init(cwd, 'issue');
  return { cwd, pim };
}

const touch = file => `touch '${file}'`;

function commandGate(pim, conditions) {
  const spec = {
    composition: { mode: 'all' },
    conditions: Object.entries(conditions).map(([id, command]) => ({ id, kind: 'command', command })),
  };
  return pim.nodeCreate({ kind: 'gate', prop: [`gate=${JSON.stringify(spec)}`], 'prop-str': ['title=g'] }).node.id;
}

for (const store of ['ladybug-memory:', 'edn:work.edn']) {
  test(`gate commands are refused by default (${store})`, t => {
    const { cwd, pim } = setup(t, store);
    const a = path.join(cwd, 'a');
    const b = path.join(cwd, 'b');
    const g = commandGate(pim, { a: touch(a), b: touch(b) });

    // Explicit run: a plain `[code] message`, details on lastError().
    for (const call of [
      () => pim.builtin('gate.resolve', { gate: g, run: true }),
      () => pim.run('resolve', { gate: g, run: true }),
    ]) {
      assert.throws(call, /^Error: \[unsupported\] /);
      const err = pim.lastError();
      assert.equal(err.code, 'unsupported');
      assert.equal(err.details.reason, 'gate_command_refused');
      assert.equal(err.details.gate, g);
      assert.equal(err.details.alias, null);
      assert.deepEqual(err.details.commands.map(c => [c.condition, c.command]), [['a', touch(a)], ['b', touch(b)]]);
    }

    // Implicit path: returns normally after checking the gate.
    for (const call of [() => pim.builtin('gate.resolve', { gate: g }), () => pim.run('resolve', { gate: g })]) {
      const v = call();
      assert.deepEqual(v.recorded, []);
      assert.equal(v.closed_now, false);
      assert.deepEqual(v.commands_not_run.map(c => c.condition), ['a', 'b']);
    }
    const shown = pim.builtin('gate.show', { gate: g });
    assert.equal(shown.closed, false);
    assert.equal(shown.satisfied, false);
    assert.equal(fs.existsSync(a), false);
    assert.equal(fs.existsSync(b), false);
  });
}

test('gateCommands: true executes on both paths', t => {
  const { cwd, pim } = setup(t, 'ladybug-memory:', { gateCommands: true });
  const a = path.join(cwd, 'a');
  const b = path.join(cwd, 'b');
  assert.equal(pim.run('resolve', { gate: commandGate(pim, { a: touch(a) }), run: true }).closed_now, true);
  const v = pim.builtin('gate.resolve', { gate: commandGate(pim, { b: touch(b) }) });
  assert.equal(v.closed_now, true);
  assert.equal('commands_not_run' in v, false);
  assert.ok(fs.existsSync(a));
  assert.ok(fs.existsSync(b));
});

test('a read session cannot reach gate.resolve', t => {
  const { pim } = setup(t, 'edn:work.edn', { gateCommands: true });
  const session = pim.readSession();
  assert.equal(session.builtin, undefined);
  assert.equal(session.run, undefined);
});
