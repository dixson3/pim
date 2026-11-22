#!/usr/bin/env -S uv run --script
"""Run the calculator release from a clean workspace. PIM selects the CLI."""
import json
import os
import shutil
import subprocess
import tempfile
from pathlib import Path

from check_review import approved

HERE = Path(__file__).resolve().parent
APPS = HERE.parents[1] / 'apps'


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def demo(work):
    binary = shutil.which(os.environ.get('PIM', 'pim'))
    if binary is None:
        raise RuntimeError('Build the CLI and set PIM to its executable.')
    binary = str(Path(binary).resolve())
    store = f'ladybug:{work / "store"}'
    env = {**os.environ, 'PIM_OWNER_RUNTIME_DIR': str(work / 'rt'),
           'PIM_OWNER_STATE_DIR': str(work / 'state'), 'PIM_ACTOR': 'developer'}

    def cli(*args):
        p = subprocess.run([binary, '--json', *args], cwd=work, env=env,
                           capture_output=True, text=True, timeout=60)
        require(p.returncode == 0, f'{args}: {p.stdout} {p.stderr}')
        try:
            response = json.loads(p.stdout)
        except json.JSONDecodeError as exc:
            raise RuntimeError(f'{args}: invalid CLI JSON: {p.stdout[:200]}') from exc
        require(response['ok'], response)
        return response['data']

    def ns(name, *args):
        return cli('--store', store, '--namespace', name, *args)

    def issue(*args):
        return ns('issues', *args)

    def process(*args):
        return ns('reviews', 'run', *args)

    def nid(data):
        return data['node']['id']

    graph = str(HERE / 'review.graph.edn')
    instance = str(work / 'run.edn')
    cli('doc', 'instantiate', graph, instance)
    try:
        cli('doc', 'freeze', instance, str(work / 'store'))
        for name, app in [('issues', 'issue'), ('rules', 'guidance'), ('facts', 'provenance')]:
            ns(name, 'init', '--app', (APPS / f'{app}.app.edn').as_uri())
        rule = nid(ns('rules', 'remember', 'Run the calculator tests before release', '--scope', 'repo', '--strength', 'must'))
        claim = nid(ns('facts', 'claim-fact', 'The calculator passes the required tests'))
        ns('rules', 'ref', 'add', rule, '--kind', 'node', '--target', claim, '--role', 'evidence-claim')
        epic = nid(issue('create', 'Ship the calculator', '--kind', 'epic'))
        implement = nid(issue('create', 'Implement arithmetic', '--parent', epic))
        release = nid(issue('create', 'Publish web calculator', '--parent', epic, '--needs', implement))
        issue('claim', implement)
        issue('close', implement, '--reason', 'Implementation available for review')

        start = process('start', 'review')
        run_id = start['run']
        spec = {'composition': {'mode': 'all'}, 'conditions': [{'id': 'review', 'kind': 'external', 'await_id': run_id}]}
        gate = nid(issue('node', 'create', '--kind', 'gate', '--prop-str', 'title=Review calculator',
                         '--prop', 'gate=' + json.dumps(spec)))
        issue('edge', 'add', release, gate, '--type', 'blocks')
        issue('edge', 'add', gate, run_id, '--type', 'related', '--to-namespace', 'reviews')

        def probe(expected, label):
            passed = approved(process('show', run_id))
            result = issue('resolve', gate, '--condition', 'review', '--by', 'review-worker',
                           *([] if passed else ['--reject']))
            require(result['recorded'][0]['outcome'] == ('pass' if expected else 'fail'), result)
            require(issue('gate', gate)['satisfied'] == expected, label)
            ready = {row['id'] for row in issue('ready', '--explain')['ready']}
            require((release in ready) == expected, label)
            print(f'{label}: release {"ready" if expected else "blocked"}')

        def occurrence(name):
            items = process('ready', run_id)['actionable']
            require(len(items) == 1 and items[0]['element'] == f'review/{name}', items)
            return items[0]['occurrence']

        # Change only the disposable copy. Exercise missing tests, a regression,
        # then the original implementation through the same process occurrence.
        module = work / 'calculator.mjs'
        module.write_text((HERE / module.name).read_text().replace('return a / b;', 'return a * b;'))
        for phase in ('missing tests', 'division regression', 'tests passed before review'):
            if phase == 'division regression':
                shutil.copy(HERE / 'calculator.test.mjs', work)
            elif phase == 'tests passed before review':
                shutil.copy(HERE / module.name, module)
            occ = occurrence('tests')
            process('claim', occ, '--by', 'tester')
            p = subprocess.run(['node', str(HERE / 'test-worker.mjs')], cwd=work,
                               capture_output=True, text=True, timeout=30)
            try:
                report = json.loads(p.stdout)
            except json.JSONDecodeError as exc:
                raise RuntimeError(f'{phase}: invalid test-worker report: {p.stderr[:200]}') from exc
            if phase == 'tests passed before review':
                require(p.returncode == 0, report)
                process('complete', occ, '--by', 'tester', '--outputs', json.dumps(report))
            else:
                require(p.returncode == 1 and report['missing'], report)
                if phase == 'division regression':
                    require('divides two numbers' in report['failed'], report)
                process('fail', occ, '--by', 'tester', '--reason', json.dumps(report))
            probe(False, phase)

        history = process('show', run_id)
        attempts = next(row['attempts'] for row in history['occurrences'] if row['element'] == 'review/tests')
        require([a['status'] for a in attempts] == ['failed', 'failed', 'succeeded'], attempts)
        evidence = nid(ns('facts', 'support', claim, json.dumps(report), '--evidence', 'experiment'))
        ns('facts', 'ref', 'add', evidence, '--kind', 'node', '--target', attempts[-1]['attempt'], '--role', 'test-attempt')
        ns('facts', 'node', 'close', evidence)
        ns('facts', 'node', 'update', claim, '--status', 'accepted')
        inspect = occurrence('inspect')
        process('claim', inspect, '--by', 'reviewer')
        process('complete', inspect, '--by', 'reviewer', '--outputs',
                json.dumps({'approved': True, 'test_attempt': attempts[-1]['attempt']}))
        probe(True, 'reviewer approved passing attempt')
        issue('claim', release)
        issue('close', release, '--reason', 'Approved calculator release')
        issue('close', epic)
    finally:
        if (work / 'store').exists():
            cli('owner', 'stop', '--store-dir', str(work / 'store'), '--wait-ms', '5000')


if __name__ == '__main__':
    with tempfile.TemporaryDirectory(prefix='pc.', dir='/tmp') as directory:
        demo(Path(directory))
