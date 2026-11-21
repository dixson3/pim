# /// script
# requires-python = ">=3.14"
# ///
"""Bounded disposable integration probe. Author: James Dixson (dixson3)."""
import json
import os
import subprocess
import tempfile
import time
import uuid
from pathlib import Path
from typing import Any

CANDIDATE = Path('/Users/james/.local/state/pim/integration-candidates/journal-authority-16c69e269889')
OUT = Path(__file__).resolve().parent
ROOT = CANDIDATE / 'probe' / ('run-' + uuid.uuid4().hex[:8])
ROOT.mkdir(parents=True)
LOG = OUT / ROOT.name
LOG.mkdir()
RUNTIME = Path(tempfile.mkdtemp(prefix='pim-probe-', dir='/tmp'))
ENV = os.environ.copy()
ENV.update(PYTHONPATH=str(CANDIDATE / 'site'), MOMOTRON_PIM_SITE=str(CANDIDATE / 'site'), PIM_OWNER_RUNTIME_DIR=str(RUNTIME), PIM_OWNER_STATE_DIR=str(ROOT / 'state'), XDG_CONFIG_HOME=str(ROOT / 'config'), PYTHONDONTWRITEBYTECODE='1', UV_PYTHON='3.14')
CLI = str(CANDIDATE / 'cli/pim-cli/bin/pim')
MOMO = ['uv', 'run', '/Users/james/.agents/skills/momotron/scripts/momotron.py']
START = time.monotonic()
ROWS = []

def run(label, argv, allowed=(0,)) -> Any:
    remaining = 540 - (time.monotonic() - START)
    if remaining <= 0:
        raise RuntimeError('overall execution budget exhausted (60s reserved for cleanup)')
    t = time.monotonic()
    try:
        p = subprocess.run(argv, cwd=ROOT, env=ENV, capture_output=True, text=True, timeout=min(60, remaining))
        stdout, stderr, rc = p.stdout, p.stderr, p.returncode
    except subprocess.TimeoutExpired as e:
        stdout, stderr, rc = e.stdout or b'', e.stderr or b'', 'timeout'
        stdout = stdout.decode(errors='replace') if isinstance(stdout, bytes) else stdout
        stderr = stderr.decode(errors='replace') if isinstance(stderr, bytes) else stderr
    row = {'label': label, 'argv': argv, 'cwd': str(ROOT), 'seconds': time.monotonic()-t, 'returncode': rc}
    ROWS.append(row)
    (LOG / f'{label}.stdout').write_text(stdout)
    (LOG / f'{label}.stderr').write_text(stderr)
    (LOG / 'commands.json').write_text(json.dumps(ROWS, indent=2))
    print(json.dumps({'label': label, 'seconds': row['seconds'], 'returncode': rc}), flush=True)
    if rc not in allowed:
        raise RuntimeError(f'{label}: return code {rc}; see preserved stdout/stderr')
    try:
        return json.loads(stdout)
    except json.JSONDecodeError:
        return stdout

if __name__ == '__main__':
    result: dict[str, Any] = {'root': str(ROOT), 'log': str(LOG), 'env_overrides': {k:ENV[k] for k in ['PYTHONPATH','MOMOTRON_PIM_SITE','PIM_OWNER_RUNTIME_DIR','PIM_OWNER_STATE_DIR','XDG_CONFIG_HOME','PYTHONDONTWRITEBYTECODE','UV_PYTHON']}}
    try:
        run('cli-help', [CLI, '--help'])
        run('owner-help', [CLI, 'owner', '--help'])
        run('owner-stop-help', [CLI, 'owner', 'stop', '--help'])
        run('doc-help', [CLI, 'doc', '--help'])
        run('binding', MOMO + ['pim','binding',str(CANDIDATE)])
        plan = ROOT / 'plan.edn'
        process_dir = ROOT / 'two-task'
        process_dir.mkdir()
        plan.write_text('(pim {:format :pim/document :version 1 :role :definition :id "probe"}\n (namespace probe {:app issue}\n  (issue work {:title "Two dependent tasks" :status :open :process "two-task"})))\n')
        (process_dir / 'process.edn').write_text('(pim {:format :pim/document :version 1 :role :definition :id "two-task"}\n (namespace two-task {:app process}\n  (process two-task {:title "Probe"}\n   (start s)\n   (task first {:title "First" :executor {:kind :agent :role "worker"}})\n   (task second {:title "Second" :executor {:kind :agent :role "worker"}})\n   (end e)\n   (sequence-flow f1 s first) (sequence-flow f2 first second) (sequence-flow f3 second e))))\n')
        ws = ROOT / 'workspace'
        def momo(label, action, target=ws, extra=()):
            return run(label, MOMO + ['pim', action, str(target), '--project', str(ROOT), '--set', 'backend=pim', *extra], allowed=(0,10,12))
        momo('init', 'init', plan, ['--out', str(ws), '--process-dir', f'two-task={process_dir}'])
        momo('ready', 'ready')
        first = momo('claim-first', 'next')
        assert first['result'] == 'work-ready' and first['node'] == 'work/first', first
        momo('reopen-status', 'status')
        resumed = momo('reopen-next', 'next')
        assert resumed['resumed'] and resumed['attempt'] == first['attempt'], resumed
        assert resumed['packet']['run'] == first['packet']['run']
        for name, packet in [('first', first), ('second', None)]:
            if packet is None:
                momo('freeze', 'freeze')
                frozen = momo('frozen-reopen-status', 'status')
                assert frozen['mode'] == 'frozen', frozen
                packet = momo('claim-second', 'next')
                assert packet['result'] == 'work-ready' and packet['node'] == 'work/second', packet
            result_file = ROOT / f'{name}-result.json'
            result_file.write_text(json.dumps({'status':'succeeded','summary':f'probe {name}','outputs':{'node':name},'artifacts':[]}))
            momo(f'submit-{name}', 'submit', extra=['--attempt', packet['attempt'], '--result', str(result_file)])
        done = momo('finish', 'next')
        assert done['result'] == 'completed', done
        momo('completed-status', 'status')
        for name, store in [('plan', ws/'plan.db'), ('process', ws/'processes/two-task.db')]:
            run('restart-stop-' + name, [CLI, '--json', 'owner', 'stop', '--store-dir', str(store)])
        momo('owner-restart-status', 'status')
        momo('frozen-provenance', 'provenance')
        for name, store in [('plan', ws/'plan.db'), ('process', ws/'processes/two-task.db')]:
            exported = ROOT / (name + '-export.edn')
            run('export-'+name, [CLI, '--json', 'doc', 'export', str(store), '--frozen', '--out', str(exported)])
            reloaded = run('reload-'+name, [CLI, '--json', 'doc', 'show', str(exported)])
            native = run('native-show-'+name, [CLI, '--json', 'doc', 'show', str(store), '--frozen'])
            assert reloaded == native, f'{name}: exported document summary changed'
        result['result'] = 'pass'
    except Exception as e:
        result.update(result='blocked', error=str(e))
    finally:
        cleanup = []
        for store in [ROOT/'workspace/plan.db', ROOT/'workspace/processes/two-task.db']:
            if not store.is_dir():
                continue
            try:
                cleanup.append(run('stop-' + store.parent.name, [CLI, '--json', 'owner', 'stop', '--store-dir', str(store)]))
                stopped = run('stopped-' + store.parent.name, [CLI, '--json', 'owner', 'status', '--store-dir', str(store)])
                assert stopped['data']['state'] == 'stopped', stopped
            except Exception as e:
                cleanup.append({'error': str(e)})
                result.update(result='blocked', error='owner cleanup failed: ' + str(e))
        result['cleanup'] = cleanup
        result['runtime'] = str(RUNTIME)
        result['elapsed_seconds'] = time.monotonic()-START
        (LOG/'results.json').write_text(json.dumps(result, indent=2))
        print(json.dumps(result), flush=True)
