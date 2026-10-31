use std::{path::{Path,PathBuf},fs,process::Command};
use rusqlite::{Connection,OpenFlags};
fn side(p:&Path,s:&str)->PathBuf{PathBuf::from(format!("{}{s}",p.display()))}
fn snap(p:&Path)->Vec<Option<Vec<u8>>>{["","-wal","-shm","-journal"].iter().map(|s|fs::read(side(p,s)).ok()).collect()}
fn report(label:&str,a:&[Option<Vec<u8>>],b:&[Option<Vec<u8>>]){print!("{label}");for(i,n)in["db","wal","shm","journal"].iter().enumerate(){print!(" {n}={:?}->{:?}/equal:{}",a[i].as_ref().map(Vec::len),b[i].as_ref().map(Vec::len),a[i]==b[i]);}println!();}
fn seed(p:&Path){let c=Connection::open(p).unwrap();c.execute_batch("CREATE TABLE meta(key TEXT PRIMARY KEY,value TEXT);INSERT INTO meta VALUES('schema_version','1');CREATE TABLE filler(x);").unwrap();}
fn open(p:&Path,rw:bool)->Connection{let c=Connection::open_with_flags(p,(if rw{OpenFlags::SQLITE_OPEN_READ_WRITE}else{OpenFlags::SQLITE_OPEN_READ_ONLY})|OpenFlags::SQLITE_OPEN_NO_MUTEX).unwrap();if std::env::var_os("NO_CKPT").is_some(){assert!(c.set_db_config(rusqlite::config::DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE,true).unwrap());}c}
fn read(c:&Connection)->String{format!("{:?}",c.query_row("SELECT value FROM meta WHERE key='schema_version'",[],|r|r.get::<_,String>(0)))}
fn exercise(p:&Path,name:&str,rw:bool){let pre=snap(p);let c=open(p,rw);println!("{name} result={}",read(&c));let during=snap(p);report(&format!("{name} during"),&pre,&during);let close=c.close();println!("{name} close={close:?}");report(&format!("{name} after"),&pre,&snap(p));}
fn main(){let args:Vec<String>=std::env::args().collect();if args.len()>1{let c=Connection::open(&args[1]).unwrap();c.execute_batch("PRAGMA cache_size=1; PRAGMA synchronous=FULL;BEGIN IMMEDIATE;UPDATE meta SET value='999';INSERT INTO filler SELECT randomblob(10000) FROM generate_series(1,20);").unwrap_or_else(|_|{c.execute_batch("INSERT INTO filler VALUES(randomblob(200000));").unwrap();});std::process::exit(0);}
let root=Path::new(if std::env::var_os("NO_CKPT").is_some(){"/tmp/pim-exp001c.JNyoj9/stores-no-ckpt"}else{"/tmp/pim-exp001c.JNyoj9/stores-extra"});fs::create_dir(root).unwrap();println!("bundled sqlite={}",rusqlite::version());
let src=root.join("source.db");seed(&src);let w=open(&src,true);w.execute_batch("PRAGMA journal_mode=WAL;PRAGMA wal_checkpoint(TRUNCATE);UPDATE meta SET value='999';").unwrap();
for rw in [false,true]{for shm in [false,true]{let p=root.join(format!("wal-rw{rw}-shm{shm}.db"));for s in if shm {vec!["","-wal","-shm"]}else{vec!["","-wal"]}{fs::copy(side(&src,s),side(&p,s)).unwrap();}exercise(&p,&format!("wal rw={rw} pre_shm={shm}"),rw);}}
w.execute_batch("PRAGMA wal_checkpoint(FULL)").unwrap();
for rw in [false,true]{let p=root.join(format!("backfilled-{rw}.db"));for s in ["","-wal","-shm"]{fs::copy(side(&src,s),side(&p,s)).unwrap();}exercise(&p,&format!("backfilled rw={rw}"),rw);}
drop(w);
let p=root.join("clean-wal.db");seed(&p);{let w=open(&p,true);w.execute_batch("PRAGMA journal_mode=WAL;UPDATE meta SET value='999';").unwrap();}exercise(&p,"clean-wal RO",false);
let p=root.join("live.db");seed(&p);let w=open(&p,true);w.execute_batch("PRAGMA journal_mode=WAL;UPDATE meta SET value='999';").unwrap();let pre=snap(&p);let r=open(&p,false);println!("live RO result={}",read(&r));report("live after_RO_read",&pre,&snap(&p));drop(w);let after_writer=snap(&p);report("live after_writer_drop",&pre,&after_writer);drop(r);report("live after_RO_drop",&after_writer,&snap(&p));
let p=root.join("hot.db");seed(&p);let out=Command::new(std::env::current_exe().unwrap()).arg(&p).output().unwrap();println!("hot writer_status={}",out.status);let pre=snap(&p);println!("hot journal_header={:?}",pre[3].as_ref().map(|b|&b[..b.len().min(28)]));exercise(&p,"hot RO",false);
let p2=root.join("hot-rw.db");for s in ["","-journal"]{fs::copy(side(&p,s),side(&p2,s)).unwrap();}exercise(&p2,"hot RW control",true);
}
