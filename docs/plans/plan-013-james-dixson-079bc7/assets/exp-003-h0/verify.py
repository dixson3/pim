import json, hashlib, pathlib
r=pathlib.Path('/Users/james/workspace/dixson3/pim')
d=r/'docs/plans/plan-012-james-dixson-d1af33/assets/fixtures/direct-delivery-5f8da18'
sums=json.loads((d/'SHA256SUMS.json').read_text())
errors=[p for p,h in sums.items() if not (d/p).is_file() or hashlib.sha256((d/p).read_bytes()).hexdigest()!=h]
print('direct-delivery receipt hashes:',len(sums),'checked; mismatches=',errors)
f=json.loads((r/'docs/plans/plan-012-james-dixson-d1af33/references/frozen-source-hashes.json').read_text())['files']
errors=[x['path'] for x in f if not (r/x['path']).is_file() or hashlib.sha256((r/x['path']).read_bytes()).hexdigest()!=x['sha256']]
print('historical frozen hashes:',len(f),'checked; mismatches=',errors)
for p in sorted((d/'receipts').glob('*.log')):
 lines=p.read_text().splitlines()
 print(p.name, next((l for l in lines if l.startswith('$')), '(no command header)'), [l for l in lines if l.startswith('EXIT_CODE=')], 'real forgeries=', sum('exit=2 expected=2' in l for l in lines))
