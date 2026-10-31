use std::{path::Path,collections::BTreeMap};
use pim_sqlite::SqliteJournal;
use pim_core::{Store,ReplicaId};
fn files(p:&Path)->BTreeMap<String,Vec<u8>>{std::fs::read_dir(p).unwrap().map(|e| {let e=e.unwrap();(e.file_name().to_string_lossy().to_string(),std::fs::read(e.path()).unwrap())}).collect()}
fn main(){
 let root=Path::new("/tmp/pim-exp001.7AwNWp/stores");std::fs::create_dir_all(root).unwrap();
 for (name,sql,seed) in [
 ("absent","",false),("zero-byte","",false),("empty-sqlite","VACUUM",false),
 ("foreign","CREATE TABLE foreign_data(x);INSERT INTO foreign_data VALUES ('keep')",false),
 ("meta-only","CREATE TABLE meta(key TEXT PRIMARY KEY,value TEXT);INSERT INTO meta VALUES ('schema_version','1')",false),
 ("missing-row","DELETE FROM meta WHERE key='schema_version'",true),
 ("missing-meta","DROP TABLE meta",true),
 ("future-delete","UPDATE meta SET value='999'; PRAGMA journal_mode=DELETE",true),
 ("future-renamed","UPDATE meta SET value='2';DROP INDEX iota_ns_target;ALTER TABLE iota RENAME TO iota_v2",true),
 ("old-delete","UPDATE meta SET value='0'; PRAGMA journal_mode=DELETE",true),
 ("empty-version","UPDATE meta SET value=''; PRAGMA journal_mode=DELETE",true),
 ("padded-version","UPDATE meta SET value='01'; PRAGMA journal_mode=DELETE",true),
 ("null-version","UPDATE meta SET value=NULL; PRAGMA journal_mode=DELETE",true),
 ("blob-version","UPDATE meta SET value=x'31'; PRAGMA journal_mode=DELETE",true),
 ("current-delete","PRAGMA journal_mode=DELETE",true),("current-wal","",true),
 ("current-missing-iota","DROP INDEX iota_ns_target; DROP TABLE iota",true),
 ("bad-iota","DROP TABLE iota;CREATE TABLE iota(x)",true),
 ("wrong-meta","DROP TABLE meta;CREATE TABLE meta(k,v); PRAGMA journal_mode=DELETE",true),
 ("duplicate-meta","DROP TABLE meta;CREATE TABLE meta(key,value);INSERT INTO meta VALUES('schema_version','1'),('schema_version','999');PRAGMA journal_mode=DELETE",true),
 ("integer-version","DROP TABLE meta;CREATE TABLE meta(key,value);INSERT INTO meta VALUES('schema_version',1);PRAGMA journal_mode=DELETE",true),
 ("garbage","",false)
 ]{
 let dir=root.join(name);std::fs::create_dir(&dir).unwrap();let db=dir.join("p.db");
 if seed {drop(SqliteJournal::open(&db).unwrap());}
 if name=="zero-byte" {std::fs::write(&db,[]).unwrap();}
 if name=="garbage" {std::fs::write(&db,b"not a sqlite database").unwrap();}
 if !sql.is_empty(){rusqlite::Connection::open(&db).unwrap().execute_batch(sql).unwrap();}
 let pre=files(&dir);let res=SqliteJournal::open(&db);
 let outcome=match res {Ok(j)=>{let v=j.schema_version();let fold=Store::open(j,ReplicaId::new("probe")).map(|s|s.projection().nodes().count());format!("OK version={v:?} fold={fold:?}")},Err(e)=>format!("ERR {} {e}",e.code())};
 let post=files(&dir);let mode=post.get("p.db").and_then(|b|b.get(18)).copied();
 println!("{name}: {outcome}; files_equal={} mode_byte={mode:?}",pre==post);
 }
}
