import pathlib,sqlite3,shutil,hashlib,json
root=pathlib.Path('/tmp/pim-exp001.7AwNWp/readonly');root.mkdir()
src=root/'source.db';c=sqlite3.connect(src);c.executescript("PRAGMA journal_mode=WAL;CREATE TABLE meta(key TEXT PRIMARY KEY,value TEXT);INSERT INTO meta VALUES('schema_version','1');PRAGMA wal_checkpoint(TRUNCATE);");c.execute("UPDATE meta SET value='999'");c.commit()
for mode in ['ro','immutable']:
 d=root/mode;d.mkdir();db=d/'p.db';shutil.copyfile(src,db);shutil.copyfile(str(src)+'-wal',str(db)+'-wal')
 def snap():return {p.name:hashlib.sha256(p.read_bytes()).hexdigest() for p in d.iterdir()}
 pre=snap();r=sqlite3.connect(f'file:{db}?mode=ro'+('&immutable=1' if mode=='immutable' else ''),uri=True)
 v=r.execute("SELECT value FROM meta WHERE key='schema_version'").fetchone()[0];during=snap();r.close();post=snap()
 print(json.dumps({'mode':mode,'read_version':v,'during_added':sorted(set(during)-set(pre)),'post_equal':pre==post}))
c.close()
