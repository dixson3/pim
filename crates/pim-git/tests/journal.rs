mod common;

use std::process::Command;

use pim_core::ids::{Namespace, NodeId, ReplicaId};
use pim_core::{Error, Iota, Journal, MemoryJournal, Op, Store};
use pim_git::GitJournal;

fn iota(lamport: u64, replica: &str, ns: &str, at: i64) -> Iota {
    Iota {
        lamport,
        replica: ReplicaId::new(replica),
        at,
        ns: Namespace::new(ns),
        target: NodeId::ZERO,
        by: None,
        op: Op::Reopen,
    }
}

fn git(dir: &std::path::Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .expect("git on PATH");
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Same mutation stream into a memory-backed and a git-backed store (bare
/// tempdir repo), then a cold rebuild of the repo in a fresh store.
#[test]
fn rebuild_equivalence_memory_vs_git_bare() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("journal.git");

    let mut mem = Store::new(MemoryJournal::new(), common::replica());
    let mut git = Store::new(GitJournal::init_bare(&path).unwrap(), common::replica());

    let created_mem = common::drive(&mut mem);
    let created_git = common::drive(&mut git);
    assert_eq!(created_mem, created_git, "derived ids must match");

    assert_eq!(
        common::normalized_nodes(mem.projection()),
        common::normalized_nodes(git.projection())
    );
    assert!(!mem.projection().is_empty());
    assert_eq!(mem.clock().lamport(), git.clock().lamport());

    let ns = common::ns();
    let mem_iotas: Vec<Iota> = mem
        .journal()
        .replay(&ns)
        .unwrap()
        .into_iter()
        .map(common::normalize_iota)
        .collect();
    let git_iotas: Vec<Iota> = git
        .journal()
        .replay(&ns)
        .unwrap()
        .into_iter()
        .map(common::normalize_iota)
        .collect();
    assert_eq!(mem_iotas, git_iotas);

    // Cold rebuild from the repo: exact equality with the live git store.
    let live = git.projection().clone();
    let mut reopened = Store::new(GitJournal::open(&path).unwrap(), common::replica());
    assert!(reopened.projection().is_empty());
    reopened.rebuild().unwrap();
    assert_eq!(reopened.projection(), &live);
    assert_eq!(reopened.clock().lamport(), git.clock().lamport());

    // Five batches -> five WAL commits.
    assert_eq!(reopened.journal().event_ids(&ns).unwrap().len(), 5);
}

/// Object layout: one commit per append; tree = meta.json + one chunk at
/// events/YYYY/MM/DD/<blake2b>.bin; chunk starts with the magic; no
/// working-tree files for the non-bare shape.
#[test]
fn object_layout_matches_grite_wal() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("repo");
    let mut j = GitJournal::init(&path).unwrap();
    let ns = Namespace::new("local");

    // 1_700_000_000_000 ms = 2023-11-14 UTC.
    let first = [iota(1, "a", "local", 1_700_000_000_000)];
    let second = [
        iota(2, "a", "local", 1_700_000_000_000),
        iota(3, "a", "local", 1_700_000_000_000),
    ];
    j.append(&ns, &first).unwrap();
    j.append(&ns, &second).unwrap();

    let wal_ref = "refs/pim/local/wal";
    let log = git(&path, &["log", "--format=%H %an <%ae> %s", wal_ref]);
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(lines.len(), 2, "two appends -> two commits:\n{log}");
    assert!(lines[0].ends_with("pim <pim@local> pim append ns=local count=2"));
    assert!(lines[1].ends_with("pim <pim@local> pim append ns=local count=1"));
    let head = lines[0].split(' ').next().unwrap();
    assert_eq!(
        j.wal_head(&ns).unwrap().unwrap().to_string(),
        head,
        "wal_head() is the ref target"
    );

    let ids = j.event_ids(&ns).unwrap();
    assert_eq!(ids.len(), 2);

    for (commit, batch, expected_id) in [
        (lines[1], &first[..], &ids[0]),
        (lines[0], &second[..], &ids[1]),
    ] {
        let commit = commit.split(' ').next().unwrap();
        let files = git(&path, &["ls-tree", "-r", "--name-only", commit]);
        let mut files: Vec<&str> = files.lines().collect();
        files.sort_unstable();
        assert_eq!(files.len(), 2, "tree of {commit}: {files:?}");
        assert_eq!(files[1], "meta.json");
        let chunk_path = files[0];
        assert_eq!(
            chunk_path,
            format!("events/2023/11/14/{expected_id}.bin"),
            "chunk path is dated by the first iota and named by the event id"
        );

        // meta.json names the chunk and the count.
        let meta = git(&path, &["show", &format!("{commit}:meta.json")]);
        let meta: serde_json::Value = serde_json::from_str(&meta).unwrap();
        assert_eq!(meta["format"], "pim-wal");
        assert_eq!(meta["version"], 1);
        assert_eq!(meta["ns"], "local");
        assert_eq!(meta["count"], batch.len());
        assert_eq!(meta["chunk"], chunk_path);

        // Chunk bytes: magic, then the payload whose BLAKE2b-256 is the name.
        let bytes = Command::new("git")
            .arg("-C")
            .arg(&path)
            .args(["show", &format!("{commit}:{chunk_path}")])
            .output()
            .unwrap()
            .stdout;
        assert!(bytes.starts_with(b"GRITECNK"));
        let payload = pim_git::chunk_payload(&bytes).unwrap();
        assert_eq!(&pim_git::event_id_hex(payload), expected_id);
        assert_eq!(payload, pim_git::canonical_cbor(batch).unwrap());
        assert_eq!(pim_git::decode_chunk(&bytes).unwrap(), batch);
    }

    // Non-bare repo: nothing in the index, nothing in the worktree.
    assert_eq!(git(&path, &["ls-files"]).trim(), "");
    let entries: Vec<_> = std::fs::read_dir(&path)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(entries, vec![std::ffi::OsString::from(".git")]);
    // No branch was created either.
    assert_eq!(git(&path, &["branch", "--list"]).trim(), "");
}

/// Replay is identical with and without a snapshot; appends after the
/// snapshot are included.
#[test]
fn snapshot_replay_equivalence() {
    let dir = tempfile::tempdir().unwrap();
    let mut j = GitJournal::init_bare(dir.path().join("repo.git")).unwrap();
    let ns = Namespace::new("local");

    assert!(j.snapshot(&ns).unwrap().is_none(), "no WAL -> no snapshot");

    // Out-of-order lamports across appends so sorting matters.
    j.append(&ns, &[iota(5, "a", "local", 1), iota(2, "b", "local", 1)])
        .unwrap();
    j.append(&ns, &[iota(3, "a", "local", 2)]).unwrap();
    let before = j.replay(&ns).unwrap();
    assert_eq!(
        before.iter().map(|i| i.lamport).collect::<Vec<_>>(),
        vec![2, 3, 5]
    );

    let snap = j.snapshot(&ns).unwrap().expect("snapshot commit");
    let snaps = j.snapshots(&ns).unwrap();
    assert_eq!(snaps.len(), 1);
    assert_eq!(snaps[0].1, snap);
    let head = j.wal_head(&ns).unwrap().unwrap();
    let snap_meta = git(
        dir.path().join("repo.git").as_path(),
        &["show", &format!("{snap}:meta.json")],
    );
    assert!(
        snap_meta.contains(&head.to_string()),
        "snapshot meta names the wal head: {snap_meta}"
    );

    let after = j.replay(&ns).unwrap();
    assert_eq!(before, after);

    // A further append after the snapshot is replayed on top of it.
    j.append(&ns, &[iota(1, "c", "local", 3), iota(9, "a", "local", 3)])
        .unwrap();
    let with_tail = j.replay(&ns).unwrap();
    assert_eq!(
        with_tail.iter().map(|i| i.lamport).collect::<Vec<_>>(),
        vec![1, 2, 3, 5, 9]
    );
    // And a second snapshot (distinct ref even in the same millisecond).
    let snap2 = j.snapshot(&ns).unwrap().unwrap();
    assert_ne!(snap, snap2);
    assert_eq!(j.snapshots(&ns).unwrap().len(), 2);
    assert_eq!(j.replay(&ns).unwrap(), with_tail);

    // The WAL itself is untouched by snapshots: still three commits.
    assert_eq!(j.event_ids(&ns).unwrap().len(), 3);
}

#[test]
fn namespaces_are_isolated_and_validated() {
    let dir = tempfile::tempdir().unwrap();
    let mut j = GitJournal::init_bare(dir.path().join("repo.git")).unwrap();
    assert!(j.namespaces().unwrap().is_empty());

    let a = Namespace::new("alpha");
    let b = Namespace::new("beta");
    j.append(&b, &[iota(1, "r", "beta", 1)]).unwrap();
    j.append(&a, &[iota(1, "r", "alpha", 1), iota(2, "r", "alpha", 1)])
        .unwrap();
    j.append(&Namespace::new("empty"), &[]).unwrap();

    let names: Vec<String> = j
        .namespaces()
        .unwrap()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(names, vec!["alpha", "beta"]);

    let replay_a = j.replay(&a).unwrap();
    assert_eq!(replay_a.len(), 2);
    assert!(replay_a.iter().all(|i| i.ns == a));
    assert_eq!(j.replay(&b).unwrap().len(), 1);
    assert!(j.replay(&Namespace::new("unknown")).unwrap().is_empty());

    // Snapshot refs do not leak into namespaces().
    j.snapshot(&a).unwrap().unwrap();
    assert_eq!(j.namespaces().unwrap().len(), 2);

    for bad in ["", ".hidden", "x.lock", "a/b", "sp ace"] {
        let ns = Namespace::new(bad);
        let err = j.append(&ns, &[iota(1, "r", bad, 1)]).unwrap_err();
        assert!(matches!(err, Error::InvalidArgs(_)), "{bad}: {err}");
        assert!(j.replay(&ns).is_err(), "{bad}");
        assert!(j.wal_head(&ns).is_err(), "{bad}");
    }
    assert_eq!(j.namespaces().unwrap().len(), 2);
}

#[test]
fn open_rejects_non_repo() {
    let dir = tempfile::tempdir().unwrap();
    let err = GitJournal::open(dir.path().join("nothing")).unwrap_err();
    assert_eq!(err.exit_code(), 5, "not a repo is an environment error");
}
