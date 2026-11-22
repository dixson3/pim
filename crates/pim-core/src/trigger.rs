//! Triggers: synchronous, in-process subscriptions to store events.
//!
//! A trigger is a callback registered on a [`Store`] with
//! [`Store::on_close`] or [`Store::on_gate_resolved`]. After every
//! successful [`Store::apply`] the store derives [`Event`]s from the iotas it
//! just committed and runs the matching triggers, in registration order, one
//! event at a time in iota order.
//!
//! # Events
//!
//! * [`EventKind::Close`]: an `Op::Close` moved an open node to `closed`.
//! * [`EventKind::GateResolved`]: a gate node ([`crate::gate::is_gate`])
//!   went from unresolved to resolved — closed, or its `status` prop set to
//!   `resolved` (the fallback [`crate::gate`] uses when an app spec forbids
//!   `closed` for gates). Closing a gate therefore emits both events.
//!
//! Events are derived only from local `apply` calls. Iotas folded by
//! [`Store::rebuild`] (cold start, or after importing another replica's
//! events) emit
//! nothing: replaying history must not re-run side effects.
//!
//! # Dispatch is deterministic and non-recursive
//!
//! A trigger receives `&mut Store` and may write (that is how a loop re-pours
//! a formula partial). Writes made inside a trigger do not recurse: their
//! events are appended to the queue of the dispatch already in progress and
//! handled after the current event, breadth-first. There are no threads and
//! no reordering; the same writes against the same journal fire the same
//! triggers in the same order.
//!
//! Two bounds stop a runaway chain (a trigger whose writes keep re-firing
//! itself):
//!
//! * [`TriggerLimits::max_depth`]: an event caused by a write inside a
//!   trigger handling an event of depth `d` has depth `d + 1`; events deeper
//!   than the limit are dropped.
//! * [`TriggerLimits::max_events`]: the number of events one top-level
//!   `apply` may dispatch.
//!
//! Hitting a bound, or a trigger returning `Err`, does **not** undo anything
//! (the iotas are already committed) and does not make `apply` fail; the
//! failure is recorded as a [`TriggerFailure`] readable with
//! [`Store::trigger_failures`] / [`Store::take_trigger_failures`]. This
//! module writes nothing to stdout/stderr.

use std::collections::{BTreeSet, VecDeque};

use serde_json::Value;

use crate::gate::{STATUS_RESOLVED, is_gate};
use crate::ids::{Namespace, NodeId};
use crate::journal::Journal;
use crate::model::{Iota, Node, Op};
use crate::store::Store;
use crate::{Error, Result};

/// What happened.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EventKind {
    /// An open node was closed.
    Close,
    /// A gate became resolved.
    GateResolved,
}

/// One store event, delivered to the triggers subscribed to its kind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    /// The kind.
    pub kind: EventKind,
    /// Namespace of the node.
    pub ns: Namespace,
    /// The node closed / the gate resolved.
    pub node: NodeId,
    /// Lamport stamp of the iota that caused the event.
    pub lamport: u64,
    /// 0 for events from a direct `apply`; `d + 1` for events caused by a
    /// write made inside a trigger handling an event of depth `d`.
    pub depth: u32,
}

/// Handle returned by registration; pass to [`Store::remove_trigger`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TriggerId(u64);

/// Dispatch bounds. See the module docs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TriggerLimits {
    /// Deepest event dispatched (default 64).
    pub max_depth: u32,
    /// Events dispatched per top-level `apply` (default 1024).
    pub max_events: usize,
}

impl Default for TriggerLimits {
    fn default() -> Self {
        TriggerLimits {
            max_depth: 64,
            max_events: 1024,
        }
    }
}

/// Why a trigger (or the dispatch) did not complete.
#[derive(Debug)]
pub struct TriggerFailure {
    /// The event being handled (or dropped).
    pub event: Event,
    /// The trigger that failed; `None` when a dispatch bound dropped the
    /// event.
    pub trigger: Option<TriggerId>,
    /// The error.
    pub error: Error,
}

/// A trigger callback.
pub type TriggerFn<J> = Box<dyn FnMut(&mut Store<J>, &Event) -> Result<()> + Send>;

struct Handler<J: Journal> {
    id: TriggerId,
    kind: EventKind,
    f: TriggerFn<J>,
}

/// Per-store trigger state. Lives inside [`Store`].
pub(crate) struct Triggers<J: Journal> {
    handlers: Vec<Handler<J>>,
    next_id: u64,
    limits: TriggerLimits,
    queue: VecDeque<Event>,
    /// True while a dispatch loop is running (re-entrancy guard).
    dispatching: bool,
    /// Depth of the event whose handler is currently running.
    current_depth: u32,
    /// Ids removed while their handler was checked out for dispatch.
    removed: BTreeSet<TriggerId>,
    failures: Vec<TriggerFailure>,
    dispatched: u64,
}

impl<J: Journal> Default for Triggers<J> {
    fn default() -> Self {
        Triggers {
            handlers: Vec::new(),
            next_id: 0,
            limits: TriggerLimits::default(),
            queue: VecDeque::new(),
            dispatching: false,
            current_depth: 0,
            removed: BTreeSet::new(),
            failures: Vec::new(),
            dispatched: 0,
        }
    }
}

fn is_resolved(node: &Node) -> bool {
    !node.is_open() || node.props.get("status").and_then(Value::as_str) == Some(STATUS_RESOLVED)
}

/// Events caused by folding `iota`, given the target node `before` and
/// `after` the fold. Called by `Store::apply` for every committed iota.
pub(crate) fn derive_events(
    iota: &Iota,
    before: Option<&Node>,
    after: Option<&Node>,
    depth: u32,
    out: &mut Vec<Event>,
) {
    let (Some(before), Some(after)) = (before, after) else {
        return;
    };
    let ev = |kind| Event {
        kind,
        ns: iota.ns.clone(),
        node: iota.target,
        lamport: iota.lamport,
        depth,
    };
    if matches!(iota.op, Op::Close { .. }) && before.is_open() && !after.is_open() {
        out.push(ev(EventKind::Close));
    }
    if is_gate(after) && !is_resolved(before) && is_resolved(after) {
        out.push(ev(EventKind::GateResolved));
    }
}

impl<J: Journal> Store<J> {
    /// Run `f` after every local close of an open node.
    pub fn on_close<F>(&mut self, f: F) -> TriggerId
    where
        F: FnMut(&mut Store<J>, &Event) -> Result<()> + Send + 'static,
    {
        self.register_trigger(EventKind::Close, Box::new(f))
    }

    /// Run `f` after every local resolution of a gate.
    pub fn on_gate_resolved<F>(&mut self, f: F) -> TriggerId
    where
        F: FnMut(&mut Store<J>, &Event) -> Result<()> + Send + 'static,
    {
        self.register_trigger(EventKind::GateResolved, Box::new(f))
    }

    /// Register a boxed trigger for `kind`.
    pub fn register_trigger(&mut self, kind: EventKind, f: TriggerFn<J>) -> TriggerId {
        let t = &mut self.triggers;
        t.next_id += 1;
        let id = TriggerId(t.next_id);
        t.handlers.push(Handler { id, kind, f });
        id
    }

    /// Unregister a trigger. Safe to call from inside a trigger (including
    /// on itself): it will not run for later events. Returns false if `id`
    /// is unknown.
    pub fn remove_trigger(&mut self, id: TriggerId) -> bool {
        let t = &mut self.triggers;
        let before = t.handlers.len();
        t.handlers.retain(|h| h.id != id);
        if t.handlers.len() != before {
            return true;
        }
        if t.dispatching && id.0 <= t.next_id && !t.removed.contains(&id) {
            t.removed.insert(id);
            return true;
        }
        false
    }

    /// Replace the dispatch bounds.
    pub fn set_trigger_limits(&mut self, limits: TriggerLimits) {
        self.triggers.limits = limits;
    }

    /// The dispatch bounds.
    pub fn trigger_limits(&self) -> TriggerLimits {
        self.triggers.limits
    }

    /// Failures recorded since the last [`Store::take_trigger_failures`].
    pub fn trigger_failures(&self) -> &[TriggerFailure] {
        &self.triggers.failures
    }

    /// Drain the recorded failures.
    pub fn take_trigger_failures(&mut self) -> Vec<TriggerFailure> {
        std::mem::take(&mut self.triggers.failures)
    }

    /// Total events dispatched over the store's lifetime.
    pub fn triggers_dispatched(&self) -> u64 {
        self.triggers.dispatched
    }

    /// Depth to stamp on events produced by the write in progress.
    pub(crate) fn trigger_event_depth(&self) -> u32 {
        if self.triggers.dispatching {
            self.triggers.current_depth + 1
        } else {
            0
        }
    }

    /// True if any trigger is registered (cheap pre-check for `apply`).
    pub(crate) fn has_triggers(&self) -> bool {
        !self.triggers.handlers.is_empty() || self.triggers.dispatching
    }

    /// Queue `events`; if no dispatch is running, run one to completion.
    pub(crate) fn dispatch_events(&mut self, events: Vec<Event>) {
        self.triggers.queue.extend(events);
        if self.triggers.dispatching {
            // Re-entrant apply from inside a trigger: the outer loop drains.
            return;
        }
        self.triggers.dispatching = true;
        let mut handled = 0usize;
        while let Some(event) = self.triggers.queue.pop_front() {
            let limits = self.triggers.limits;
            if event.depth > limits.max_depth || handled >= limits.max_events {
                let why = if event.depth > limits.max_depth {
                    format!("trigger depth {} exceeds {}", event.depth, limits.max_depth)
                } else {
                    format!("trigger event limit {} reached", limits.max_events)
                };
                self.triggers.failures.push(TriggerFailure {
                    event,
                    trigger: None,
                    error: Error::Conflict(why),
                });
                continue;
            }
            handled += 1;
            self.triggers.dispatched += 1;
            self.triggers.current_depth = event.depth;

            // Check the handlers out so each can borrow the store mutably.
            let mut handlers = std::mem::take(&mut self.triggers.handlers);
            for h in handlers.iter_mut().filter(|h| h.kind == event.kind) {
                if self.triggers.removed.contains(&h.id) {
                    continue;
                }
                if let Err(error) = (h.f)(self, &event) {
                    self.triggers.failures.push(TriggerFailure {
                        event: event.clone(),
                        trigger: Some(h.id),
                        error,
                    });
                }
            }
            // Keep handlers registered during dispatch; drop removed ones.
            let added = std::mem::take(&mut self.triggers.handlers);
            handlers.extend(added);
            let removed = std::mem::take(&mut self.triggers.removed);
            handlers.retain(|h| !removed.contains(&h.id));
            self.triggers.handlers = handlers;
        }
        self.triggers.current_depth = 0;
        self.triggers.dispatching = false;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::gate::{self, Condition, GateSpec, Outcome};
    use crate::ids::{ActorId, ReplicaId};
    use crate::journal::MemoryJournal;
    use crate::model::Props;
    use crate::store::Mutation;

    fn store() -> Store<MemoryJournal> {
        Store::new(MemoryJournal::new(), ReplicaId::new("r1"))
    }

    fn ns() -> Namespace {
        Namespace::default()
    }

    fn create(s: &mut Store<MemoryJournal>, kind: &str) -> NodeId {
        s.apply(&ns(), vec![Mutation::create(kind, Props::new())])
            .unwrap()
            .created[0]
    }

    fn close(id: NodeId) -> Mutation {
        Mutation::on(id, Op::Close { reason: None })
    }

    type Log = Arc<Mutex<Vec<(EventKind, NodeId, u32)>>>;

    fn recorder(
        log: &Log,
    ) -> impl FnMut(&mut Store<MemoryJournal>, &Event) -> Result<()> + Send + use<> {
        let log = log.clone();
        move |_, e| {
            log.lock().unwrap().push((e.kind, e.node, e.depth));
            Ok(())
        }
    }

    #[test]
    fn trigger_on_close_fires_once_per_transition() {
        let mut s = store();
        let log: Log = Arc::default();
        s.on_close(recorder(&log));
        let a = create(&mut s, "task");
        let b = create(&mut s, "task");
        s.apply(&ns(), vec![close(a), close(b)]).unwrap();
        // Closing an already-closed node is not a transition.
        s.apply(&ns(), vec![close(a)]).unwrap();
        let got = log.lock().unwrap().clone();
        assert_eq!(
            got,
            vec![(EventKind::Close, a, 0), (EventKind::Close, b, 0)]
        );
        assert_eq!(s.triggers_dispatched(), 2);
    }

    #[test]
    fn trigger_not_fired_on_failed_apply_or_rebuild() {
        let mut s = store();
        let log: Log = Arc::default();
        s.on_close(recorder(&log));
        let a = create(&mut s, "task");
        let missing = NodeId::from_bytes([7; 32]);
        assert!(s.apply(&ns(), vec![close(a), close(missing)]).is_err());
        assert!(log.lock().unwrap().is_empty());
        s.apply(&ns(), vec![close(a)]).unwrap();
        s.rebuild().unwrap();
        assert_eq!(log.lock().unwrap().len(), 1);
    }

    #[test]
    fn trigger_on_gate_resolved_via_gate_resolve() {
        let mut s = store();
        let log: Log = Arc::default();
        s.on_gate_resolved(recorder(&log));
        let spec = GateSpec::single(Condition::human("ok"));
        let g = s
            .apply(&ns(), vec![gate::create_gate(&spec, Props::new()).unwrap()])
            .unwrap()
            .created[0];
        // A failing outcome records but never resolves: no event.
        gate::resolve(
            &mut s,
            &ns(),
            g,
            None,
            Outcome::Fail,
            ActorId::new("al"),
            None,
        )
        .unwrap();
        assert!(log.lock().unwrap().is_empty());
        gate::resolve(
            &mut s,
            &ns(),
            g,
            None,
            Outcome::Pass,
            ActorId::new("al"),
            None,
        )
        .unwrap();
        assert_eq!(
            log.lock().unwrap().clone(),
            vec![(EventKind::GateResolved, g, 0)]
        );
        // Closing a non-gate is not a gate resolution.
        let t = create(&mut s, "task");
        s.apply(&ns(), vec![close(t)]).unwrap();
        assert_eq!(log.lock().unwrap().len(), 1);
    }

    #[test]
    fn trigger_writes_are_queued_not_recursive() {
        // A trigger that closes the "next" node: writes inside a trigger
        // produce depth-incremented events handled after the current one.
        let mut s = store();
        let a = create(&mut s, "task");
        let b = create(&mut s, "task");
        let c = create(&mut s, "task");
        let log: Log = Arc::default();
        let chain = [(a, b), (b, c)];
        s.on_close(move |s, e| {
            if let Some((_, next)) = chain.iter().find(|(from, _)| *from == e.node) {
                s.apply(&e.ns, vec![close(*next)])?;
            }
            Ok(())
        });
        s.on_close(recorder(&log));
        s.apply(&ns(), vec![close(a)]).unwrap();
        assert_eq!(
            log.lock().unwrap().clone(),
            vec![
                (EventKind::Close, a, 0),
                (EventKind::Close, b, 1),
                (EventKind::Close, c, 2)
            ]
        );
        assert!(s.trigger_failures().is_empty());
    }

    #[test]
    fn trigger_runaway_chain_is_bounded_by_depth() {
        // Every close creates and closes another node: unbounded without the
        // depth guard.
        let mut s = store();
        s.set_trigger_limits(TriggerLimits {
            max_depth: 5,
            max_events: 100,
        });
        s.on_close(|s, e| {
            let n = s.apply(&e.ns, vec![Mutation::create("task", Props::new())])?;
            s.apply(&e.ns, vec![close(n.created[0])])?;
            Ok(())
        });
        let a = create(&mut s, "task");
        s.apply(&ns(), vec![close(a)]).unwrap();
        // Depths 0..=5 handled, the depth-6 event dropped.
        assert_eq!(s.triggers_dispatched(), 6);
        let f = s.take_trigger_failures();
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].event.depth, 6);
        assert!(f[0].trigger.is_none());
        // The store is usable and not stuck in dispatch.
        let b = create(&mut s, "task");
        s.remove_trigger(TriggerId(1));
        s.apply(&ns(), vec![close(b)]).unwrap();
        assert_eq!(s.triggers_dispatched(), 6);
    }

    #[test]
    fn trigger_event_limit_bounds_fan_out() {
        let mut s = store();
        s.set_trigger_limits(TriggerLimits {
            max_depth: 64,
            max_events: 3,
        });
        let log: Log = Arc::default();
        s.on_close(recorder(&log));
        let ids: Vec<NodeId> = (0..5).map(|_| create(&mut s, "task")).collect();
        s.apply(&ns(), ids.iter().map(|i| close(*i)).collect())
            .unwrap();
        assert_eq!(log.lock().unwrap().len(), 3);
        assert_eq!(s.take_trigger_failures().len(), 2);
    }

    #[test]
    fn trigger_error_is_recorded_and_apply_still_commits() {
        let mut s = store();
        let id = s.on_close(|_, _| Err(Error::Internal("boom".into())));
        let a = create(&mut s, "task");
        s.apply(&ns(), vec![close(a)]).unwrap();
        assert!(!s.get(&a).unwrap().is_open());
        let f = s.take_trigger_failures();
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].trigger, Some(id));
    }

    #[test]
    fn trigger_can_remove_itself_and_register_others() {
        let mut s = store();
        let log: Log = Arc::default();
        let inner = log.clone();
        let me = Arc::new(Mutex::new(None::<TriggerId>));
        let me2 = me.clone();
        let id = s.on_close(move |s, _| {
            if let Some(id) = *me2.lock().unwrap() {
                s.remove_trigger(id);
            }
            let log = inner.clone();
            s.on_close(move |_, e| {
                log.lock().unwrap().push((e.kind, e.node, e.depth));
                Ok(())
            });
            Ok(())
        });
        *me.lock().unwrap() = Some(id);
        let a = create(&mut s, "task");
        let b = create(&mut s, "task");
        s.apply(&ns(), vec![close(a)]).unwrap();
        assert!(log.lock().unwrap().is_empty());
        s.apply(&ns(), vec![close(b)]).unwrap();
        // Only the trigger registered by the (now removed) first one ran.
        assert_eq!(log.lock().unwrap().clone(), vec![(EventKind::Close, b, 0)]);
    }
}
