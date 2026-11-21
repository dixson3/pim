//! Complete-command transactions at the application layer
//! (`Context::transact`): every store write of one command — several
//! `apply` calls, `_config` updates (app import, namespace, settings,
//! binding) and user-namespace writes — commits together or not at all,
//! on a real durable store (the Git reference backend, since SQLite was
//! retired; the LadybugDB path is covered by `ladybug_documents`), checked
//! by reopening the store from disk.

use std::path::{Path, PathBuf};

use pim_app::node::{CreateArgs, NodeCommand};
use pim_app::store::OpenMode;
use pim_app::{Context, StoreLocator, open};
use pim_core::{Error, GraphRead, Journal, Namespace};
use pim_git::GitJournal;

fn db(dir: &Path) -> PathBuf {
    dir.join("pim.git")
}

fn locator(dir: &Path) -> StoreLocator {
    StoreLocator {
        store: Some(format!("git:{}", db(dir).display())),
        namespace: Some("work".into()),
        actor: Some("tester".into()),
        ..StoreLocator::default()
    }
}

fn create(kind: &str, title: &str) -> NodeCommand {
    NodeCommand::Create(CreateArgs {
        kind: kind.into(),
        props: vec![],
        prop_strs: vec![format!("title={title}")],
        labels: vec![],
        by: None,
    })
}

/// Iotas durably in the store file (a fresh handle, not the test's).
fn journal_len(dir: &Path) -> usize {
    let j = GitJournal::open(db(dir)).unwrap();
    j.namespaces()
        .unwrap()
        .iter()
        .map(|ns| j.replay(ns).unwrap().len())
        .sum()
}

fn titles(cx: &Context, ns: &str) -> Vec<String> {
    let nodes = match &cx.handle.opened {
        pim_app::store::Opened::Git(s) => s.nodes_in(&Namespace::new(ns)).unwrap(),
        _ => panic!("expected git"),
    };
    let mut t: Vec<String> = nodes
        .iter()
        .filter_map(|n| {
            n.props
                .get("title")
                .and_then(|v| v.as_str())
                .map(String::from)
        })
        .collect();
    t.sort();
    t
}

fn reopen(dir: &Path) -> Context {
    open(&locator(dir), dir, OpenMode::Existing).unwrap()
}

#[test]
fn real_multi_stage_init_commits_all_config_and_namespace_writes() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = open(&locator(dir.path()), dir.path(), OpenMode::Create).unwrap();
    assert_eq!(journal_len(dir.path()), 0);
    // `init` imports the spec, records the namespace, settings and binding:
    // several `_config` applies in one command.
    pim_app::init::run_in(&mut cx, dir.path(), Some("issue"), &Default::default()).unwrap();
    assert!(
        !cx.handle.opened.in_transaction(),
        "command closed its transaction"
    );
    let after_init = journal_len(dir.path());
    assert!(
        after_init >= 3,
        "init wrote spec, namespace and binding ({after_init})"
    );

    // A fresh handle sees the binding: everything was committed.
    let mut fresh = reopen(dir.path());
    let resolved = fresh.enter_user().unwrap().clone();
    assert_eq!(resolved.app(), Some("issue"));
    let (v, _) = pim_app::node::run_in(&create("task", "t1"), &mut fresh).unwrap();
    assert_eq!(v["app"], "issue");
    assert_eq!(journal_len(dir.path()), after_init + 1);
}

#[test]
fn failure_after_earlier_stages_rolls_back_config_and_user_writes() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = open(&locator(dir.path()), dir.path(), OpenMode::Create).unwrap();
    pim_app::node::run_in(&create("anything", "seed"), &mut cx).unwrap();
    let before = journal_len(dir.path());
    assert_eq!(before, 1);

    // One composite command: init (config stages) + a user write, then a
    // refusal from a later stage (the newly bound app has no `anything`).
    let err = cx
        .transact(|cx| {
            pim_app::init::run_in(cx, dir.path(), Some("issue"), &Default::default())?;
            pim_app::node::run_in(&create("task", "inside"), cx)?;
            assert_eq!(cx.resolved.as_ref().unwrap().app(), Some("issue"));
            pim_app::node::run_in(&create("anything", "refused"), cx)?;
            Ok(())
        })
        .unwrap_err();
    assert_eq!(err.code(), "appspec_violation");
    assert!(!cx.handle.opened.in_transaction());

    // Nothing from any stage is durable or visible; the cached `_config`
    // view was re-folded from committed state.
    assert_eq!(journal_len(dir.path()), before);
    assert_eq!(titles(&cx, "work"), vec!["seed"]);
    assert!(cx.view.bindings.is_empty());
    assert!(cx.view.specs.is_empty());
    let mut fresh = reopen(dir.path());
    assert_eq!(fresh.enter_user().unwrap().app(), None);
    assert_eq!(titles(&fresh, "work"), vec!["seed"]);

    // The same handle keeps working in generic mode afterwards.
    pim_app::node::run_in(&create("anything", "after"), &mut cx).unwrap();
    assert_eq!(journal_len(dir.path()), before + 1);
}

#[test]
fn non_store_error_in_a_command_rolls_back_its_writes() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = open(&locator(dir.path()), dir.path(), OpenMode::Create).unwrap();
    let err = cx
        .transact(|cx| {
            pim_app::node::run_in(&create("anything", "a"), cx)?;
            pim_app::node::run_in(&create("anything", "b"), cx)?;
            Err::<(), _>(Error::InvalidArgs("caller refused after writing".into()))
        })
        .unwrap_err();
    assert_eq!(err.code(), "invalid_args");
    assert_eq!(journal_len(dir.path()), 0);
    assert!(titles(&cx, "work").is_empty());
}

#[test]
fn nested_command_failure_keeps_outer_command_writes() {
    let dir = tempfile::tempdir().unwrap();
    let mut cx = open(&locator(dir.path()), dir.path(), OpenMode::Create).unwrap();
    cx.transact(|cx| {
        pim_app::node::run_in(&create("anything", "outer"), cx)?;
        // A nested verb that fails runs under a savepoint: only it rolls back.
        let inner = pim_app::node::run_in(
            &NodeCommand::Create(CreateArgs {
                kind: String::new(),
                props: vec![],
                prop_strs: vec![],
                labels: vec![],
                by: None,
            }),
            cx,
        );
        assert_eq!(inner.unwrap_err().code(), "invalid_args");
        // Reads inside the command see its own uncommitted writes.
        assert_eq!(titles(cx, "work"), vec!["outer"]);
        assert_eq!(journal_len(dir.path()), 0, "nothing durable before commit");
        pim_app::node::run_in(&create("anything", "second"), cx)?;
        Ok(())
    })
    .unwrap();
    assert_eq!(journal_len(dir.path()), 2);
    assert_eq!(titles(&reopen(dir.path()), "work"), vec!["outer", "second"]);
}
