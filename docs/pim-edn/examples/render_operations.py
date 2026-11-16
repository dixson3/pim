"""Fill docs/pim-edn/operations.md from operations.md.in and the example transcripts.

MIT, James Dixson. Run from the repository root after walkthrough.sh / bindings.sh:
  docs/pim-edn/examples/walkthrough.sh > docs/pim-edn/examples/walkthrough.out 2>&1
  docs/pim-edn/examples/bindings.sh > docs/pim-edn/examples/bindings.out 2>&1
  uv run --no-project docs/pim-edn/examples/render_operations.py
Every @@N@@ / @@A-B@@ / @@N:L@@ marker is replaced by transcript block N (A..B; N cut
to L output lines), verbatim.
"""
import re
d='docs/pim-edn/examples/'
tpl,out,binds,dst=d+'operations.md.in',d+'walkthrough.out',d+'bindings.out','docs/pim-edn/operations.md'
t=open(out).read()
blocks=re.findall(r'^(\$ pim .*?\n)(.*?)(\[exit \d+\])\n',t,re.S|re.M)
def blk(i,limit=None):
    c,o,e=blocks[i]
    if limit is not None:
        lines=o.splitlines()
        o='\n'.join(lines[:limit])+'\n… (abbreviated; full output in examples/walkthrough.out)\n'
    return c+o+e
def fence(parts): return '```text\n'+'\n\n'.join(parts)+'\n```\n\n'
s=open(tpl).read()
def sub(m):
    spec=m.group(1)
    if ':' in spec:
        i,l=spec.split(':'); return fence([blk(int(i),int(l))])
    if '-' in spec:
        a,b=map(int,spec.split('-')); return fence([blk(i) for i in range(a,b+1)])
    return fence([blk(int(spec))])
s=re.sub(r'@@(\d+(?:[-:]\d+)?)@@\n',sub,s)
diff=re.search(r'\n(\d+c\d+\n.*?)\[diff exit',t,re.S).group(1).rstrip('\n')
s=s.replace('@@DIFF@@',diff)
head=re.search(r'\n(\(pim \{:format :pim/document :version 1 :role :app-definition\}\n.*?)\n\n## Process run',t,re.S).group(1)
s=s.replace('@@HEAD@@',head)
s=s.replace('@@RUN@@','```text\n'+re.search(r'^\(captured: RUN=.*\)$',t,re.M).group(0)+'\n```\n')
s=s.replace('@@NODESRC@@',open(d+'bindings.mjs').read().rstrip('\n'))
s=s.replace('@@PYSRC@@',open(d+'bindings.py').read().rstrip('\n'))
s=s.replace('@@BINDOUT@@',open(binds).read().rstrip('\n'))
assert '@@' not in s, re.findall('@@.*?@@',s)
open(dst,'w').write(s)
