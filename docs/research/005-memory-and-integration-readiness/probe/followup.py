# /// script
# requires-python = ">=3.14"
# ///
"""Finish owner restart/export checks for an existing disposable probe run."""
import json
import os
import subprocess
import sys
import time
from pathlib import Path

log = Path(sys.argv[1]).resolve()
try:
    result = json.loads((log / 'results.json').read_text())
except (OSError, ValueError) as error:
    raise SystemExit(f'Cannot read probe results: {error}') from error
root = Path(result['root'])
assert '/integration-candidates/journal-authority-16c69e269889/probe/run-' in str(root)
env = os.environ.copy()
env.update(result['env_overrides'])
cli = '/Users/james/.local/state/pim/integration-candidates/journal-authority-16c69e269889/cli/pim-cli/bin/pim'
rows = []
start = time.monotonic()

def run(label, argv):
    assert time.monotonic() - start < 480
    t = time.monotonic()
    p = subprocess.run(argv, cwd=root, env=env, capture_output=True, text=True, timeout=60)
    rows.append({'label':label, 'argv':argv, 'seconds':time.monotonic()-t, 'returncode':p.returncode})
    (log / f'{label}.stdout').write_text(p.stdout)
    (log / f'{label}.stderr').write_text(p.stderr)
    (log / 'followup-commands.json').write_text(json.dumps(rows, indent=2))
    print(json.dumps({'label':label,'seconds':rows[-1]['seconds'],'returncode':p.returncode}), flush=True)
    assert p.returncode == 0, label
    return p.stdout

stores = [('plan',root/'workspace/plan.db'),('process',root/'workspace/processes/two-task.db')]
try:
    for name, store in stores:
        run('orderly-stop-'+name, [cli,'--json','owner','stop','--store-dir',str(store)])
    run('owner-restart-status', ['uv','run','/Users/james/.agents/skills/momotron/scripts/momotron.py','pim','status',str(root/'workspace'),'--project',str(root),'--set','backend=pim'])
    run('frozen-provenance', ['uv','run','/Users/james/.agents/skills/momotron/scripts/momotron.py','pim','provenance',str(root/'workspace'),'--project',str(root),'--set','backend=pim'])
    for name, store in stores:
        exported = root / (name + '-export.edn')
        run('export-'+name,[cli,'--json','doc','export',str(store),'--frozen','--out',str(exported)])
        run('reload-'+name,[cli,'--json','doc','show',str(exported)])
        run('native-show-'+name,[cli,'--json','doc','show',str(store),'--frozen'])
    result['followup_result'] = 'restart-export-reload-pass'
except Exception as e:
    result['followup_result'] = 'blocked: ' + str(e)
finally:
    for name, store in stores:
        run('final-stop-'+name,[cli,'--json','owner','stop','--store-dir',str(store)])
        run('final-status-'+name,[cli,'--json','owner','status','--store-dir',str(store)])
    result['followup_seconds'] = time.monotonic()-start
    (log/'followup-results.json').write_text(json.dumps(result,indent=2))
