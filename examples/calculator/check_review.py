"""Evaluate the issue gate from the named review run in the shared store."""


def approved(run):
    if run['status'] != 'completed':
        return False
    steps = {row['element']: row for row in run['occurrences']}
    tests = steps['review/tests']['attempts'][-1]
    review = steps['review/inspect']['attempts'][-1]
    report = tests['outputs']
    required = {'adds two numbers', 'divides two numbers', 'rejects zero divisor'}
    return (tests['status'] == review['status'] == 'succeeded'
            and required.issubset(report['passed']) and not report['failed'] and not report['missing']
            and review['actor'] == 'reviewer' and review['outputs']['approved'] is True
            and review['outputs']['test_attempt'] == tests['attempt'])
