// MIT — James Dixson (dixson3), 2026. Uses installed Archify; never vendors it.
import fs from 'node:fs';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import {spawnSync} from 'node:child_process';
const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, '../../..');
const cli = process.argv[2];
if (!cli || !fs.existsSync(cli)) {
  console.error('Usage: node render-diagrams.mjs /absolute/path/to/archify/bin/archify.mjs');
  process.exit(2);
}
const run = path.join(here, 'receipts', `regenerate-${new Date().toISOString().replaceAll(':','-')}`);
for (const name of ['core-app','desired-process']) {
  const out = path.join(run, name);
  fs.mkdirSync(out, {recursive:true});
  const args = [path.resolve(cli), 'finalize', 'architecture', `docs/overview/diagrams/${name}.candidate.json`, `docs/overview/diagrams/${name}.html`, '--quality', 'showcase', '--out-dir', out, '--json'];
  if (name === 'core-app') args.push('--repo-root', root);
  const result = spawnSync(process.execPath, args, {cwd:root, encoding:'utf8'});
  fs.writeFileSync(path.join(out,'stdout.json'), result.stdout || '');
  fs.writeFileSync(path.join(out,'stderr.txt'), result.stderr || '');
  if (result.error || result.status !== 0) {
    console.error(`Archify failed for ${name}; inspect ${out}`, result.error?.message || '');
    process.exit(1);
  }
  console.log(`${name}: finalized; ${out}`);
}
console.log('Next: render.mjs --render, test_overview.py, then inspect fresh screenshots.');
