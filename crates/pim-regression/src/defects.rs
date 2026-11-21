//! Fresh defect companions D17, D18, D21 and D22 (identity mode
//! `injected-raw`).
//!
//! This is the ONLY module that writes malformed input, and only into
//! scratch stores it just created with valid writers. Every observation
//! records the injected-input provenance, the pre/post authoritative bytes or
//! refs, the observed result and the named owner. Nothing is repaired: these
//! cells measure current behavior against the accepted contract.

use std::collections::BTreeMap;
use std::path::Path;

use pim_core::ids::{ActorId, Namespace, NodeId, ReplicaId};
use pim_core::{Journal, Mutation, Props, Store};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::adapter::SetupError;
use crate::fixture::CellSpec;
use crate::loader::{Corpus, sha256_hex};
use crate::result::AssertionResult;
use crate::runner::{evaluate, git};
use crate::scratch::Scratch;

pub fn run(
    corpus: &Corpus,
    spec: &CellSpec,
    scratch: &Scratch,
) -> Result<(Value, Vec<AssertionResult>), SetupError> {
    let dir = scratch.fresh_dir(&spec.family)?;
    let obs = match spec.family.as_str() {
        "D17" => d17(&dir)?,
        "D18" => d18(&dir)?,
        "D21" => d21(&dir)?,
        "D22" => d22(&dir)?,
        f => return Err(SetupError(format!("no companion for {f}"))),
    };
    let a = evaluate(corpus, spec, &obs);
    Ok((obs, a))
}

/// Digest of every file in `dir` (catches created -wal/-shm siblings too).
fn files(dir: &Path) -> Result<BTreeMap<String, String>, SetupError> {
    let mut m = BTreeMap::new();
    for e in std::fs::read_dir(dir)? {
        let e = e?;
        if e.file_type()?.is_file() {
            m.insert(
                e.file_name().to_string_lossy().into_owned(),
                sha256_hex(&std::fs::read(e.path())?),
            );
        }
    }
    Ok(m)
}

/// SQLite header bytes 18/19: 1 = rollback journal, 2 = WAL.
fn header_mode(db: &Path) -> Result<Value, SetupError> {
    let b = std::fs::read(db)?;
    Ok(match b.get(18) {
        Some(2) => json!("wal"),
        Some(1) => json!("rollback"),
        other => json!(format!("unknown:{other:?}")),
    })
}

fn title(t: &str) -> Props {
    Props::from([("title".to_string(), json!(t))])
}

/// #17: an existing file declaring an unsupported schema_version must be
/// refused before it is modified.
fn d17(dir: &Path) -> Result<Value, SetupError> {
    let db = dir.join("d17.db");
    {
        let mut s = Store::new(
            crate::legacy_sqlite::SqliteJournal::open(&db)?,
            ReplicaId::new("valid"),
        );
        s.apply(
            &Namespace::new("d17"),
            vec![Mutation::create("thing", title("valid writer"))],
        )?;
    }
    {
        // Hand-injection: rollback journal (single file) and a newer version.
        let c = rusqlite::Connection::open(&db)?;
        let _mode: String = c.query_row("PRAGMA journal_mode=DELETE", [], |r| r.get(0))?;
        c.execute(
            "UPDATE meta SET value = '999' WHERE key = 'schema_version'",
            [],
        )?;
    }
    let pre = files(dir)?;
    let pre_mode = header_mode(&db)?;
    let res = crate::legacy_sqlite::SqliteJournal::open(&db);
    let (refused, code, message) = match &res {
        Ok(_) => (false, None, None),
        Err(e) => (true, Some(e.code()), Some(e.to_string())),
    };
    drop(res);
    let post = files(dir)?;
    Ok(json!({
        "owner": "#17",
        "provenance": "hand-injected: a valid-writer scratch store switched to journal_mode=DELETE, then meta.schema_version set to '999'; not produced by any valid writer",
        "operation": "pim_sqlite::SqliteJournal::open(existing file)",
        "refused": refused,
        "error_code": code,
        "error_message": message,
        "pre": {"files": pre, "header_journal_mode": pre_mode},
        "post": {"files": post, "header_journal_mode": header_mode(&db)?},
        "target_unchanged": pre == post,
    }))
}

/// #21: a create carrying an unknown op field (as a future writer would
/// hash it) must be refused or keep its identity.
fn d21(dir: &Path) -> Result<Value, SetupError> {
    let db = dir.join("d21.db");
    drop(crate::legacy_sqlite::SqliteJournal::open(&db)?);
    let ns = "d21";
    let op = json!({"op": "create", "kind": "thing", "props": {"title": "future"}, "x_future": "identity-bearing"});
    let hash_input = json!({"by": "alice", "lamport": 1, "ns": ns, "op": op, "replica": "future",
        "target": NodeId::ZERO.to_hex()});
    let mut canon = String::new();
    pim_core::model::canonical_json(&hash_input, &mut canon);
    let target = hex::encode(Sha256::digest(canon.as_bytes()));
    {
        let c = rusqlite::Connection::open(&db)?;
        c.execute(
            "INSERT INTO iota (ns, lamport, replica, at, target, by, op) VALUES (?1, 1, 'future', 0, ?2, 'alice', ?3)",
            rusqlite::params![ns, target, serde_json::to_string(&op)?],
        )?;
    }
    let stored_op: String =
        rusqlite::Connection::open(&db)?.query_row("SELECT op FROM iota", [], |r| r.get(0))?;
    // The refusal may come at admission (open) or at decode (replay): both
    // are observed results, never a setup error (plan-013 C5/C6).
    let pre = files(dir)?;
    let (res, phase) = match crate::legacy_sqlite::SqliteJournal::open(&db) {
        Err(e) => (Err(e), Some("open")),
        Ok(j) => {
            let r = j.replay(&Namespace::new(ns));
            let phase = r.is_err().then_some("replay");
            drop(j);
            (r, phase)
        }
    };
    let post = files(dir)?;
    let (refused, code, message, derived, reencoded) = match &res {
        Err(e) => (true, Some(e.code()), Some(e.to_string()), None, None),
        Ok(v) => {
            let i = v
                .first()
                .ok_or_else(|| SetupError("replay returned nothing".into()))?;
            (
                false,
                None,
                None,
                Some(i.derived_node_id().to_hex()),
                Some(serde_json::to_value(&i.op)?),
            )
        }
    };
    let by_ok = res
        .as_ref()
        .ok()
        .and_then(|v| v.first())
        .map(|i| i.by == Some(ActorId::new("alice")));
    Ok(json!({
        "owner": "#21",
        "provenance": "hand-injected: one iota row whose op carries an unknown field, with its id computed over that field as a future writer would; not produced by a valid current writer",
        "operation": "pim_sqlite::SqliteJournal::open + replay",
        "stored_target": target,
        "stored_op": stored_op,
        "refused": refused,
        "refusal_phase": phase,
        "error_code": code,
        "error_message": message,
        "decoded_op": reencoded,
        "derived_after_decode": derived,
        "identity_preserved": derived.as_deref() == Some(target.as_str()),
        "actor_preserved": by_ok,
        "pre": {"files": pre},
        "post": {"files": post},
        "protected_unchanged": pre == post,
    }))
}

/// Rows and `schema_version` rows, read without writing (DELETE-mode file,
/// read-only connection: no sidecar is created).
fn d18_counts(db: &Path) -> Result<(i64, i64), SetupError> {
    let c = rusqlite::Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let rows: i64 = c.query_row("SELECT COUNT(*) FROM iota", [], |r| r.get(0))?;
    let versions: i64 = c.query_row(
        "SELECT COUNT(*) FROM meta WHERE key = 'schema_version'",
        [],
        |r| r.get(0),
    )?;
    Ok((rows, versions))
}

/// #18: a store written by a valid writer whose version metadata was then
/// removed must be refused, never silently stamped and adopted.
fn d18(dir: &Path) -> Result<Value, SetupError> {
    let db = dir.join("d18.db");
    {
        let mut s = Store::new(
            crate::legacy_sqlite::SqliteJournal::open(&db)?,
            ReplicaId::new("valid"),
        );
        s.apply(
            &Namespace::new("d18"),
            vec![Mutation::create("thing", title("valid writer"))],
        )?;
    }
    {
        // Hand-injection: rollback journal (single file), version row removed.
        let c = rusqlite::Connection::open(&db)?;
        let _mode: String = c.query_row("PRAGMA journal_mode=DELETE", [], |r| r.get(0))?;
        c.execute("DELETE FROM meta WHERE key = 'schema_version'", [])?;
    }
    let (rows_before, versions_before) = d18_counts(&db)?;
    if versions_before != 0 || rows_before == 0 {
        return Err(SetupError(format!(
            "D18 injection failed: rows={rows_before} versions={versions_before}"
        )));
    }
    let pre = files(dir)?;
    let res = crate::legacy_sqlite::SqliteJournal::open(&db);
    let (refused, code, message) = match &res {
        Ok(_) => (false, None, None),
        Err(e) => (true, Some(e.code()), Some(e.to_string())),
    };
    drop(res);
    let post = files(dir)?;
    let (rows_after, versions_after) = d18_counts(&db)?;
    Ok(json!({
        "owner": "#18",
        "provenance": "hand-injected: a valid-writer scratch store switched to journal_mode=DELETE, then its meta.schema_version row deleted; not produced by any valid writer",
        "operation": "pim_sqlite::SqliteJournal::open(existing file)",
        "refused": refused,
        "error_code": code,
        "error_message": message,
        "pre": {"files": pre},
        "post": {"files": post},
        "target_unchanged": pre == post,
        "rows_before": rows_before,
        "rows_after": rows_after,
        "version_rows_after": versions_after,
        "version_row_absent_after": versions_after == 0,
        "rows_preserved": rows_after == rows_before,
    }))
}

/// #22: a corrupt current-version snapshot must not be fatal while the
/// WAL is intact.
fn d22(dir: &Path) -> Result<Value, SetupError> {
    let repo = dir.join("d22.git");
    let ns = Namespace::new("d22");
    {
        let mut s = Store::new(
            pim_git::GitJournal::init_bare(&repo)?,
            ReplicaId::new("valid"),
        );
        s.apply(&ns, vec![Mutation::create("thing", title("one"))])?;
        s.apply(&ns, vec![Mutation::create("thing", title("two"))])?;
        s.journal().snapshot(&ns)?;
        s.apply(&ns, vec![Mutation::create("thing", title("tail"))])?;
    }
    let gd = repo.display().to_string();
    let head = git(&["--git-dir", &gd, "rev-parse", "refs/pim/d22/wal"])?
        .trim()
        .to_string();
    let refs_pre = git(&[
        "--git-dir",
        &gd,
        "for-each-ref",
        "--format=%(refname) %(objectname)",
        "refs/pim/",
    ])?;

    // Hand-injection: a NEWER current-version snapshot with a garbage payload.
    let meta = format!(
        r#"{{"format":"pim-snapshot","version":1,"ns":"d22","count":3,"wal_head":"{head}"}}"#
    );
    let meta_path = dir.join("meta.json");
    let cbor_path = dir.join("snapshot.cbor");
    std::fs::write(&meta_path, meta)?;
    std::fs::write(&cbor_path, b"\xff\xfe not cbor \x00")?;
    let mb = git(&[
        "--git-dir",
        &gd,
        "hash-object",
        "-w",
        &meta_path.display().to_string(),
    ])?;
    let cb = git(&[
        "--git-dir",
        &gd,
        "hash-object",
        "-w",
        &cbor_path.display().to_string(),
    ])?;
    let tree_spec = format!(
        "100644 blob {}\tmeta.json\n100644 blob {}\tsnapshot.cbor\n",
        mb.trim(),
        cb.trim()
    );
    let tree_file = dir.join("tree.txt");
    std::fs::write(&tree_file, tree_spec)?;
    let tree = {
        let out = crate::isolation::git_command()
            .args(["--git-dir", &gd, "mktree"])
            .stdin(std::fs::File::open(&tree_file)?)
            .output()?;
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    let commit = git(&[
        "-c",
        "user.name=injector",
        "-c",
        "user.email=injector@invalid",
        "--git-dir",
        &gd,
        "commit-tree",
        &tree,
        "-m",
        "hand-injected corrupt snapshot",
    ])?;
    let newest = pim_git::GitJournal::open(&repo)?
        .snapshots(&ns)?
        .last()
        .map(|(ms, _)| *ms)
        .unwrap_or(0)
        + 1_000_000;
    git(&[
        "--git-dir",
        &gd,
        "update-ref",
        &format!("refs/pim/d22/snapshots/{newest}"),
        commit.trim(),
    ])?;

    // The WAL is intact: a fresh repo holding only the WAL replays fully.
    let fw = dir.join("fullwal.git");
    pim_git::GitJournal::init_bare(&fw)?;
    git(&[
        "--git-dir",
        &fw.display().to_string(),
        "fetch",
        "--no-tags",
        "--quiet",
        &gd,
        "+refs/pim/*/wal:refs/pim/*/wal",
    ])?;
    let full = pim_git::GitJournal::open(&fw)?.replay(&ns);
    let wal_intact = full.as_ref().is_ok_and(|v| v.len() == 3);
    let res = pim_git::GitJournal::open(&repo)?.replay(&ns);
    let refs_post = git(&[
        "--git-dir",
        &gd,
        "for-each-ref",
        "--format=%(refname) %(objectname)",
        "refs/pim/",
    ])?;
    Ok(json!({
        "owner": "#22",
        "provenance": "hand-injected: a newer refs/pim/d22/snapshots/<ms> commit with valid pim-snapshot v1 meta.json naming the current wal_head but an undecodable snapshot.cbor; WAL written by valid writers and untouched",
        "operation": "pim_git::GitJournal::replay",
        "wal_head": head,
        "refs_before_injection": refs_pre.lines().collect::<Vec<_>>(),
        "refs_after_replay": refs_post.lines().collect::<Vec<_>>(),
        "wal_intact": wal_intact,
        "full_wal_count": full.as_ref().map(Vec::len).ok(),
        "replay_ok": res.is_ok(),
        "replay_error_code": res.as_ref().err().map(|e| e.code()),
        "replay_error": res.as_ref().err().map(|e| e.to_string()),
        "replay_equals_full_wal": match (&res, &full) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        },
    }))
}
