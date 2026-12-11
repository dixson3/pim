#!/usr/bin/env -S uv run --script
"""Execute the exact Bash blocks in each tutorial and the calculator demo."""
import os
import re
import subprocess
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
env = {**os.environ, 'PIM': os.environ.get('PIM', str(ROOT / 'target/debug/pim'))}
for name in ('issues', 'provenance', 'guidance', 'process', 'contract', 'edn-store', '../pim-edn/appspec', '../pim-edn/composition'):
    text = (HERE / f'{name}.md').read_text()
    blocks = re.findall(r'^```bash\n(.*?)^```$', text, re.MULTILINE | re.DOTALL)
    if not blocks:
        raise ValueError(f'No Bash examples in {name}')
    result = subprocess.run(['bash', '-c', '\n'.join(blocks)], cwd=ROOT, env=env,
                            capture_output=True, text=True, timeout=180)
    if result.returncode:
        raise RuntimeError(f'{name} exited {result.returncode}\n{result.stdout[-4000:]}\n{result.stderr}')
    print(f'{name}: passed', flush=True)
subprocess.run(['uv', 'run', str(ROOT / 'examples/calculator/demo.py')],
               cwd=ROOT, env=env, timeout=240, check=True)
