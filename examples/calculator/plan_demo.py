#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = ["playwright==1.66.0"]
# ///
"""Exercise the calculator plan and its two named hooks in disposable PIM stores."""

import hashlib
import json
import os
import shutil
import subprocess
import tempfile
from difflib import unified_diff
from pathlib import Path

# uv resolves this inline script dependency in its own environment.
from playwright.sync_api import Error as BrowserError  # pyright: ignore[reportMissingImports]
from playwright.sync_api import expect, sync_playwright  # pyright: ignore[reportMissingImports]

HERE = Path(__file__).resolve().parent
FILES = ("calculator.mjs", "calculator.test.mjs", "index.html")
HOOKS = {"test-suite": "tests#suite", "code-review": "review#code-review"}


def check(ok, detail):
    if not ok:
        raise RuntimeError(detail)


def copy_candidate(source, destination):
    try:
        for name in FILES:
            shutil.copy(source / name, destination)
    except OSError as error:
        raise RuntimeError(f'Cannot prepare calculator candidate: {error}') from error


def candidate_revision(directory, files=FILES):
    manifest = {name: hashlib.sha256((directory / name).read_bytes()).hexdigest() for name in files}
    return hashlib.sha256(json.dumps(manifest, sort_keys=True).encode()).hexdigest()


def decode_handoff(value):
    try:
        return json.loads(value)
    except ValueError as error:
        raise RuntimeError('Malformed JSON in review handoff') from error


def check_handoff(task, direction, schema, values):
    required = {key for key, spec in schema.items() if spec['required']}
    check(required <= values.keys() <= schema.keys(), f'{task} {direction}: expected {schema.keys()}, got {values.keys()}')
    for key, value in values.items():
        check(schema[key]['type'] == 'string' and isinstance(value, str) and value.strip(),
              f'{task} {direction}: expected nonempty string for {key}')


def browser_examples(candidate):
    """Serve the candidate bytes in an isolated browser context and submit its real form."""
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch()
        page = browser.new_page()
        origin = "http://calculator.test/"
        page.route(origin + 'index.html', lambda route: route.fulfill(
            path=candidate / 'index.html', content_type='text/html'))
        page.route(origin + 'calculator.mjs', lambda route: route.fulfill(
            path=candidate / 'calculator.mjs', content_type='text/javascript'))
        page.goto(origin + "index.html")
        first = page.get_by_label("First number")
        second = page.get_by_label("Second number")
        expect(first).to_have_value("6")
        expect(second).to_have_value("3")
        for field in (first, second):
            expect(field).to_have_attribute("type", "number")
            expect(field).to_have_attribute("required", "")
        output = page.locator('output[aria-live="polite"]')
        for operation, divisor, answer in [("Add", "3", "9"), ("Divide", "3", "2"),
                                            ("Divide", "0", "Cannot divide by zero"), ("Divide", "3", "2")]:
            page.get_by_label("Operation").select_option(label=operation)
            second.fill(divisor)
            page.get_by_role("button", name="Calculate").click()
            expect(output).to_have_text(answer)
        browser.close()


def test_report(candidate, owner):
    worker = subprocess.run(["node", HERE / "test-worker.mjs"], cwd=candidate, check=False,
                            capture_output=True, text=True, timeout=45)
    check(worker.returncode in (0, 1), worker.stderr)
    try:
        report = json.loads(worker.stdout)
    except ValueError as error:
        raise RuntimeError(f'Invalid test worker report: {worker.stderr or worker.stdout}') from error
    check((worker.returncode == 0) == (not report['failed'] and not report['missing']), report)
    report['worker_exit_code'] = worker.returncode
    if owner == "wire":
        name = "calculator form displays results, the zero error and recovery"
        try:
            browser_examples(candidate)
        except (AssertionError, BrowserError) as error:
            report['failed'].append(name)
            report['browser_error'] = str(error)
        else:
            report['passed'].append(name)
    return report


class Scenario:
    def __init__(self, binary, directory, path):
        self.binary = binary
        self.directory = directory
        self.path = path
        self.store = f"edn:{directory / 'store.edn'}"
        copy_candidate(HERE, directory)
        if path == 'broken':
            module = directory / 'calculator.mjs'
            source = module.read_text()
            check(source.count('return a / b;') == 1, 'Cannot install the division regression fixture')
            module.write_text(source.replace('return a / b;', 'return a * b;'))
        self.revision = candidate_revision(directory)
        self.runs = {}

    def pim(self, ns, *args, actor='coordinator', guarded=False):
        result = subprocess.run([self.binary, '--json', '--store', self.store, '--namespace', ns, *args],
                                cwd=self.directory, env={**os.environ, 'PIM_ACTOR': actor}, check=False,
                                capture_output=True, text=True, timeout=45)
        try:
            reply = json.loads(result.stdout)
        except ValueError as error:
            raise RuntimeError(f'{args}: {result.stderr or result.stdout}') from error
        if guarded:
            check(result.returncode and reply['error']['code'] == 'conflict'
                  and 'close_guarded' in reply['error']['message'], reply)
            return reply['error']
        check(result.returncode == 0 and reply['ok'], f'{args}: {reply}')
        return reply['data']

    def setup(self):
        self.pim('work', 'init', '--app', 'issue')
        mount = self.pim('work', 'graph', 'mount', HERE / 'calculator-plan.edn', '--as', 'calc')
        self.ids = {row['alias']: row['id'] for row in mount['nodes']}
        self.pim('reviews', 'graph', 'mount', HERE / 'test-suite.edn', '--as', 'tests')
        self.pim('reviews', 'graph', 'mount', HERE.parent / 'review-processes/code-review.edn', '--as', 'review')
        for owner in ('arithmetic', 'wire'):
            self.pim('work', 'node', 'guard', 'seal', self.ids[owner], '--hook', 'test-suite', '--hook', 'code-review')
        self.pim('work', 'node', 'guard', 'seal', self.ids['ship'], '--none')
        self.pim('work', 'close', self.ids['ship'], guarded=True)

    def ready(self, owner):
        rows = self.pim('work', 'ready', '--explain')['ready']
        return self.ids[owner] in {row['id'] for row in rows}

    def guard(self, owner, **expected):
        state = self.pim('work', 'node', 'guard', 'show', self.ids[owner])
        actual = {row['hook']: row['status'] for row in state['hooks']}
        check(actual == expected, f'{owner}: {actual} != {expected}')
        if not state['closable']:
            self.pim('work', 'close', self.ids[owner], guarded=True)
        check(state['closable'] == all(value == 'satisfied' for value in expected.values()), state)

    def invoke(self, owner, hook):
        args = ('run', 'invoke', HOOKS[hook], '--owner', self.ids[owner], '--owner-namespace', 'work',
                '--hook', hook, '--params', json.dumps({'revision': self.revision, 'scope': owner}))
        binding = self.pim('reviews', *args)
        run = binding['run']
        check(self.pim('reviews', *args)['run'] == run, 'Repeated invoke changed the run ID')
        check(run not in self.runs.values(), 'Two owners or hooks shared a run')
        self.runs[owner, hook] = run
        return run

    def step(self, run, key, actor, outputs=None, fixture_inputs=None) -> dict:
        rows = self.pim('reviews', 'run', 'ready', run)['actionable']
        check(len(rows) == 1 and rows[0]['element'] == key, (key, rows))
        row = rows[0]
        check((row.get('executor') or {}).get('role', 'router') == actor, row)
        occ = row['occurrence']
        by = f'fixture-{actor}' if fixture_inputs is not None else actor
        attempt = self.pim('reviews', 'run', 'claim', occ, '--by', by)['attempt']
        if callable(outputs):
            outputs = outputs(row)
        if outputs is not None and not isinstance(outputs, dict):
            raise TypeError(f'{key}: expected an output map')
        arguments = ('--outputs', json.dumps(outputs)) if outputs is not None else ()
        if fixture_inputs is not None:
            result = {'fixture': True, 'inputs': fixture_inputs}
            arguments += ('--result', json.dumps(result))
        self.pim('reviews', 'run', 'complete', occ, '--attempt', attempt, '--by', by, *arguments)
        if fixture_inputs is not None:
            saved = self.pim('reviews', 'node', 'show', attempt)['node']['props']
            check(saved['result'] == {'fixture': True, 'inputs': fixture_inputs} and saved['outputs'] == outputs, key)
            return saved['outputs']
        return outputs if outputs is not None else {}

    def outcome(self, run, expected):
        result = self.pim('reviews', 'run', 'show', run)['outcome']
        check(result['terminal'] and result['recorded'] and result['outcome'] == expected, result)
        return result

    def suite(self, owner):
        run = self.invoke(owner, 'test-suite')

        def execute(_row):
            report = test_report(self.directory, owner)
            passed = not report['failed'] and not report['missing']
            return {'report': report, 'revision': self.revision, 'route': 'pass' if passed else 'fail'}

        outputs = self.step(run, 'tests#suite/test', 'tester', execute)
        self.step(run, 'tests#suite/result', 'router')
        if self.path == 'broken':
            check('divides two numbers' in outputs['report']['failed'], outputs)
            self.outcome(run, 'exception')
        else:
            result = self.outcome(run, 'succeeded')['outputs']
            check(result['revision']['value'] == self.revision and result['report']['value'] == outputs['report'], result)
        return run

    def review_task(self, run, name, actor, inputs, fixture):
        key = f'{HOOKS["code-review"]}/{name}'

        def dispatch(row):
            occurrence = self.pim('reviews', 'node', 'show', row['occurrence'])['node']
            props = occurrence['props']['definition']['props']
            check(props['instructions'].strip(), f'{key}: missing instructions')
            check_handoff(key, 'inputs', props['inputs'], inputs)
            outputs = fixture(inputs)
            check_handoff(key, 'outputs', props['outputs'], outputs)
            return outputs

        return self.step(run, key, actor, dispatch, fixture_inputs=inputs)

    def amend_fixture(self, inputs, owner, checks):
        amended = self.directory / 'amended'
        amended.mkdir()
        copy_candidate(self.directory, amended)
        with (amended / 'calculator.test.mjs').open('a') as tests:
            tests.write("\ntest('returns zero after a zero-divisor error', () => {\n"
                        "  assert.throws(() => calculate(6, 'divide', 0), RangeError);\n"
                        "  assert.equal(calculate(0, 'divide', 3), 0);\n});\n")
        replacement = candidate_revision(amended)
        report = test_report(amended, owner)
        check(replacement != inputs['revision'] and 'returns zero after a zero-divisor error' in report['passed']
              and not report['failed'] and not report['missing'], report)
        return {'replacement_revision': replacement, 'disposition': 'Added the requested recovery test.',
                'evidence': json.dumps({'revision': replacement, 'checks': checks, 'report': report})}

    def review(self, owner, suite):
        run = self.invoke(owner, 'code-review')
        proc = HOOKS['code-review']
        filename = 'calculator.mjs' if owner == 'arithmetic' else 'index.html'
        ticket = self.pim('work', 'node', 'show', self.ids[owner])['node']['props']
        # Model the ticket as adding its implementation file to a synthetic base.
        base = candidate_revision(self.directory, [name for name in FILES if name != filename])
        diff = ''.join(unified_diff([], (self.directory / filename).read_text().splitlines(True),
                                    fromfile='/dev/null', tofile=filename))
        candidate = {'revision': self.revision, 'base': base, 'diff': diff}
        checks = f'Run node {HERE / "test-worker.mjs"} from the candidate directory. No separate build or lint step.'
        if owner == 'wire':
            checks += ' Run browser_examples against the same files in Chromium.'
        draft = self.review_task(run, 'draft', 'author', {
            'candidate': json.dumps(candidate), 'request': ' '.join([ticket['description'], *ticket['acceptance']]),
        }, lambda inputs: {**decode_handoff(inputs['candidate']), 'intent': inputs['request'], 'checks': checks})

        def check_suite(inputs):
            published = self.outcome(inputs['test_run'], 'succeeded')['outputs']
            report = published['report']['value']
            check(published['revision']['value'] == inputs['revision'], published)
            check(report['passed'] and not report['failed'] and not report['missing'], report)
            evidence = {'revision': inputs['revision'], 'checks': inputs['checks'], 'suite': inputs['test_run'],
                        'report': report, 'conventions': 'Fixture conformance judgment: pass.'}
            return {'route': 'pass', 'evidence': json.dumps(evidence), 'test_run': inputs['test_run']}

        conformance = self.review_task(run, 'conformance', 'conformance-reviewer', {
            'revision': draft['revision'], 'diff': draft['diff'], 'checks': draft['checks'], 'test_run': suite,
        }, check_suite)
        self.step(run, f'{proc}/conformance-gate', 'router')
        reader_inputs = {key: draft[key] for key in ('revision', 'diff', 'intent')}
        reader_inputs['evidence'] = conformance['evidence']
        if owner == 'arithmetic':
            observation = 'calculator.test.mjs covers 6 / 3 and the zero-divisor error. Add a zero-quotient assertion.'
            recovery = 'Exercise calculate with a zero divisor followed by 0 / 3 and check the returned zero.'
        else:
            observation = 'index.html writes the result of calculate to the live output. Check that a zero is visible.'
            recovery = 'After the form displays the zero-divisor error, submit 0 / 3 and check the same output for 0.'
        first = self.review_task(run, 'review', 'reviewer', reader_inputs, lambda inputs: {
            'findings': f"Fixture reviewer on {inputs['revision']}: {observation}",
        })
        independent = self.review_task(run, 'red-team', 'independent-reader', reader_inputs, lambda inputs: {
            'independent_findings': f"Fixture independent reader on {inputs['revision']}: {recovery}",
        })
        self.guard(owner, **{'test-suite': 'satisfied', 'code-review': 'pending'})
        verdict = 'revise' if self.path == 'revise' else 'approve'

        def maintainer(inputs):
            rationale = ('Add the suggested regression test.' if verdict == 'revise'
                         else 'Accept the passing ticket checks and defer the additional coverage.')
            record = {'fixture': 'scripted maintainer decision', 'route': verdict, 'rationale': rationale,
                      'revision': inputs['revision'], 'suite': decode_handoff(inputs['evidence'])['suite'],
                      'findings': inputs['findings'], 'independent_findings': inputs['independent_findings']}
            return {'route': verdict, 'decision_record': json.dumps(record)}

        decision = self.review_task(run, 'decision', 'maintainer', {**reader_inputs, **first, **independent}, maintainer)
        self.step(run, f'{proc}/decision-gate', 'router')
        if decision['route'] == 'revise':
            self.review_task(run, 'rework', 'author', {
                'revision': draft['revision'], 'decision_record': decision['decision_record'], **first, **independent,
            }, lambda inputs: self.amend_fixture(inputs, owner, checks))
            self.outcome(run, 'exception')
        else:
            result = self.outcome(run, 'succeeded')['outputs']
            check(result['revision']['value'] == draft['revision']
                  and result['decision_record']['value'] == decision['decision_record'], result)

    def claim(self, owner, actor):
        check(self.ready(owner), f'{owner} was expected on the ready list')
        self.pim('work', 'claim', self.ids[owner], actor=actor)

    def close(self, owner, actor, reason):
        row = self.pim('work', 'close', self.ids[owner], '--reason', reason, actor=actor)['node']
        check(row['status'] == 'closed', row)

    def exercise(self):
        self.setup()
        check(not self.ready('arithmetic') and not self.ready('wire') and not self.ready('release'), 'dependency missing')
        for task, actor in [('acceptance', 'test-author'), ('form', 'ui-author')]:
            self.claim(task, actor)
            self.close(task, actor, 'Corresponding source present in candidate fixture')
        for owner, actor in [('arithmetic', 'arithmetic-author'), ('wire', 'ui-author')]:
            self.claim(owner, actor)
            self.guard(owner, **{'test-suite': 'missing', 'code-review': 'missing'})
            suite = self.suite(owner)
            if self.path == 'broken':
                self.guard(owner, **{'test-suite': 'failed', 'code-review': 'missing'})
                check(not self.ready('wire'), 'Broken arithmetic released the integration task')
                print('broken division: test-suite failed, arithmetic close refused, wire blocked')
                return
            self.guard(owner, **{'test-suite': 'satisfied', 'code-review': 'missing'})
            self.review(owner, suite)
            if self.path == 'revise':
                self.guard(owner, **{'test-suite': 'satisfied', 'code-review': 'failed'})
                check(not self.ready('wire'), 'Rejected review released the integration task')
                print('revision requested: tests passed, code-review failed, arithmetic close refused')
                return
            self.guard(owner, **{'test-suite': 'satisfied', 'code-review': 'satisfied'})
            self.close(owner, actor, 'Both named hooks satisfied for this candidate')
            print(f'{owner}: test-suite and code-review succeeded, task closed')
        self.claim('release', 'release-agent')
        evidence = {f'{owner}/{hook}': run for (owner, hook), run in self.runs.items()}
        self.close('release', 'release-agent', json.dumps({'page': 'index.html', 'revision': self.revision, 'runs': evidence}))
        self.close('ship', 'coordinator', 'All five child tasks closed')
        print('release: candidate digest and four run IDs recorded, epic closed after fixture approvals')


if __name__ == '__main__':
    binary = shutil.which(os.environ.get('PIM', 'pim'))
    if binary is None:
        raise SystemExit('Build pim and set PIM to the executable path')
    for scenario in ('broken', 'revise', 'approved'):
        with tempfile.TemporaryDirectory(prefix=f'calculator-{scenario}-') as temp:
            Scenario(Path(binary).resolve(), Path(temp), scenario).exercise()
