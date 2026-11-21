# Copyright (c) 2026 James Dixson. MIT License.
"""Drive the approved journal-authority plan with separate pi ACPX roles."""
import fcntl
import json
import os
from pathlib import Path
import subprocess
import time

ROOT = Path('/Users/james/workspace/dixson3/pim')
REPO = Path('/Users/james/workspace/dixson3/pim-ladybugdb-option-b')
BUNDLE = ROOT / 'docs/plans/ladybugdb-journal-authority'
RUNTIME = Path(__file__).resolve().parent
os.environ['PATH'] = str(RUNTIME / 'bin') + os.pathsep + os.environ.get('PATH', '')
MOMO = ['uv', 'run', '/Users/james/.agents/skills/momotron/scripts/momotron.py']
controller = {'argv': ['uv', 'run', str(RUNTIME / 'controller.py'), '{packet}'], 'timeout': 900}
worker = {'agent': 'pi', 'model': 'magpie/claude/claude-opus-5-5', 'timeout': 14400, 'permission': 'approve-all'}
command = MOMO + ['run', str(BUNDLE), '--project', str(ROOT), '--bind', f'source={ROOT}', '--bind', f'repo={REPO}', '--bind', f'predecessor={ROOT / "docs/plans/ladybugdb-wal-recovery-amendment"}', '--bind', f'repair={ROOT / "docs/plans/ladybugdb-query-memory-repair"}', '--bind', f'original={ROOT / "docs/plans/ladybugdb-option-b"}', '--adapter', 'acpx', '--controller', 'agent', '--max-steps', '1', '--set', 'acpx=' + json.dumps(worker), '--set', 'command_adapter=' + json.dumps(controller)]


def commit_bookkeeping():
    paths = [BUNDLE / name for name in ('log.md', 'index.md', 'execution/state.json')]
    paths += sorted((BUNDLE / 'execution/blobs').rglob('*.json'))
    for name in ('packet.json', 'result.json', 'decision.json', 'controller-packet.json'):
        paths += sorted((BUNDLE / 'execution/attempts').glob('*/' + name))
    relative = [str(p.relative_to(ROOT)) for p in paths if p.is_file()]
    subprocess.run(['git', 'add', '--', *relative], cwd=ROOT, check=True, capture_output=True)
    diff = subprocess.run(['git', 'diff', '--cached', '--quiet', '--', *relative], cwd=ROOT, check=False)
    if diff.returncode == 1:
        subprocess.run(['git', 'commit', '-m', 'docs(plan): checkpoint journal-authority execution', '--only', '--', *relative], cwd=ROOT, check=True, capture_output=True)
    elif diff.returncode != 0:
        raise RuntimeError('Cannot inspect bookkeeping diff')


def record(sequence, exit_code, envelope):
    value = {'sequence': sequence, 'time': time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime()), 'exit_code': exit_code, 'envelope': envelope}
    with (RUNTIME / 'driver.jsonl').open('a') as stream:
        stream.write(json.dumps(value) + '\n')
    latest = RUNTIME / 'latest.tmp'
    latest.write_text(json.dumps(value, indent=2) + '\n')
    latest.replace(RUNTIME / 'latest.json')
    print(json.dumps(value), flush=True)


def completed_idle_turn(log):
    """A queue-owner PID is not proof of an active prompt; require ACP evidence."""
    ended = idle = False
    with log.open() as stream:
        for line in stream:
            try:
                event = json.loads(line)
            except ValueError:
                if line.lstrip().startswith('{'):
                    return False
                continue
            result = event.get('result')
            if isinstance(result, dict) and 'stopReason' in result:
                ended = result['stopReason'] == 'end_turn'
            update = event.get('params', {}).get('update', {})
            if update.get('sessionUpdate') in ('agent_message_chunk', 'tool_call', 'tool_call_update'):
                ended = False
            activity = update.get('_meta', {}).get('piAcp')
            if isinstance(activity, dict) and ('running' in activity or 'queueDepth' in activity):
                idle = activity.get('running') is False and activity.get('queueDepth') == 0
    return ended and idle


def submit_finished_workers():
    """Use native submit before run/resume can reconcile a result without checks."""
    while True:
        state = json.loads((BUNDLE / 'execution/state.json').read_text())
        running = [a for a in state['attempts'].values() if a.get('state') == 'running' and a.get('adapter') == 'acpx']
        if not running:
            return
        aid = running[0]['id']
        poll = subprocess.run(MOMO + ['adapter', 'status', str(BUNDLE), '--attempt', aid], cwd=ROOT, capture_output=True, text=True, check=True)
        observed = json.loads(poll.stdout)
        (RUNTIME / 'worker-status.json').write_text(json.dumps(observed, indent=2) + '\n')
        status = observed.get('status', observed)
        if status.get('process_alive') is True:
            if status.get('overdue'):
                raise RuntimeError(f'Live worker overdue: {aid}; verify and stop ownership before recovery')
            time.sleep(30)
            continue
        if status.get('process_alive') is not False:
            raise RuntimeError(f'Worker ownership unknown: {aid}')
        if not status.get('result_present'):
            return  # Native run records the interrupted attempt; never fabricate a result.
        if 'status: running' in status.get('acpx_status', ''):
            receipt = running[0].get('receipt') or {}
            log_name = receipt.get('log')
            if not log_name or not completed_idle_turn(BUNDLE / log_name):
                raise RuntimeError(f'Native session activity unresolved after adapter exit: {aid}')
            if receipt.get('agent') != 'pi' or receipt.get('cwd') != str(REPO) or not receipt.get('session'):
                raise RuntimeError(f'Cannot verify completed session scope: {aid}')
            closed = subprocess.run(['acpx', '--cwd', str(REPO), '--format', 'json', 'pi', 'sessions', 'close', receipt['session']], cwd=ROOT, capture_output=True, text=True, check=True)
            closed_receipt = json.loads(closed.stdout)
            expected = (receipt.get('native') or {}).get('acpx_record_id')
            if closed_receipt.get('action') != 'session_closed' or not expected or closed_receipt.get('acpxRecordId') != expected:
                raise RuntimeError(f'Completed session closure identity mismatch: {aid}')
            with (RUNTIME / 'completed-sessions.jsonl').open('a') as stream:
                stream.write(json.dumps({'attempt': aid, 'closure': closed_receipt}) + '\n')
            continue  # Re-query native status after the idle queue owner is retired.
        progress = {'attempt': aid, 'status': 'running-checks', 'driver_pid': os.getpid(), 'started_at': time.time()}
        (RUNTIME / 'submission-status.json').write_text(json.dumps(progress, indent=2) + '\n')
        submitted = subprocess.run(MOMO + ['submit', str(BUNDLE), '--attempt', aid], cwd=ROOT, capture_output=True, text=True, check=False)
        try:
            envelope = json.loads(submitted.stdout)
        except ValueError as exc:
            raise RuntimeError('Native submit returned invalid JSON') from exc
        progress.update(status='submitted' if submitted.returncode == 0 else 'failed', ended_at=time.time(), exit_code=submitted.returncode, check_count=len(envelope.get('checks', [])))
        (RUNTIME / 'submission-status.json').write_text(json.dumps(progress, indent=2) + '\n')
        with (RUNTIME / 'submissions.jsonl').open('a') as stream:
            stream.write(json.dumps({'progress': progress, 'envelope': envelope}) + '\n')
        if submitted.returncode != 0:
            raise RuntimeError(f'Native submit failed for {aid}: {envelope}')
        commit_bookkeeping()


lock = (RUNTIME / 'driver.lock').open('w')
fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
sequence = 0
try:
    while True:
        sequence += 1
        submit_finished_workers()
        result = subprocess.run(command, cwd=ROOT, capture_output=True, text=True, check=False)
        try:
            envelope = json.loads(result.stdout)
        except ValueError:
            envelope = {'result': 'error', 'reason': 'Runner returned invalid JSON', 'stdout': result.stdout[-4000:], 'stderr': result.stderr[-4000:]}
        record(sequence, result.returncode, envelope)
        commit_bookkeeping()
        outcome = envelope.get('result')
        if outcome in ('completed', 'blocked-human', 'failed', 'error'):
            break
        if outcome != 'in-progress':
            raise RuntimeError(f'Unexpected handoff/outcome: {outcome}; no task executed outside ACPX')
except Exception as error:
    record(sequence, 1, {'result': 'error', 'reason': str(error)})
    raise
