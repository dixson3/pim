//! Native repository: the only place that speaks Cypher. Callers get
//! semantic operations over PIM types (records, events, receipts), never
//! arbitrary queries.
//!
//! Every function runs on the caller's connection and opens no transaction
//! itself; [`crate::store`] decides the transaction scope (one native write
//! transaction per commit, a read-only transaction per multi-statement
//! read). Every native failure is returned as an error — never an empty
//! result or "not found".

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use lbug::{Connection, PreparedStatement, Value};
use pim_core::model::{Comment, Edge, ExternalRef, Node, Props, RefKind, Stamp};
use pim_core::read::NamespaceAdjacency;
use pim_core::{ActorId, EdgeId, Iota, Namespace, NodeId, NodeMergeState, NodeRecord, RefId};

use crate::codec::{self, *};
use crate::error::{Error, Result};

/// Bound on prepared statements cached per connection (approved budget
/// `session_statement_cache_entries`). Query texts are fixed strings, so
/// the working set is finite; the least recently used entry is evicted.
pub const STATEMENT_CACHE_ENTRIES: usize = 64;

/// Native operation counts of one statement cache (instrumentation for the
/// query contracts; never affects results).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OpCounts {
    /// Statements prepared (cache misses).
    pub prepares: u64,
    /// Statements executed.
    pub executions: u64,
    /// Read-only transactions opened.
    pub read_transactions: u64,
    /// Statements currently cached.
    pub cached_statements: usize,
}

/// Bounded LRU cache of prepared statements for one connection. A
/// statement whose execution fails is dropped (re-prepared on next use).
pub struct StatementCache {
    entries: HashMap<String, (PreparedStatement, u64)>,
    capacity: usize,
    tick: u64,
    counts: OpCounts,
}

// SAFETY: a `PreparedStatement` is an owned native object (cxx
// `UniquePtr`) with no thread affinity; lbug already declares the
// `Connection` it belongs to `Send + Sync`. A cache is owned by exactly one
// session (or one `Repo`) together with that connection, is only reached
// through `&mut`/`RefCell` (never shared between threads: no `Sync`), and
// its statements execute only on that connection. Moving the whole cache
// to another thread therefore moves it with its connection, as moving the
// session did before statements were cached.
unsafe impl Send for StatementCache {}

impl StatementCache {
    /// An empty cache holding at most `capacity` (>= 1) statements.
    pub fn new(capacity: usize) -> Self {
        Self {
            entries: HashMap::new(),
            capacity: capacity.max(1),
            tick: 0,
            counts: OpCounts::default(),
        }
    }

    /// Current counters.
    pub fn counts(&self) -> OpCounts {
        OpCounts {
            cached_statements: self.entries.len(),
            ..self.counts
        }
    }

    /// Change the bound (evicting down to it).
    pub fn set_capacity(&mut self, capacity: usize) {
        self.capacity = capacity.max(1);
        while self.entries.len() > self.capacity {
            self.evict_one();
        }
    }

    fn evict_one(&mut self) {
        if let Some(k) = self
            .entries
            .iter()
            .min_by_key(|(_, (_, t))| *t)
            .map(|(k, _)| k.clone())
        {
            self.entries.remove(&k);
        }
    }
}

enum CacheRef<'c> {
    Owned(RefCell<StatementCache>),
    Shared(&'c RefCell<StatementCache>),
}

/// Statement-caching wrapper around one connection. A session's `Repo`
/// borrows the session's connection-lifetime cache; a one-off `Repo`
/// owns a cache for its own lifetime.
pub struct Repo<'c, 'd> {
    conn: &'c Connection<'d>,
    cache: CacheRef<'c>,
}

/// One row of `PimNamespace`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamespaceRow {
    pub name: Namespace,
    pub max_lamport: u64,
    pub events: u64,
}

/// A stored request receipt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestRow {
    pub id: String,
    pub digest: String,
    pub commit_seq: u64,
    pub outcome: serde_json::Value,
}

/// One natively applied journal command (`PimApplied`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppliedRow {
    pub seq: u64,
    pub head: String,
    pub command_id: String,
    pub kind: String,
    pub request_key: Option<String>,
    pub events: u64,
    pub lamport: u64,
}

/// A stored commit record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitRow {
    pub seq: u64,
    pub kind: String,
    pub request_id: Option<String>,
    pub events: u64,
    pub lamport: u64,
    pub namespaces: Vec<Namespace>,
    pub committed_at: i64,
}

const NODE_COLS: &str = "n.id, n.ns, n.kind, n.status, n.created_lamport, n.created_replica, \
    n.created_at, n.closed_at, n.close_reason, n.tombstoned, n.status_lamport, n.status_replica, \
    n.updated_at";
const EDGE_COLS: &str = "e.id, e.from_id, e.to_id, e.type, e.props, e.lamport, e.replica, e.live";

fn node_id(s: &str) -> Result<NodeId> {
    NodeId::parse(s).map_err(|e| Error::Decode(format!("node id: {e}")))
}

fn edge_id(s: &str) -> Result<EdgeId> {
    EdgeId::parse(s).map_err(|e| Error::Decode(format!("edge id: {e}")))
}

fn ref_id(s: &str) -> Result<RefId> {
    RefId::parse(s).map_err(|e| Error::Decode(format!("ref id: {e}")))
}

fn props_text(p: &Props) -> String {
    json_text(&serde_json::to_value(p).expect("props serialize"))
}

fn parse_props(s: &str) -> Result<Props> {
    serde_json::from_str(s).map_err(|e| Error::Decode(format!("edge props: {e}")))
}

/// Which node rows a record load covers.
enum Anchor<'a> {
    /// One id, by primary-key equality.
    Point(&'a NodeId),
    /// Every record.
    All,
    /// Ids in `(after, upto]`, optionally in one namespace.
    Range {
        ns: Option<&'a Namespace>,
        after: Option<&'a NodeId>,
        upto: Option<&'a NodeId>,
    },
}

impl Anchor<'_> {
    /// `(pattern, filter, params)`. Statement texts are fixed per variant
    /// (bounds are parameters), so the statement cache stays small.
    fn parts(&self) -> (&'static str, &'static str, Vec<(&'static str, Value)>) {
        match self {
            Anchor::Point(id) => ("(n:PimNode {id: $id})", "", vec![("id", s(id.to_hex()))]),
            Anchor::All => ("(n:PimNode)", "", vec![]),
            Anchor::Range { ns, after, upto } => (
                "(n:PimNode)",
                "($every_ns OR n.ns = $ns) AND n.id > $lo AND n.id <= $hi",
                vec![
                    ("every_ns", Value::Bool(ns.is_none())),
                    ("ns", s(ns.map_or("", |n| n.as_str()))),
                    ("lo", s(after.map_or(String::new(), NodeId::to_hex))),
                    // '~' sorts after every lowercase hex id.
                    ("hi", s(upto.map_or("~".to_string(), NodeId::to_hex))),
                ],
            ),
        }
    }
}

/// The seven statement texts of a record load (node row, then props,
/// labels, edges, refs, comments, gates). Exposed through
/// [`point_read_statements`] so the query contract profiles exactly what
/// runs.
fn load_statements(anchor: &Anchor<'_>, visible: bool) -> [String; 7] {
    let (pat, filter, _) = anchor.parts();
    let child_where = if filter.is_empty() {
        String::new()
    } else {
        format!(" WHERE {filter}")
    };
    let mut node_where = String::from(" WHERE n.has_record");
    if visible {
        node_where.push_str(" AND n.created_lamport IS NOT NULL");
    }
    if !filter.is_empty() {
        node_where.push_str(" AND ");
        node_where.push_str(filter);
    }
    [
        format!("MATCH {pat}{node_where} RETURN {NODE_COLS}"),
        format!(
            "MATCH {pat}-[:HasProp]->(p:PimProp){child_where} \
             RETURN n.id, p.field, p.value, p.lamport, p.replica"
        ),
        format!(
            "MATCH {pat}-[:HasLabel]->(l:PimLabel){child_where} \
             RETURN n.id, l.label, l.lamport, l.replica, l.live"
        ),
        format!("MATCH {pat}-[:HasEdge]->(e:PimEdge){child_where} RETURN n.id, {EDGE_COLS}"),
        format!(
            "MATCH {pat}-[:HasRef]->(r:PimRef){child_where} \
             RETURN n.id, r.id, r.kind, r.target, r.role, r.lamport, r.replica, r.live"
        ),
        format!(
            "MATCH {pat}-[:HasComment]->(c:PimComment){child_where} \
             RETURN n.id, c.lamport, c.replica, c.at, c.by, c.body"
        ),
        format!(
            "MATCH {pat}-[:HasGate]->(g:PimGate){child_where} \
             RETURN n.id, g.lamport, g.replica, g.by"
        ),
    ]
}

/// Statement texts of a point read of one node (parameter `$id`): the
/// full merge record (`visible = false`) or the visible node. The query
/// contract asserts each uses a primary-key scan.
pub fn point_read_statements(visible: bool) -> Vec<String> {
    let id = NodeId::ZERO;
    load_statements(&Anchor::Point(&id), visible).to_vec()
}

/// Decode an edge from `EDGE_COLS` starting at column `o`; `None` for an
/// edge tombstone row (no live data).
fn edge_row(row: &[Value], o: usize) -> Result<(EdgeId, Stamp, bool, Option<Edge>)> {
    let id = edge_id(&get_s(row, o, "edge id")?)?;
    let stamp = req_stamp(row, o + 5, o + 6, "edge stamp")?;
    let live = get_b(row, o + 7, "edge live")?;
    let edge = if live {
        Some(Edge {
            id,
            from: node_id(
                &get_opt_s(row, o + 1, "edge from")?
                    .ok_or_else(|| Error::Decode("live edge without from".into()))?,
            )?,
            to: node_id(
                &get_opt_s(row, o + 2, "edge to")?
                    .ok_or_else(|| Error::Decode("live edge without to".into()))?,
            )?,
            ty: get_opt_s(row, o + 3, "edge type")?
                .ok_or_else(|| Error::Decode("live edge without type".into()))?,
            props: parse_props(&get_opt_s(row, o + 4, "edge props")?.unwrap_or("{}".into()))?,
        })
    } else {
        None
    };
    Ok((id, stamp, live, edge))
}

impl<'c, 'd> Repo<'c, 'd> {
    /// A `Repo` with its own bounded cache (lives as long as the `Repo`).
    pub fn new(conn: &'c Connection<'d>) -> Self {
        Self {
            conn,
            cache: CacheRef::Owned(RefCell::new(StatementCache::new(STATEMENT_CACHE_ENTRIES))),
        }
    }

    /// A `Repo` using `cache`, which belongs to the same connection.
    pub fn shared(conn: &'c Connection<'d>, cache: &'c RefCell<StatementCache>) -> Self {
        Self {
            conn,
            cache: CacheRef::Shared(cache),
        }
    }

    fn cache(&self) -> &RefCell<StatementCache> {
        match &self.cache {
            CacheRef::Owned(c) => c,
            CacheRef::Shared(c) => c,
        }
    }

    /// Counters of this repo's statement cache.
    pub fn counts(&self) -> OpCounts {
        self.cache().borrow().counts()
    }

    pub(crate) fn note_read_txn(&self) {
        self.cache().borrow_mut().counts.read_transactions += 1;
    }

    /// Execute a statement (prepared once per cache lifetime, bounded LRU)
    /// and collect rows. A failed execution drops the cached statement.
    pub fn run(&self, q: &str, params: Vec<(&str, Value)>) -> Result<Vec<Vec<Value>>> {
        let mut c = self.cache().borrow_mut();
        c.tick += 1;
        let tick = c.tick;
        if !c.entries.contains_key(q) {
            if c.entries.len() >= c.capacity {
                c.evict_one();
            }
            let st = self.conn.prepare(q)?;
            c.counts.prepares += 1;
            c.entries.insert(q.to_string(), (st, tick));
        }
        c.counts.executions += 1;
        let entry = c.entries.get_mut(q).expect("inserted above");
        entry.1 = tick;
        let res = self.conn.execute(&mut entry.0, params);
        match res {
            Ok(rows) => Ok(rows.collect()),
            Err(e) => {
                c.entries.remove(q);
                Err(e.into())
            }
        }
    }

    /// Execute an unparameterised control statement (BEGIN/COMMIT/DDL).
    pub fn control(&self, q: &str) -> Result<()> {
        self.conn.query(q)?;
        Ok(())
    }

    // ---- metadata --------------------------------------------------------

    pub fn metadata(&self) -> Result<BTreeMap<String, String>> {
        let mut out = BTreeMap::new();
        for row in self.run("MATCH (m:PimStoreMeta) RETURN m.key, m.value", vec![])? {
            out.insert(get_s(&row, 0, "meta key")?, get_s(&row, 1, "meta value")?);
        }
        Ok(out)
    }

    pub fn put_meta(&self, key: &str, value: &str) -> Result<()> {
        self.run(
            "CREATE (:PimStoreMeta {key: $k, value: $v})",
            vec![("k", s(key)), ("v", s(value))],
        )?;
        Ok(())
    }

    /// Replace the value of an existing metadata row (primary-key update).
    /// A missing row is an error, never an insert.
    pub fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        let rows = self.run(
            "MATCH (m:PimStoreMeta {key: $k}) SET m.value = $v RETURN m.key",
            vec![("k", s(key)), ("v", s(value))],
        )?;
        if rows.len() != 1 {
            return Err(Error::Decode(format!(
                "metadata row {key} is missing ({} rows updated)",
                rows.len()
            )));
        }
        Ok(())
    }

    /// One metadata value by primary key.
    pub fn meta_value(&self, key: &str) -> Result<Option<String>> {
        let rows = self.run(
            "MATCH (m:PimStoreMeta {key: $k}) RETURN m.value",
            vec![("k", s(key))],
        )?;
        rows.first().map(|r| get_s(r, 0, "meta value")).transpose()
    }

    // ---- applied journal commands (materialized stores) ----------------

    /// Record one natively applied journal command.
    pub fn insert_applied(&self, a: &AppliedRow) -> Result<()> {
        self.run(
            "CREATE (:PimApplied {seq: $seq, head: $head, command_id: $cid, kind: $kind, \
             request_key: $rk, events: $ev, lamport: $l})",
            vec![
                ("seq", u(a.seq)),
                ("head", s(a.head.as_str())),
                ("cid", s(a.command_id.as_str())),
                ("kind", s(a.kind.as_str())),
                ("rk", opt_s(a.request_key.clone())),
                ("ev", u(a.events)),
                ("l", u(a.lamport)),
            ],
        )?;
        Ok(())
    }

    /// Every applied journal command, by sequence.
    pub fn applied_rows(&self) -> Result<Vec<AppliedRow>> {
        let mut out = Vec::new();
        for row in self.run(
            "MATCH (a:PimApplied) RETURN a.seq, a.head, a.command_id, a.kind, a.request_key, \
             a.events, a.lamport ORDER BY a.seq",
            vec![],
        )? {
            out.push(AppliedRow {
                seq: get_u(&row, 0, "applied seq")?,
                head: get_s(&row, 1, "applied head")?,
                command_id: get_s(&row, 2, "applied command")?,
                kind: get_s(&row, 3, "applied kind")?,
                request_key: get_opt_s(&row, 4, "applied request")?,
                events: get_u(&row, 5, "applied events")?,
                lamport: get_u(&row, 6, "applied lamport")?,
            });
        }
        Ok(out)
    }

    // ---- namespaces, clocks, commits, requests -------------------------

    pub fn namespaces(&self) -> Result<Vec<NamespaceRow>> {
        let mut out = Vec::new();
        for row in self.run(
            "MATCH (n:PimNamespace) RETURN n.name, n.max_lamport, n.events",
            vec![],
        )? {
            out.push(NamespaceRow {
                name: Namespace::new(get_s(&row, 0, "ns name")?),
                max_lamport: get_u(&row, 1, "ns max_lamport")?,
                events: get_u(&row, 2, "ns events")?,
            });
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }

    /// Highest committed lamport across all namespaces (0 when empty).
    pub fn committed_lamport(&self) -> Result<u64> {
        Ok(self
            .namespaces()?
            .iter()
            .map(|n| n.max_lamport)
            .max()
            .unwrap_or(0))
    }

    /// Advance namespace clocks/counts by a batch of newly stored events.
    pub fn bump_namespaces(&self, added: &BTreeMap<Namespace, (u64, u64)>) -> Result<()> {
        let current: BTreeMap<Namespace, NamespaceRow> = self
            .namespaces()?
            .into_iter()
            .map(|r| (r.name.clone(), r))
            .collect();
        for (ns, (max_lamport, count)) in added {
            match current.get(ns) {
                Some(row) => {
                    self.run(
                        "MATCH (n:PimNamespace {name: $name}) SET n.max_lamport = $m, n.events = $e",
                        vec![
                            ("name", s(ns.as_str())),
                            ("m", u(row.max_lamport.max(*max_lamport))),
                            ("e", u(row.events + count)),
                        ],
                    )?;
                }
                None => {
                    self.run(
                        "CREATE (:PimNamespace {name: $name, max_lamport: $m, events: $e})",
                        vec![
                            ("name", s(ns.as_str())),
                            ("m", u(*max_lamport)),
                            ("e", u(*count)),
                        ],
                    )?;
                }
            }
        }
        Ok(())
    }

    pub fn next_commit_seq(&self) -> Result<u64> {
        let rows = self.run("MATCH (c:PimCommit) RETURN max(c.seq)", vec![])?;
        let cur = match rows.first() {
            Some(r) => get_opt_u(r, 0, "max commit seq")?,
            None => None,
        };
        Ok(cur.map_or(1, |c| c + 1))
    }

    pub fn insert_commit(&self, c: &CommitRow) -> Result<()> {
        let nss: Vec<&str> = c.namespaces.iter().map(Namespace::as_str).collect();
        self.run(
            "CREATE (:PimCommit {seq: $seq, kind: $kind, request_id: $rid, events: $ev, \
             lamport: $l, namespaces: $nss, committed_at: $at})",
            vec![
                ("seq", u(c.seq)),
                ("kind", s(c.kind.as_str())),
                ("rid", opt_s(c.request_id.clone())),
                ("ev", u(c.events)),
                ("l", u(c.lamport)),
                ("nss", s(serde_json::to_string(&nss).expect("serialize"))),
                ("at", i(c.committed_at)),
            ],
        )?;
        Ok(())
    }

    pub fn commits(&self) -> Result<Vec<CommitRow>> {
        let mut out = Vec::new();
        for row in self.run(
            "MATCH (c:PimCommit) RETURN c.seq, c.kind, c.request_id, c.events, c.lamport, \
             c.namespaces, c.committed_at ORDER BY c.seq",
            vec![],
        )? {
            let nss: Vec<String> = serde_json::from_str(&get_s(&row, 5, "commit namespaces")?)
                .map_err(|e| Error::Decode(format!("commit namespaces: {e}")))?;
            out.push(CommitRow {
                seq: get_u(&row, 0, "commit seq")?,
                kind: get_s(&row, 1, "commit kind")?,
                request_id: get_opt_s(&row, 2, "commit request")?,
                events: get_u(&row, 3, "commit events")?,
                lamport: get_u(&row, 4, "commit lamport")?,
                namespaces: nss.into_iter().map(Namespace::new).collect(),
                committed_at: get_i(&row, 6, "commit at")?,
            });
        }
        Ok(out)
    }

    pub fn request(&self, id: &str) -> Result<Option<RequestRow>> {
        let rows = self.run(
            "MATCH (r:PimRequest {id: $id}) RETURN r.id, r.digest, r.commit_seq, r.outcome",
            vec![("id", s(id))],
        )?;
        match rows.first() {
            None => Ok(None),
            Some(row) => Ok(Some(RequestRow {
                id: get_s(row, 0, "request id")?,
                digest: get_s(row, 1, "request digest")?,
                commit_seq: get_u(row, 2, "request commit")?,
                outcome: parse_json(&get_s(row, 3, "request outcome")?)?,
            })),
        }
    }

    pub fn insert_request(&self, r: &RequestRow) -> Result<()> {
        self.run(
            "CREATE (:PimRequest {id: $id, digest: $d, commit_seq: $c, outcome: $o})",
            vec![
                ("id", s(r.id.as_str())),
                ("d", s(r.digest.as_str())),
                ("c", u(r.commit_seq)),
                ("o", s(json_text(&r.outcome))),
            ],
        )?;
        Ok(())
    }

    // ---- events (authority) ----------------------------------------------

    /// The stored payload at an event identity key, if occupied.
    pub fn event_payload(&self, key: &str) -> Result<Option<String>> {
        let rows = self.run(
            "MATCH (e:PimEvent {key: $k}) RETURN e.payload",
            vec![("k", s(key))],
        )?;
        rows.first()
            .map(|r| get_s(r, 0, "event payload"))
            .transpose()
    }

    pub fn insert_event(&self, iota: &Iota, commit_seq: u64, ord: u64) -> Result<()> {
        let op = serde_json::to_value(&iota.op).expect("op serializes");
        let tag = op
            .get("op")
            .and_then(|t| t.as_str())
            .unwrap_or_default()
            .to_string();
        self.run(
            "CREATE (:PimEvent {key: $k, ns: $ns, lamport: $l, replica: $r, at: $at, target: $t, \
             op: $op, payload: $p, commit_seq: $c, ord: $o})",
            vec![
                ("k", s(codec::event_key(iota))),
                ("ns", s(iota.ns.as_str())),
                ("l", u(iota.lamport)),
                ("r", s(iota.replica.as_str())),
                ("at", i(iota.at)),
                ("t", s(iota.target.to_hex())),
                ("op", s(tag)),
                ("p", s(codec::event_payload(iota))),
                ("c", u(commit_seq)),
                ("o", u(ord)),
            ],
        )?;
        Ok(())
    }

    /// Every original event, optionally of one namespace, sorted by
    /// `(lamport, replica)` (the journal replay order). Each payload is
    /// strictly decoded and its identity key re-checked against the decoded
    /// event; a mismatch is a damaged journal, never skipped.
    pub fn events(&self, ns: Option<&Namespace>) -> Result<Vec<Iota>> {
        let rows = match ns {
            Some(ns) => self.run(
                "MATCH (e:PimEvent) WHERE e.ns = $ns RETURN e.key, e.payload",
                vec![("ns", s(ns.as_str()))],
            )?,
            None => self.run("MATCH (e:PimEvent) RETURN e.key, e.payload", vec![])?,
        };
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let key = get_s(&row, 0, "event key")?;
            let iota = codec::decode_event(&get_s(&row, 1, "event payload")?)?;
            if codec::event_key(&iota) != key {
                return Err(Error::Decode(format!(
                    "event at {key} decodes to a different identity"
                )));
            }
            out.push(iota);
        }
        pim_core::journal::sort_iotas(&mut out);
        Ok(out)
    }

    pub fn event_count(&self) -> Result<u64> {
        let rows = self.run("MATCH (e:PimEvent) RETURN count(e)", vec![])?;
        match rows.first().and_then(|r| r.first()) {
            Some(Value::Int64(n)) => Ok(*n as u64),
            Some(Value::UInt64(n)) => Ok(*n),
            other => Err(Error::Decode(format!("event count {other:?}"))),
        }
    }

    // ---- graph reads -------------------------------------------------------

    /// Complete reducer records (visible node + hidden merge state) for
    /// `ids` (or every record), skeletons included. Anchor rows are not
    /// records. Specific ids are read by primary-key equality, one id at a
    /// time (an `IN` list or `UNWIND` join scans the whole node table).
    pub fn records(&self, ids: Option<&[NodeId]>) -> Result<BTreeMap<NodeId, NodeRecord>> {
        match ids {
            None => self.load(&Anchor::All, false),
            Some(ids) => {
                let mut out = BTreeMap::new();
                for id in ids {
                    if let Some(r) = self.record(id)? {
                        out.insert(*id, r);
                    }
                }
                Ok(out)
            }
        }
    }

    /// The complete reducer record of `id` (primary-key anchored; used by
    /// merge, admission replay and `verify`).
    pub fn record(&self, id: &NodeId) -> Result<Option<NodeRecord>> {
        Ok(self.load(&Anchor::Point(id), false)?.remove(id))
    }

    /// The visible node `id` (tombstoned or not; `None` for skeletons and
    /// absent ids). Primary-key anchored; hidden merge state is not
    /// assembled for the caller.
    pub fn visible_node(&self, id: &NodeId) -> Result<Option<Node>> {
        Ok(self
            .load(&Anchor::Point(id), true)?
            .remove(id)
            .map(|r| r.node))
    }

    /// Visible nodes with `after < id <= upto` (unbounded when `None`),
    /// optionally in `ns`, in id order. One bulk statement per child table.
    pub fn visible_range(
        &self,
        ns: Option<&Namespace>,
        after: Option<&NodeId>,
        upto: Option<&NodeId>,
    ) -> Result<Vec<Node>> {
        Ok(self
            .load(&Anchor::Range { ns, after, upto }, true)?
            .into_values()
            .map(|r| r.node)
            .collect())
    }

    /// Load records for an anchor. `visible`: only created nodes (child
    /// rows of skeletons in the range are skipped, not errors).
    fn load(&self, anchor: &Anchor<'_>, visible: bool) -> Result<BTreeMap<NodeId, NodeRecord>> {
        let (_, _, params) = anchor.parts();
        let p = || params.clone();
        let q = load_statements(anchor, visible);
        let mut recs: BTreeMap<NodeId, NodeRecord> = BTreeMap::new();
        for row in self.run(&q[0], p())? {
            let id = node_id(&get_s(&row, 0, "node id")?)?;
            let created = get_stamp(&row, 4, 5, "node created")?;
            let node = Node {
                id,
                ns: Namespace::new(get_s(&row, 1, "node ns")?),
                kind: get_s(&row, 2, "node kind")?,
                status: get_s(&row, 3, "node status")?,
                labels: BTreeSet::new(),
                props: Props::new(),
                edges_out: Vec::new(),
                refs: Vec::new(),
                comments: Vec::new(),
                created_at: get_i(&row, 6, "node created_at")?,
                updated_at: get_i(&row, 12, "node updated_at")?,
                closed_at: get_opt_i(&row, 7, "node closed_at")?,
                close_reason: get_opt_s(&row, 8, "node close_reason")?,
                tombstoned: get_b(&row, 9, "node tombstoned")?,
                gate_resolved_by: Vec::new(),
            };
            let state = NodeMergeState {
                created,
                status_stamp: get_stamp(&row, 10, 11, "node status stamp")?,
                ..NodeMergeState::default()
            };
            recs.insert(id, NodeRecord { node, state });
        }
        if recs.is_empty() {
            return Ok(recs);
        }
        // Child rows of a node outside `recs`: an error for a full record
        // read (corrupt store), skipped for a visible read (skeletons).
        fn owner_of(
            recs: &mut BTreeMap<NodeId, NodeRecord>,
            id: NodeId,
            visible: bool,
        ) -> Result<Option<&mut NodeRecord>> {
            match recs.get_mut(&id) {
                Some(r) => Ok(Some(r)),
                None if visible => Ok(None),
                None => Err(Error::Decode(format!("child row of unknown node {id}"))),
            }
        }
        macro_rules! rec_for {
            ($id:expr) => {
                match owner_of(&mut recs, $id, visible)? {
                    Some(r) => r,
                    None => continue,
                }
            };
        }

        for row in self.run(&q[1], p())? {
            let rec = rec_for!(node_id(&get_s(&row, 0, "prop node")?)?);
            let field = get_s(&row, 1, "prop field")?;
            if let Some(v) = get_opt_s(&row, 2, "prop value")? {
                rec.node.props.insert(field.clone(), parse_json(&v)?);
            }
            if let Some(st) = get_stamp(&row, 3, 4, "prop stamp")? {
                rec.state.field_stamps.insert(field, st);
            }
        }
        for row in self.run(&q[2], p())? {
            let rec = rec_for!(node_id(&get_s(&row, 0, "label node")?)?);
            let label = get_s(&row, 1, "label")?;
            let live = get_b(&row, 4, "label live")?;
            if live {
                rec.node.labels.insert(label.clone());
            }
            rec.state
                .labels
                .insert(label, (req_stamp(&row, 2, 3, "label stamp")?, live));
        }
        for row in self.run(&q[3], p())? {
            let rec = rec_for!(node_id(&get_s(&row, 0, "edge owner")?)?);
            let (eid, stamp, live, edge) = edge_row(&row, 1)?;
            rec.state.edges.insert(eid, (stamp, live));
            if let Some(e) = edge {
                rec.node.edges_out.push(e);
            }
        }
        for row in self.run(&q[4], p())? {
            let rec = rec_for!(node_id(&get_s(&row, 0, "ref node")?)?);
            let rid = ref_id(&get_s(&row, 1, "ref id")?)?;
            let live = get_b(&row, 7, "ref live")?;
            rec.state
                .refs
                .insert(rid, (req_stamp(&row, 5, 6, "ref stamp")?, live));
            if live {
                let kind: RefKind = serde_json::from_str(
                    &get_opt_s(&row, 2, "ref kind")?
                        .ok_or_else(|| Error::Decode("live ref without kind".into()))?,
                )
                .map_err(|e| Error::Decode(format!("ref kind: {e}")))?;
                rec.node.refs.push(ExternalRef {
                    id: rid,
                    kind,
                    target: get_opt_s(&row, 3, "ref target")?
                        .ok_or_else(|| Error::Decode("live ref without target".into()))?,
                    role: get_opt_s(&row, 4, "ref role")?,
                });
            }
        }
        for row in self.run(&q[5], p())? {
            let rec = rec_for!(node_id(&get_s(&row, 0, "comment node")?)?);
            let stamp = req_stamp(&row, 1, 2, "comment stamp")?;
            rec.state.comments.insert(stamp.clone());
            rec.node.comments.push(Comment {
                stamp,
                at: get_i(&row, 3, "comment at")?,
                by: get_opt_s(&row, 4, "comment by")?.map(ActorId::new),
                body: get_s(&row, 5, "comment body")?,
            });
        }
        for row in self.run(&q[6], p())? {
            let rec = rec_for!(node_id(&get_s(&row, 0, "gate node")?)?);
            rec.state.gates.insert(
                req_stamp(&row, 1, 2, "gate stamp")?,
                ActorId::new(get_s(&row, 3, "gate by")?),
            );
        }
        for rec in recs.values_mut() {
            rec.node.edges_out.sort_by_key(|a| a.id);
            rec.node.refs.sort_by_key(|a| a.id);
            rec.node.comments.sort_by(|a, b| a.stamp.cmp(&b.stamp));
            rec.node.gate_resolved_by = rec.state.gates.values().cloned().collect();
        }
        Ok(recs)
    }

    /// Ids of visible (created) records with id > `after`, optionally in
    /// `ns`, in id order, at most `limit`. One fixed statement text.
    pub fn scan_ids(
        &self,
        ns: Option<&Namespace>,
        after: Option<&NodeId>,
        limit: usize,
    ) -> Result<Vec<NodeId>> {
        self.run(
            "MATCH (n:PimNode) WHERE n.has_record AND n.created_lamport IS NOT NULL \
             AND ($every_ns OR n.ns = $ns) AND n.id > $lo RETURN n.id ORDER BY n.id LIMIT $lim",
            vec![
                ("every_ns", Value::Bool(ns.is_none())),
                ("ns", s(ns.map_or("", Namespace::as_str))),
                ("lo", s(after.map_or(String::new(), NodeId::to_hex))),
                (
                    "lim",
                    Value::Int64(i64::try_from(limit).unwrap_or(i64::MAX)),
                ),
            ],
        )?
        .iter()
        .map(|r| node_id(&get_s(r, 0, "scan id")?))
        .collect()
    }

    /// Ids of the live (visible, not tombstoned) nodes of `ns`, in id order.
    pub fn live_node_ids(&self, ns: &Namespace) -> Result<Vec<NodeId>> {
        self.run(
            "MATCH (n:PimNode) WHERE n.has_record AND n.created_lamport IS NOT NULL \
             AND n.ns = $ns AND NOT n.tombstoned RETURN n.id ORDER BY n.id",
            vec![("ns", s(ns.as_str()))],
        )?
        .iter()
        .map(|r| node_id(&get_s(r, 0, "live id")?))
        .collect()
    }

    /// Live adjacency of `ns` in two bulk statements: outgoing edges keyed
    /// by owner (sorted by edge id) and incoming edges keyed by target
    /// (ordered by `(owner, edge id)`), for every node row of `ns`.
    pub fn namespace_adjacency(&self, ns: &Namespace) -> Result<NamespaceAdjacency> {
        let mut adj = NamespaceAdjacency::default();
        for row in self.run(
            &format!(
                "MATCH (n:PimNode)-[:HasEdge]->(e:PimEdge) WHERE n.ns = $ns AND e.live \
                 RETURN n.id, {EDGE_COLS}"
            ),
            vec![("ns", s(ns.as_str()))],
        )? {
            let owner = node_id(&get_s(&row, 0, "edge owner")?)?;
            if let (_, _, _, Some(e)) = edge_row(&row, 1)? {
                adj.outgoing.entry(owner).or_default().push(e);
            }
        }
        let mut incoming: BTreeMap<NodeId, Vec<(NodeId, Edge)>> = BTreeMap::new();
        for row in self.run(
            &format!(
                "MATCH (e:PimEdge)-[:EdgeTo]->(t:PimNode) WHERE t.ns = $ns AND e.live \
                 RETURN t.id, e.owner, {EDGE_COLS}"
            ),
            vec![("ns", s(ns.as_str()))],
        )? {
            let target = node_id(&get_s(&row, 0, "edge target")?)?;
            let owner = node_id(&get_s(&row, 1, "edge owner")?)?;
            if let (_, _, _, Some(e)) = edge_row(&row, 2)? {
                incoming.entry(target).or_default().push((owner, e));
            }
        }
        for v in adj.outgoing.values_mut() {
            v.sort_by_key(|a| a.id);
        }
        for (t, mut v) in incoming {
            v.sort_by_key(|a| (a.0, a.1.id));
            adj.incoming
                .insert(t, v.into_iter().map(|(_, e)| e).collect());
        }
        Ok(adj)
    }

    /// Live outgoing edges of `id`, sorted by edge id.
    pub fn outgoing(&self, id: &NodeId) -> Result<Vec<Edge>> {
        let mut out = Vec::new();
        for row in self.run(
            &format!(
                "MATCH (n:PimNode {{id: $id}})-[:HasEdge]->(e:PimEdge) WHERE e.live \
                 RETURN n.id, {EDGE_COLS}"
            ),
            vec![("id", s(id.to_hex()))],
        )? {
            if let (_, _, _, Some(e)) = edge_row(&row, 1)? {
                out.push(e);
            }
        }
        out.sort_by_key(|a| a.id);
        Ok(out)
    }

    /// Live edges whose target is `id`, with their owner, sorted by
    /// `(owner, edge id)`. Uses native `EdgeTo` adjacency (incoming index).
    pub fn incoming(&self, id: &NodeId) -> Result<Vec<(NodeId, Edge)>> {
        let mut out = Vec::new();
        for row in self.run(
            &format!(
                "MATCH (e:PimEdge)-[:EdgeTo]->(t:PimNode {{id: $id}}) WHERE e.live \
                 RETURN e.owner, {EDGE_COLS}"
            ),
            vec![("id", s(id.to_hex()))],
        )? {
            let owner = node_id(&get_s(&row, 0, "edge owner")?)?;
            if let (_, _, _, Some(e)) = edge_row(&row, 1)? {
                out.push((owner, e));
            }
        }
        out.sort_by_key(|a| (a.0, a.1.id));
        Ok(out)
    }

    // ---- graph writes ------------------------------------------------------

    /// Persist `rec`, given the stored `base` (None when the node has no
    /// record yet). Writes only what changed. Rows are never deleted:
    /// tombstoned edges/refs/labels remain as merge state.
    pub fn upsert_record(&self, base: Option<&NodeRecord>, rec: &NodeRecord) -> Result<()> {
        let id = rec.node.id;
        let idh = id.to_hex();
        let n = &rec.node;
        let st = &rec.state;
        let scalars_changed = base.is_none_or(|b| {
            b.node.ns != n.ns
                || b.node.kind != n.kind
                || b.node.status != n.status
                || b.state.created != st.created
                || b.node.created_at != n.created_at
                || b.node.closed_at != n.closed_at
                || b.node.updated_at != n.updated_at
                || b.node.close_reason != n.close_reason
                || b.node.tombstoned != n.tombstoned
                || b.state.status_stamp != st.status_stamp
        });
        if scalars_changed {
            let (cl, cr) = stamp_params(st.created.as_ref());
            let (sl, sr) = stamp_params(st.status_stamp.as_ref());
            self.run(
                "MERGE (n:PimNode {id: $id}) SET n.has_record = true, n.ns = $ns, \
                 n.kind = $kind, n.status = $status, n.created_lamport = $cl, \
                 n.created_replica = $cr, n.created_at = $ca, n.closed_at = $xa, n.updated_at = $ua, \
                 n.close_reason = $xr, n.tombstoned = $tb, n.status_lamport = $sl, \
                 n.status_replica = $sr",
                vec![
                    ("id", s(idh.as_str())),
                    ("ns", s(n.ns.as_str())),
                    ("kind", s(n.kind.as_str())),
                    ("status", s(n.status.as_str())),
                    ("cl", cl),
                    ("cr", cr),
                    ("ca", i(n.created_at)),
                    ("xa", opt_i(n.closed_at)),
                    ("ua", i(n.updated_at)),
                    ("xr", opt_s(n.close_reason.clone())),
                    ("tb", b(n.tombstoned)),
                    ("sl", sl),
                    ("sr", sr),
                ],
            )?;
        }

        // Properties: value + per-field winning stamp.
        let fields: BTreeSet<&String> = n.props.keys().chain(st.field_stamps.keys()).collect();
        for field in fields {
            let new = (n.props.get(field), st.field_stamps.get(field));
            let old = base.map(|b| (b.node.props.get(field), b.state.field_stamps.get(field)));
            if old == Some(new) {
                continue;
            }
            let k = key(&[&idh, field]);
            let (l, r) = stamp_params(new.1);
            let v = opt_s(new.0.map(json_text));
            if old.is_none_or(|(v, s)| v.is_none() && s.is_none()) {
                self.run(
                    "MATCH (n:PimNode {id: $id}) CREATE (n)-[:HasProp]->(:PimProp {key: $k, \
                     field: $f, value: $v, lamport: $l, replica: $r})",
                    vec![
                        ("id", s(idh.as_str())),
                        ("k", s(k)),
                        ("f", s(field.as_str())),
                        ("v", v),
                        ("l", l),
                        ("r", r),
                    ],
                )?;
            } else {
                self.run(
                    "MATCH (p:PimProp {key: $k}) SET p.value = $v, p.lamport = $l, p.replica = $r",
                    vec![("k", s(k)), ("v", v), ("l", l), ("r", r)],
                )?;
            }
        }

        // Labels: membership + tombstones.
        for (label, (stamp, live)) in &st.labels {
            let old = base.and_then(|b| b.state.labels.get(label));
            if old == Some(&(stamp.clone(), *live)) {
                continue;
            }
            let k = key(&[&idh, label]);
            let (l, r) = stamp_params(Some(stamp));
            if old.is_none() {
                self.run(
                    "MATCH (n:PimNode {id: $id}) CREATE (n)-[:HasLabel]->(:PimLabel {key: $k, \
                     label: $label, lamport: $l, replica: $r, live: $live})",
                    vec![
                        ("id", s(idh.as_str())),
                        ("k", s(k)),
                        ("label", s(label.as_str())),
                        ("l", l),
                        ("r", r),
                        ("live", b(*live)),
                    ],
                )?;
            } else {
                self.run(
                    "MATCH (x:PimLabel {key: $k}) SET x.lamport = $l, x.replica = $r, x.live = $live",
                    vec![("k", s(k)), ("l", l), ("r", r), ("live", b(*live))],
                )?;
            }
        }

        // Edges: explicit PIM edge ids; tombstones kept; native EdgeTo
        // adjacency only for live edges.
        let find_edge = |node: &Node, eid: &EdgeId| {
            node.edges_out
                .binary_search_by(|e| e.id.cmp(eid))
                .ok()
                .map(|i| node.edges_out[i].clone())
        };
        for (eid, (stamp, live)) in &st.edges {
            let data = if *live { find_edge(n, eid) } else { None };
            let old = base.and_then(|b| {
                b.state
                    .edges
                    .get(eid)
                    .map(|m| (m.clone(), if m.1 { find_edge(&b.node, eid) } else { None }))
            });
            if old.as_ref() == Some(&((stamp.clone(), *live), data.clone())) {
                continue;
            }
            let ehex = eid.to_hex();
            let k = key(&[&idh, &ehex]);
            let (l, r) = stamp_params(Some(stamp));
            let params = |extra: bool| {
                let mut p = vec![
                    ("k", s(k.as_str())),
                    ("from", opt_s(data.as_ref().map(|e| e.from.to_hex()))),
                    ("to", opt_s(data.as_ref().map(|e| e.to.to_hex()))),
                    ("ty", opt_s(data.as_ref().map(|e| e.ty.clone()))),
                    ("props", opt_s(data.as_ref().map(|e| props_text(&e.props)))),
                    ("l", l.clone()),
                    ("r", r.clone()),
                    ("live", b(*live)),
                ];
                if extra {
                    p.push(("id", s(idh.as_str())));
                    p.push(("eid", s(ehex.as_str())));
                }
                p
            };
            if old.is_none() {
                self.run(
                    "MATCH (n:PimNode {id: $id}) CREATE (n)-[:HasEdge]->(:PimEdge {key: $k, \
                     id: $eid, owner: $id, from_id: $from, to_id: $to, type: $ty, props: $props, \
                     lamport: $l, replica: $r, live: $live})",
                    params(true),
                )?;
            } else {
                self.run(
                    "MATCH (e:PimEdge {key: $k}) SET e.from_id = $from, e.to_id = $to, \
                     e.type = $ty, e.props = $props, e.lamport = $l, e.replica = $r, e.live = $live",
                    params(false),
                )?;
                self.run(
                    "MATCH (e:PimEdge {key: $k})-[x:EdgeTo]->() DELETE x",
                    vec![("k", s(k.as_str()))],
                )?;
            }
            if let Some(e) = &data {
                self.run(
                    "MERGE (t:PimNode {id: $to}) ON CREATE SET t.has_record = false",
                    vec![("to", s(e.to.to_hex()))],
                )?;
                self.run(
                    "MATCH (e:PimEdge {key: $k}), (t:PimNode {id: $to}) CREATE (e)-[:EdgeTo]->(t)",
                    vec![("k", s(k.as_str())), ("to", s(e.to.to_hex()))],
                )?;
            }
        }

        // External references.
        let find_ref = |node: &Node, rid: &RefId| {
            node.refs
                .binary_search_by(|x| x.id.cmp(rid))
                .ok()
                .map(|i| node.refs[i].clone())
        };
        for (rid, (stamp, live)) in &st.refs {
            let data = if *live { find_ref(n, rid) } else { None };
            let old = base.and_then(|b| {
                b.state
                    .refs
                    .get(rid)
                    .map(|m| (m.clone(), if m.1 { find_ref(&b.node, rid) } else { None }))
            });
            if old.as_ref() == Some(&((stamp.clone(), *live), data.clone())) {
                continue;
            }
            let rhex = rid.to_hex();
            let k = key(&[&idh, &rhex]);
            let (l, r) = stamp_params(Some(stamp));
            let mut p = vec![
                ("k", s(k.as_str())),
                (
                    "kind",
                    opt_s(
                        data.as_ref()
                            .map(|x| serde_json::to_string(&x.kind).expect("serialize")),
                    ),
                ),
                ("target", opt_s(data.as_ref().map(|x| x.target.clone()))),
                ("role", opt_s(data.as_ref().and_then(|x| x.role.clone()))),
                ("l", l),
                ("r", r),
                ("live", b(*live)),
            ];
            if old.is_none() {
                p.push(("id", s(idh.as_str())));
                p.push(("rid", s(rhex.as_str())));
                self.run(
                    "MATCH (n:PimNode {id: $id}) CREATE (n)-[:HasRef]->(:PimRef {key: $k, \
                     id: $rid, kind: $kind, target: $target, role: $role, lamport: $l, \
                     replica: $r, live: $live})",
                    p,
                )?;
            } else {
                self.run(
                    "MATCH (x:PimRef {key: $k}) SET x.kind = $kind, x.target = $target, \
                     x.role = $role, x.lamport = $l, x.replica = $r, x.live = $live",
                    p,
                )?;
            }
        }

        // Comments (insert-only, dedup by stamp).
        for c in &n.comments {
            if base.is_some_and(|b| b.state.comments.contains(&c.stamp)) {
                continue;
            }
            let lam = c.stamp.lamport.to_string();
            self.run(
                "MATCH (n:PimNode {id: $id}) CREATE (n)-[:HasComment]->(:PimComment {key: $k, \
                 lamport: $l, replica: $r, at: $at, by: $by, body: $body})",
                vec![
                    ("id", s(idh.as_str())),
                    ("k", s(key(&[&idh, &lam, c.stamp.replica.as_str()]))),
                    ("l", u(c.stamp.lamport)),
                    ("r", s(c.stamp.replica.as_str())),
                    ("at", i(c.at)),
                    ("by", opt_s(c.by.as_ref().map(|a| a.as_str().to_string()))),
                    ("body", s(c.body.as_str())),
                ],
            )?;
        }

        // Gate resolutions.
        for (stamp, by) in &st.gates {
            let old = base.and_then(|b| b.state.gates.get(stamp));
            if old == Some(by) {
                continue;
            }
            let lam = stamp.lamport.to_string();
            let k = key(&[&idh, &lam, stamp.replica.as_str()]);
            if old.is_none() {
                self.run(
                    "MATCH (n:PimNode {id: $id}) CREATE (n)-[:HasGate]->(:PimGate {key: $k, \
                     lamport: $l, replica: $r, by: $by})",
                    vec![
                        ("id", s(idh.as_str())),
                        ("k", s(k)),
                        ("l", u(stamp.lamport)),
                        ("r", s(stamp.replica.as_str())),
                        ("by", s(by.as_str())),
                    ],
                )?;
            } else {
                self.run(
                    "MATCH (g:PimGate {key: $k}) SET g.by = $by",
                    vec![("k", s(k)), ("by", s(by.as_str()))],
                )?;
            }
        }
        Ok(())
    }

    /// Delete every rebuildable graph row (nodes, children, adjacency).
    /// Journal, commits, requests, namespaces and metadata are untouched.
    pub fn clear_graph(&self) -> Result<()> {
        for t in crate::schema::GRAPH_TABLES {
            self.run(&format!("MATCH (x:{t}) DETACH DELETE x"), vec![])?;
        }
        Ok(())
    }
}
