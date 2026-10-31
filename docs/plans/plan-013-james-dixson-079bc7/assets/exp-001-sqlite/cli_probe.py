import hashlib,json,os,pathlib,shutil,sqlite3,subprocess
root=pathlib.Path('/tmp/pim-exp001.7AwNWp/cli-cases-corrected');root.mkdir()
home=root/'home';home.mkdir()
env=dict(os.environ,HOME=str(home),XDG_CONFIG_HOME=str(home/'config'),XDG_DATA_HOME=str(home/'data'))
fixture=pathlib.Path('/Users/james/workspace/dixson3/pim/.worktrees/plan-013-james-dixson-079bc7-development/docs/plans/plan-006-james-dixson-f3ddb6/probes/fixtures/legacy/legacy.db')
def snap(d):return {str(f.relative_to(d)):hashlib.sha256(f.read_bytes()).hexdigest() for f in d.rglob('*') if f.is_file()}
for name,kind,verb in [('absent-existing','absent','list'),('absent-init','absent','init'),('zero-existing','zero','list'),('future-existing','future','list'),('future-init','future','init'),('missing-existing','missing','list'),('missing-init','missing','init'),('valid-existing','valid','list')]:
 d=root/name;d.mkdir();db=d/'p.db'
 if kind=='zero':db.write_bytes(b'')
 elif kind!='absent':
  shutil.copyfile(fixture,db)
  if kind!='valid':
   c=sqlite3.connect(db);c.execute('PRAGMA journal_mode=DELETE')
   c.execute("UPDATE meta SET value='999' WHERE key='schema_version'" if kind=='future' else "DELETE FROM meta WHERE key='schema_version'")
   c.commit();c.close()
 pre=snap(d)
 cmd=['/tmp/pim-exp001.7AwNWp/target/debug/pim','--json','--store',f'sqlite:{db}','--namespace','work']+(['init'] if verb=='init' else ['node','list'])
 p=subprocess.run(cmd,cwd=d,env=env,text=True,capture_output=True)
 post=snap(d)
 try:
  v=json.loads(p.stdout);result={'ok':v.get('ok'),'error':v.get('error')}
 except ValueError:result={'stdout':p.stdout,'stderr':p.stderr}
 print(json.dumps({'case':name,'argv':cmd,'rc':p.returncode,'result':result,'files_equal':pre==post,'added':sorted(set(post)-set(pre)),'changed':sorted(k for k in pre if post.get(k)!=pre[k])}))
