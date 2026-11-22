//! Runtime operations on an instance (contracts.md C8.1): `claim`, `close`
//! (complete) and `reopen` through the bound app's `[[commands]]`; prop
//! set/unset (non-reserved, status through the app's transitions) and label
//! add/remove through the same pinned dispatch as `pim node update`; plus
//! read-only `show`, `ready` and a summary. Every write goes through
//! [`Instance::dispatch_as`], so app rules (`refuse_if`, transitions,
//! required props, label sets) apply and each operation is one atomic
//! `Store::apply`.

use std::collections::BTreeMap;

use pim_core::{ActorId, Error, Mutation, Op};
use pim_document::profile::{ALIAS_LABEL_PREFIX, NODE_RESERVED_PROPS};
use pim_document::{Code, Diagnostic};
use serde_json::{Value, json};

use super::{DocumentError, Instance};
use crate::node::{node_json, status_of, status_ops, title_of};
use crate::store::with_store;

/// A batch of prop/label changes on one node, applied atomically (one
/// `Store::apply`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SetRequest {
    /// Props to set (`status` moves through the app's transitions).
    pub sets: Vec<(String, Value)>,
    /// Props to unset (written as `null`, like `pim node update --set k=null`).
    pub unsets: Vec<String>,
    /// Labels to add.
    pub add_labels: Vec<String>,
    /// Labels to remove.
    pub rm_labels: Vec<String>,
}

impl SetRequest {
    /// Refuse loader-owned keys and labels (C3.7, C8.2): the `app` /
    /// `app_hash` stamps and the `pim-alias:` carriers.
    fn check(&self, alias: &str) -> Result<(), DocumentError> {
        let reserved_key = self
            .sets
            .iter()
            .map(|(k, _)| k)
            .chain(&self.unsets)
            .find(|k| NODE_RESERVED_PROPS.contains(&k.as_str()));
        let reserved_label = self
            .add_labels
            .iter()
            .chain(&self.rm_labels)
            .find(|l| l.starts_with(ALIAS_LABEL_PREFIX));
        let what = match (reserved_key, reserved_label) {
            (Some(k), _) => format!("prop `{k}` is written by the loader only"),
            (None, Some(l)) => format!("label `{l}` is an alias carrier and is immutable"),
            (None, None) => {
                if self.sets.is_empty()
                    && self.unsets.is_empty()
                    && self.add_labels.is_empty()
                    && self.rm_labels.is_empty()
                {
                    return Err(Error::InvalidArgs(
                        "nothing to set: give a prop, an unset or a label".into(),
                    )
                    .into());
                }
                return Ok(());
            }
        };
        Err(DocumentError::Diagnostics(vec![
            Diagnostic::error(Code::ReservedProperty, None, what).with_alias(alias),
        ]))
    }
}

/// A compact view of an instance.
#[derive(Clone, Debug, PartialEq)]
pub struct Summary(pub Value);

fn args_for(id: &pim_core::NodeId) -> BTreeMap<String, String> {
    BTreeMap::from([("id".to_string(), id.to_hex())])
}

impl Instance {
    /// Claim node `alias` through the bound app's `claim` command
    /// (issue app: `in_progress`, `assignee` = actor, refused with
    /// `conflict` if assigned to someone else). `by` overrides the actor.
    pub fn claim(&mut self, alias: &str, by: Option<&str>) -> Result<Value, DocumentError> {
        let id = self.node_id(alias)?;
        Ok(self.run_command("claim", &args_for(&id), by)?.0)
    }

    /// Complete node `alias` through the bound app's `close` command.
    pub fn close(
        &mut self,
        alias: &str,
        reason: Option<&str>,
        by: Option<&str>,
    ) -> Result<Value, DocumentError> {
        let id = self.node_id(alias)?;
        let mut args = args_for(&id);
        if let Some(r) = reason {
            args.insert("reason".into(), r.into());
        }
        Ok(self.run_command("close", &args, by)?.0)
    }

    /// Reopen node `alias` through the bound app's `reopen` command.
    pub fn reopen(&mut self, alias: &str, by: Option<&str>) -> Result<Value, DocumentError> {
        let id = self.node_id(alias)?;
        Ok(self.run_command("reopen", &args_for(&id), by)?.0)
    }

    /// Apply a [`SetRequest`] to node `alias` as one atomic batch, through
    /// the pinned dispatch (the bound spec validates every op, so a status
    /// change obeys the app's transitions). On any error nothing is
    /// written.
    pub fn set(
        &mut self,
        alias: &str,
        req: &SetRequest,
        by: Option<&str>,
    ) -> Result<Value, DocumentError> {
        req.check(alias)?;
        let id = self.node_id(alias)?;
        let actor = by.map_or_else(|| self.loaded.actor.clone(), str::to_string);
        // P6: a process with a running run keeps its definition; checked
        // after the apply, rolled back on refusal (as `update`).
        let replica = self.store.clock().replica().clone();
        let spec = self.store.appspec().cloned();
        let backup = self.store.journal().clone();
        let out = self
            .set_unchecked(&actor, id, req)
            .map_err(super::process::classify)?;
        if let Err(e) = crate::process::check_running_runs(&self.store, &self.ns()) {
            let mut s = pim_core::Store::open(backup, replica)?;
            s.set_appspec(spec);
            self.store = s;
            return Err(super::process::classify(e.into()));
        }
        Ok(out)
    }

    fn set_unchecked(
        &mut self,
        actor: &str,
        id: pim_core::NodeId,
        req: &SetRequest,
    ) -> Result<Value, DocumentError> {
        self.dispatch_as(actor, |cx| {
            let ctx = cx.user()?;
            let u = &ctx.info;
            let ns = u.resolved.ns.clone();
            let by = Some(ActorId::new(u.actor_for(None)));
            with_store!(&mut *ctx.opened, s => -> pim_core::Result<Value> {
                let node = pim_core::GraphRead::node(&*s, &id)?
                    .ok_or_else(|| Error::NotFound(format!("node {id}")))?;
                let mut ops = Vec::new();
                for (k, v) in &req.sets {
                    if k == pim_core::appspec::STATUS_PROP {
                        let st = v.as_str().ok_or_else(|| {
                            Error::InvalidArgs("status must be a string".into())
                        })?;
                        ops.extend(status_ops(&node, st, None));
                    } else {
                        ops.push(Op::Set { field: k.clone(), value: v.clone() });
                    }
                }
                for k in &req.unsets {
                    ops.push(Op::Set { field: k.clone(), value: Value::Null });
                }
                ops.extend(req.add_labels.iter().map(|l| Op::LabelAdd { label: l.clone() }));
                ops.extend(req.rm_labels.iter().map(|l| Op::LabelRemove { label: l.clone() }));
                let muts = ops
                    .into_iter()
                    .map(|op| {
                        let mut m = Mutation::on(id, op);
                        m.by = by.clone();
                        m
                    })
                    .collect();
                // The validated apply of every generic verb (run-state and
                // completion guards, ADR 0019).
                crate::process::guarded_apply(s, &ns, muts)?;
                let node = pim_core::GraphRead::node(&*s, &id)?.ok_or_else(|| Error::NotFound(format!("node {id}")))?;
                Ok(json!({"node": node_json(&node)}))
            })
        })
    }

    /// Node `alias` as JSON (`pim node show` shape plus its alias).
    pub fn show(&self, alias: &str) -> Result<Value, DocumentError> {
        let id = self.node_id(alias)?;
        let n = pim_core::GraphRead::node(&self.store, &id)?
            .ok_or_else(|| Error::NotFound(format!("node {id}")))?;
        Ok(json!({"alias": alias, "node": node_json(&n)}))
    }

    /// Instance summary: id, namespace, app, revision, event count and one
    /// row per live user node (alias, id, kind, effective status, title),
    /// sorted by alias (unaliased nodes by id, after the aliased ones).
    pub fn summary(&self) -> Summary {
        let map = self.aliases();
        let ns = self.ns();
        let mut rows: Vec<(Option<String>, Value)> = self
            .store
            .nodes(&ns)
            .filter(|n| !n.tombstoned)
            .map(|n| {
                let alias = map.alias_of(&n.id);
                (
                    alias.clone(),
                    json!({
                        "alias": alias,
                        "id": n.id.to_hex(),
                        "kind": n.kind,
                        "status": status_of(n),
                        "title": title_of(n),
                    }),
                )
            })
            .collect();
        rows.sort_by(|a, b| {
            (a.0.is_none(), &a.0, a.1["id"].as_str()).cmp(&(
                b.0.is_none(),
                &b.0,
                b.1["id"].as_str(),
            ))
        });
        let events = self.store.journal().len();
        Summary(json!({
            "instance_id": self.loaded.instance_id,
            "namespace": self.loaded.namespace,
            "app": {"name": self.loaded.app.name, "hash": self.loaded.app.hash},
            "definition": {
                "id": self.loaded.definition_id,
                "semantic_sha256": self.loaded.semantic_hash,
                "source_sha256": self.loaded.source_hash,
                "source": self.loaded.source,
            },
            "frontier": self.frontier(),
            "events": events,
            "nodes": rows.into_iter().map(|(_, v)| v).collect::<Vec<_>>(),
        }))
    }
}
