//! [`Context`]: an opened store plus everything a verb needs to resolve
//! namespace and app — the plain-data seam shared by the CLI and the
//! language bindings.
//!
//! A `Context` keeps the store handle for its whole lifetime, but every verb
//! entry re-folds `_config`, recomputes [`Resolved`] and re-attaches the
//! right spec to the handle ([`Opened::set_spec`]): the built-in `_config`
//! spec for config writes ([`Context::enter_config`]), the bound spec unless
//! `raw` for user-namespace work ([`Context::enter_user`]). So an `init` or
//! `app bind` made through a handle is visible to the next call on the same
//! handle, exactly as the CLI resolves afresh per invocation.
//!
//! Every public verb entry point runs as **one complete command** through
//! [`Context::transact`]: all of its store writes — several `apply` calls,
//! `_config` updates (app import/bind, namespace records, lineage) and the
//! user-namespace writes — are journaled together at the end of the
//! command, or not at all. Reads inside the command see its own earlier
//! writes; nothing becomes visible to the journal (or, later, to other
//! clients) before commit. A command nested inside another runs under a
//! savepoint.

use std::path::{Path, PathBuf};

use pim_core::Result;

use crate::config::{self, ConfigView, Resolved, UserCtx, UserInfo};
use crate::store::{self, OpenMode, Opened, StoreHandle, StoreLocator, with_store};

/// An opened store and its resolution inputs.
pub struct Context {
    /// Store, namespace and app selection (the global options).
    pub locator: StoreLocator,
    /// Working directory (discovery, relative paths). Gate commands do not
    /// use it: they run in the `gate.resolve` `cwd` argument when given,
    /// otherwise in the process's working directory.
    pub cwd: PathBuf,
    /// Default actor when a verb gets no `by` (never read from the env here).
    pub actor: Option<String>,
    /// Bypass AppSpec validation; the actor is recorded as `raw:<actor>`.
    pub raw: bool,
    /// Store URI (the envelope `store` field).
    pub store_uri: String,
    /// The open store handle and where it was resolved from.
    pub handle: StoreHandle,
    /// `_config`, folded at the last verb entry.
    pub view: ConfigView,
    /// Namespace/binding/spec from the last [`Context::enter_user`].
    pub resolved: Option<Resolved>,
}

thread_local! {
    static LAST_RECEIPT: std::cell::RefCell<Option<pim_core::authority::CommandReceipt>> =
        const { std::cell::RefCell::new(None) };
}

/// Take (and clear) the durable receipt of the last top-level command this
/// thread committed through [`Context::transact`] on a journal-authority
/// store. Front ends call it after a verb to report the receipt; nested
/// commands (savepoints) never record one.
pub fn take_last_receipt() -> Option<pim_core::authority::CommandReceipt> {
    LAST_RECEIPT.with(|r| r.borrow_mut().take())
}

/// Clear any recorded receipt (before a front-end verb starts).
pub fn clear_last_receipt() {
    LAST_RECEIPT.with(|r| *r.borrow_mut() = None);
}

/// Open the store described by `locator` (discovery starts at `cwd`).
pub fn open(locator: &StoreLocator, cwd: &Path, mode: OpenMode) -> Result<Context> {
    Context::open(locator, cwd, mode)
}

impl Context {
    /// Resolve and open the store, fold `_config` (codec checked first).
    pub fn open(locator: &StoreLocator, cwd: &Path, mode: OpenMode) -> Result<Context> {
        Self::from_handle(locator, cwd, store::open(locator, cwd, mode)?)
    }

    /// Fold the configuration and build a context for an already opened store.
    pub fn from_handle(locator: &StoreLocator, cwd: &Path, handle: StoreHandle) -> Result<Context> {
        let view = with_store!(&handle.opened, s => config::fold(s))?;
        Ok(Context {
            locator: locator.clone(),
            cwd: cwd.to_path_buf(),
            actor: locator.actor.clone(),
            raw: locator.raw,
            store_uri: handle.uri.to_string(),
            handle,
            view,
            resolved: None,
        })
    }

    /// Wrap a private in-memory store (plan P2): the same verb, command and
    /// builtin dispatch as an opened LadybugDB store, over
    /// [`Opened::Memory`]. Nothing is discovered or read from disk: the
    /// locator's `store` is ignored, `cwd` only resolves relative paths,
    /// and the replica is the store's own. Gate commands follow the
    /// locator's [`crate::GateCommandPolicy`] (default: refuse).
    pub fn in_memory(
        store: pim_core::Store<pim_core::MemoryJournal>,
        locator: &StoreLocator,
        cwd: &Path,
    ) -> Result<Context> {
        let replica = store.clock().replica().to_string();
        let handle = StoreHandle {
            uri: store::StoreUri::Memory,
            source: store::StoreSource::Memory,
            replica,
            local: None,
            opened: Opened::Memory(store),
        };
        let view = with_store!(&handle.opened, s => config::fold(s))?;
        Ok(Context {
            locator: StoreLocator {
                store: None,
                ..locator.clone()
            },
            cwd: cwd.to_path_buf(),
            actor: locator.actor.clone(),
            raw: locator.raw,
            store_uri: handle.uri.to_string(),
            handle,
            view,
            resolved: None,
        })
    }

    /// Wrap a caller-supplied reference journal: the same verb, command and
    /// builtin dispatch over [`Opened::Reference`]. For regression oracles
    /// only. Nothing is discovered; `uri` is only the label
    /// reported as the envelope `store`, never opened.
    pub fn with_reference(
        store: pim_core::Store<store::ReferenceJournal>,
        uri: store::StoreUri,
        locator: &StoreLocator,
        cwd: &Path,
    ) -> Result<Context> {
        let replica = store.clock().replica().to_string();
        let handle = StoreHandle {
            uri,
            source: store::StoreSource::Reference,
            replica,
            local: None,
            opened: Opened::Reference(store),
        };
        let view = with_store!(&handle.opened, s => config::fold(s))?;
        Ok(Context {
            locator: StoreLocator {
                store: None,
                ..locator.clone()
            },
            cwd: cwd.to_path_buf(),
            actor: locator.actor.clone(),
            raw: locator.raw,
            store_uri: handle.uri.to_string(),
            handle,
            view,
            resolved: None,
        })
    }

    /// Another client session on the same in-process LadybugDB store (a
    /// `ladybug-memory:` store, or a persistent store this process owns
    /// exclusively): its own native connection, writer replica `replica`,
    /// default actor `actor` and app context, sharing the store object.
    /// Writes of all sessions serialize on the store's writer lock and each
    /// command's checks read current committed state. Other backends are
    /// `unsupported` (an owner-served store gets a new session by opening
    /// it again).
    pub fn new_session(&self, replica: &str, actor: Option<String>) -> Result<Context> {
        let opened = match &self.handle.opened {
            #[cfg(feature = "ladybug")]
            Opened::Ladybug(l) => {
                Opened::Ladybug(l.new_session(pim_core::ReplicaId::new(replica))?)
            }
            // Without the `ladybug` feature every handle takes this arm.
            other => Err::<Opened, _>(pim_core::Error::Unsupported(format!(
                "a new session on the same handle needs an in-process LadybugDB store, not {}",
                other.backend()
            )))?,
        };
        let handle = StoreHandle {
            uri: self.handle.uri.clone(),
            source: self.handle.source,
            replica: replica.to_string(),
            local: self.handle.local.clone(),
            opened,
        };
        let view = with_store!(&handle.opened, s => config::fold(s))?;
        Ok(Context {
            locator: StoreLocator {
                replica: Some(replica.to_string()),
                actor: actor.clone(),
                ..self.locator.clone()
            },
            cwd: self.cwd.clone(),
            actor,
            raw: self.raw,
            store_uri: self.store_uri.clone(),
            handle,
            view,
            resolved: None,
        })
    }

    /// Re-fold `_config`.
    pub fn refresh(&mut self) -> Result<()> {
        // A read session folded this immutable configuration at capture time.
        if matches!(self.handle.opened, Opened::EdnSnapshot { .. }) {
            return Ok(());
        }
        self.view = with_store!(&self.handle.opened, s => config::fold(s))?;
        Ok(())
    }

    /// Verb entry for `_config` work: re-fold and attach the `_config` spec.
    pub fn enter_config(&mut self) -> Result<()> {
        self.refresh()?;
        self.handle.opened.set_spec(Some(config::config_spec()));
        Ok(())
    }

    /// Resolve namespace/binding/spec against the current `_config` without
    /// touching the handle's spec.
    pub fn resolve(&self) -> Result<Resolved> {
        config::resolve(&self.view, &self.locator, self.handle.local.as_ref())
    }

    /// Verb entry for user-namespace work: re-fold, resolve, and attach the
    /// bound spec unless `raw` (generic mode attaches nothing).
    pub fn enter_user(&mut self) -> Result<&Resolved> {
        self.refresh()?;
        self.handle.opened.set_spec(None);
        let resolved = self.resolve()?;
        if !self.raw {
            self.handle.opened.set_spec(resolved.spec.clone());
        }
        Ok(self.resolved.insert(resolved))
    }

    /// [`Context::enter_user`], split into the resolution info and the
    /// mutable store handle.
    pub fn user(&mut self) -> Result<UserCtx<'_>> {
        let resolved = self.enter_user()?.clone();
        Ok(UserCtx {
            info: UserInfo {
                store_uri: self.store_uri.clone(),
                resolved,
                raw: self.raw,
                actor: self.actor.clone(),
            },
            opened: &mut self.handle.opened,
        })
    }

    /// Run `f` as one complete application command on this context's store.
    ///
    /// With no transaction open: begin, run `f`, commit. Any error from `f`
    /// or from the commit rolls back every write `f` made (all stages, all
    /// namespaces) and is returned unchanged. Inside an open transaction
    /// (a command composed of commands) `f` runs under a savepoint and the
    /// outer command decides the final outcome. After a rollback the cached
    /// `_config` view is re-folded from the committed state (best effort;
    /// the original error is preserved).
    pub fn transact<T>(&mut self, f: impl FnOnce(&mut Context) -> Result<T>) -> Result<T> {
        let sp = if self.handle.opened.in_transaction() {
            Some(self.handle.opened.savepoint()?)
        } else {
            self.handle.opened.begin()?;
            None
        };
        let out = f(self);
        // ADR 0020: an offline store is read-only; a command that wrote is
        // refused and its writes discarded.
        let out = match out {
            Ok(_)
                if sp.is_none()
                    && matches!(&self.handle.opened, Opened::EdnSnapshot { store, .. } if !store.pending().is_empty()) =>
            {
                Err(pim_core::Error::Unsupported(
                    "read_only: a read session cannot commit writes".into(),
                ))
            }
            Ok(_)
                if sp.is_none()
                    && matches!(self.handle.uri, store::StoreUri::Offline(_))
                    && matches!(&self.handle.opened, Opened::Memory(s) if !s.pending().is_empty()) =>
            {
                Err(pim_core::Error::Unsupported(format!(
                    "read_only: {} is an offline inspection store; writes need a live store",
                    self.handle.uri
                )))
            }
            other => other,
        };
        let out = match (out, sp) {
            (Ok(v), Some(sp)) => self.handle.opened.release(sp).map(|()| v),
            (Ok(v), None) => self.handle.opened.commit().map(|report| {
                if let Some(r) = report.receipt {
                    LAST_RECEIPT.with(|slot| *slot.borrow_mut() = Some(r));
                }
                v
            }),
            (Err(e), Some(sp)) => {
                let _ = self.handle.opened.rollback_to(sp);
                Err(e)
            }
            (Err(e), None) => {
                let _ = self.handle.opened.rollback();
                Err(e)
            }
        };
        if out.is_err() {
            let _ = self.refresh();
        }
        out
    }

    /// The store handle.
    pub fn opened(&mut self) -> &mut Opened {
        &mut self.handle.opened
    }

    /// The acting actor for `by` (no `raw:` prefix).
    pub fn actor_of(&self, by: Option<&str>) -> String {
        store::actor(by, self.actor.as_deref())
    }

    /// The actor to record for `by`: `raw:`-prefixed under `raw`.
    pub fn actor_for(&self, by: Option<&str>, raw: bool) -> String {
        store::actor_for(by, self.actor.as_deref(), raw)
    }
}

// The tests open `ladybug-memory:` stores.
#[cfg(all(test, feature = "ladybug"))]
mod tests {
    use super::*;
    use crate::app::{AppCommand, BindArgs, NamespaceCommand};
    use crate::node::{CreateArgs, NodeCommand};

    fn locator(_dir: &Path) -> StoreLocator {
        StoreLocator {
            store: Some("ladybug-memory:".into()),
            namespace: Some("work".into()),
            actor: Some("tester".into()),
            ..StoreLocator::default()
        }
    }

    fn create(kind: &str) -> NodeCommand {
        NodeCommand::Create(CreateArgs {
            kind: kind.into(),
            props: vec![],
            prop_strs: vec!["title=t".into()],
            labels: vec![],
            by: None,
        })
    }

    /// `init` and `app bind` through one handle are visible to the next
    /// call on the same handle (spec re-attached per verb entry).
    #[test]
    fn context_rebinds_on_same_handle() {
        let dir = tempfile::tempdir().unwrap();
        let mut cx = open(&locator(dir.path()), dir.path(), OpenMode::Create).unwrap();
        // Generic mode: any kind goes, unstamped.
        let (v, _) = crate::node::run_in(&create("anything"), &mut cx).unwrap();
        assert_eq!(v["app"], serde_json::Value::Null);

        crate::init::run_in(&mut cx, dir.path(), Some("issue"), &Default::default()).unwrap();
        let (v, _) = crate::node::run_in(&create("task"), &mut cx).unwrap();
        assert_eq!(v["app"], "issue");
        let e = crate::node::run_in(&create("anything"), &mut cx).unwrap_err();
        assert_eq!(e.code(), "appspec_violation");

        // Rebind to guidance: `task` is no longer a kind.
        crate::app::run_namespace_in(
            &NamespaceCommand::Create(crate::app::NamespaceCreateArgs {
                ns: "other".into(),
                by: None,
            }),
            &mut cx,
        )
        .unwrap();
        crate::app::run_in(
            &AppCommand::Import(crate::app::ImportArgs {
                file: Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/guidance.app.edn"),
                name: None,
                by: None,
            }),
            &mut cx,
        )
        .unwrap();
        cx.locator.namespace = Some("other".into());
        let bind = AppCommand::Bind(BindArgs {
            ns: "other".into(),
            app: "guidance".into(),
            force: false,
            by: None,
        });
        crate::app::run_in(&bind, &mut cx).unwrap();
        let e = crate::node::run_in(&create("task"), &mut cx).unwrap_err();
        assert_eq!(e.code(), "appspec_violation");
        assert_eq!(cx.resolved.as_ref().unwrap().app(), Some("guidance"));

        // Raw bypasses the bound spec and skips the stamp.
        cx.raw = true;
        let (v, _) = crate::node::run_in(&create("task"), &mut cx).unwrap();
        assert!(v["node"]["props"].get("app").is_none());
    }
}
