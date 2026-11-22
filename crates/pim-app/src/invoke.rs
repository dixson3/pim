//! Invocation bindings: `run invoke`, `run invocations`, `run caller`
//! (ADR 0016).
//!
//! Author: James Dixson (`dixson3`). License: MIT.
//!
//! An **invocation** binds a caller to exactly one process run per
//! **key** = (plan, owner, hook, generation):
//!
//! * `plan`: the plan instance the caller works in (default: the owner's
//!   mount name, ADR 0015, else the plan of the invocation that started the
//!   owner occurrence's run, else that run's process mount name);
//! * `owner`: the calling node, by graph identity: an issue-app `task` or
//!   `epic`, or a process `occurrence`;
//! * `hook`: the logical hook name (a declaration alias);
//! * `generation`: the owner's current [`GENERATION_PROP`] (absent = 1).
//!   A request for another generation is `stale_generation`. Closing and
//!   revision rules that advance it belong to the completion guard.
//!
//! **Immutable inputs.** The binding pins the definition (the process
//! node's mount digest when it is mounted, and always the C12 graph digest
//! the run records as `definition_sha256`) and the parameters (a JSON
//! object, hashed as `sha256(canonical_json(params))`).
//!
//! **Record.** The binding is the [`INVOCATION_PROP`] object on the run
//! node, written by [`crate::process::start_with`] in the same apply as the
//! run, its occurrences and links. Run nodes are protected run state
//! ([`crate::process::guard_generic`]), so no validated write can change a
//! binding after the run exists. Export, import and replay preserve it as
//! ordinary journal data.
//!
//! **Ensure.** `run invoke` looks the key up in every namespace of the
//! store. An existing binding with the same inputs is returned with its
//! current run state and nothing is written (a retry after a lost
//! acknowledgement, or resume). Different inputs are `invocation_drift`. A
//! new key starts the run and records the binding in one command; on a
//! LadybugDB store the command holds the writer lock from its first read,
//! so concurrent ensures of one key create one run.
//!
//! **Recursion.** When the owner is an occurrence, its run, that run's
//! caller and so on form the ancestry chain. Invoking a definition that any
//! run in the chain was started from is `recursive_invocation`.
//!
//! **Outcomes** (ADR 0017): views report the run's outcome record
//! ([`run_state`]).

use std::collections::BTreeSet;

use pim_core::model::canonical_json;
use pim_core::{CommandStore, Error, GraphRead, Namespace, Node, NodeId, Result};
use pim_document::parse_mount_label;
use pim_document::profile::{ALIAS_LABEL_PREFIX, is_alias};
use serde_json::{Map, Value, json};

use crate::config::{self, UserInfo};
use crate::process::{
    self, DEFINITION_DIGEST_PROP, INSTANCE_OF, OCCURRENCE_KIND, Outcome, RUN_KIND,
};
use crate::store::find_node;

/// Run prop holding the invocation binding.
pub const INVOCATION_PROP: &str = "invocation";
/// Owner prop holding its hook generation (absent = 1).
pub const GENERATION_PROP: &str = "hook_generation";
/// Binding record version.
pub const BINDING_VERSION: u64 = 1;
/// Same key, different definition or parameters (envelope `conflict`).
pub const INVOCATION_DRIFT: &str = "invocation_drift";
/// The definition is already running in the owner's ancestry (`conflict`).
pub const RECURSIVE_INVOCATION: &str = "recursive_invocation";
/// The request names a generation other than the owner's current one
/// (`conflict`).
pub const STALE_GENERATION: &str = "stale_generation";
/// A guarded owner's sealed plan differs from the request (`conflict`,
/// ADR 0019).
pub const PLAN_MISMATCH: &str = "plan_mismatch";
/// `--retry` is not allowed: the latest invocation attempt is still running
/// or succeeded, or `--expect-attempt` names another attempt (`conflict`).
pub const RETRY_NOT_ALLOWED: &str = "retry_not_allowed";
/// `--digest` does not identify the target definition (`conflict`).
pub const DEFINITION_MISMATCH: &str = "definition_mismatch";
/// The owner is not an issue-app task/epic or a process occurrence
/// (`invalid_args`).
pub const INVALID_OWNER: &str = "invalid_owner";

/// Issue-app kinds that may own an invocation.
pub const ISSUE_OWNER_KINDS: &[&str] = &["task", "epic"];

fn conflict(code: &str, msg: impl Into<String>) -> Error {
    Error::Conflict(format!("{code}: {}", msg.into()))
}

/// One `run invoke` request.
#[derive(Clone, Debug, Default)]
pub struct InvokeRequest<'a> {
    /// Process alias or id (in the bound namespace).
    pub process: &'a str,
    /// Owner node: id, unique prefix, exact alias or `RUN:ELEMENT` in
    /// `owner_namespace`.
    pub owner: &'a str,
    /// Owner namespace (default: the run namespace).
    pub owner_namespace: Option<&'a str>,
    /// Hook name.
    pub hook: &'a str,
    /// Plan instance (default: derived, see the module docs).
    pub plan: Option<&'a str>,
    /// Expected generation (default: the owner's current one).
    pub generation: Option<u64>,
    /// Parameters (default `{}`).
    pub params: Option<Value>,
    /// Expected definition digest (mount digest or `definition_sha256`).
    pub digest: Option<&'a str>,
    /// Acting actor.
    pub by: Option<&'a str>,
    /// Start the next invocation attempt of the key (ADR 0016): only when
    /// the latest attempt ended without success.
    pub retry: bool,
    /// With `retry`: the attempt number the caller wants to exist; an
    /// existing attempt with this number is returned (a retry replayed after
    /// a lost acknowledgement).
    pub expect_attempt: Option<u64>,
    /// A review round (ADR 0018): `{iteration, subject, max_rounds,
    /// independent, revised_by}`. Its `iteration` joins the key; the whole
    /// object is pinned in the binding as `round`.
    pub round: Option<Value>,
}

fn sha256_json(v: &Value) -> String {
    let mut s = String::new();
    canonical_json(v, &mut s);
    // sha256 hex of the canonical bytes (the same helper as source hashes).
    pim_document::source_hash(s.as_bytes())
}

fn live<R: GraphRead + ?Sized>(store: &R, id: &NodeId) -> Result<Option<Node>> {
    Ok(store.node(id)?.filter(|n| !n.tombstoned))
}

/// The mount (name, digest) recorded on a node, if exactly one.
pub(crate) fn mount_of(n: &Node) -> Option<(String, String)> {
    let mut it = n.labels.iter().filter_map(|l| parse_mount_label(l));
    let first = it.next()?;
    it.next()
        .is_none()
        .then(|| (first.0.to_string(), first.1.to_string()))
}

/// Resolve an owner reference in `ns`: `RUN:ELEMENT` (an occurrence), an
/// exact `pim-alias`, else a node id or unique prefix.
pub(crate) fn find_owner<R: GraphRead + ?Sized>(
    store: &R,
    ns: &Namespace,
    target: &str,
) -> Result<Node> {
    if target.contains(':') {
        let (view, i) = process::find_occurrence(store, ns, target)?;
        let id = view.occ[i].id;
        return live(store, &id)?.ok_or_else(|| Error::NotFound(format!("occurrence {target}")));
    }
    let label = format!("{ALIAS_LABEL_PREFIX}{target}");
    let hits: Vec<Node> = store
        .nodes_in(ns)?
        .into_iter()
        .filter(|n| !n.tombstoned && n.labels.contains(&label))
        .collect();
    let id = match hits.as_slice() {
        [one] => one.id,
        [] => find_node(store, ns, target)?,
        _ => {
            return Err(Error::InvalidArgs(format!(
                "owner alias `{target}` is ambiguous in namespace {ns}"
            )));
        }
    };
    live(store, &id)?.ok_or_else(|| Error::NotFound(format!("owner {target} in namespace {ns}")))
}

pub(crate) fn check_owner(n: &Node) -> Result<()> {
    let issue = n.props.get(config::STAMP_APP).and_then(Value::as_str) == Some("issue");
    if n.kind == OCCURRENCE_KIND || (issue && ISSUE_OWNER_KINDS.contains(&n.kind.as_str())) {
        return Ok(());
    }
    Err(Error::InvalidArgs(format!(
        "{INVALID_OWNER}: node {} is a `{}` node; an invocation owner is an issue-app task or epic, or a process occurrence",
        n.id.to_hex(),
        n.kind
    )))
}

/// The owner's current hook generation.
pub fn generation_of(n: &Node) -> u64 {
    n.props
        .get(GENERATION_PROP)
        .and_then(Value::as_u64)
        .unwrap_or(1)
}

/// The invocation attempt number of a binding (1 when not recorded).
pub fn attempt_of(b: &Map<String, Value>) -> u64 {
    b.get("attempt").and_then(Value::as_u64).unwrap_or(1)
}

/// The binding recorded on run node `r`, if any.
pub fn binding_of(r: &Node) -> Option<&Map<String, Value>> {
    r.props.get(INVOCATION_PROP).and_then(Value::as_object)
}

fn bstr<'a>(b: &'a Map<String, Value>, k: &str) -> Option<&'a str> {
    b.get(k).and_then(Value::as_str)
}

/// The process identity within a mount: the mount digest and the process
/// key without its mount prefix. One mount (one digest) can hold several
/// processes, so the digest alone does not identify a process.
fn mounted_process(n: &Node) -> Option<String> {
    let (_, digest) = mount_of(n)?;
    Some(mounted_identity(&digest, &process::node_key(n)))
}

/// `DIGEST:LOCAL`: a mount digest and a process key without its `NAME#`
/// mount prefix.
fn mounted_identity(digest: &str, key: &str) -> String {
    let local = key.split_once('#').map_or(key, |(_, k)| k);
    format!("{digest}:{local}")
}

/// The identity of the definition a run was started from: (mounted process
/// identity, if mounted; the run's `definition_sha256`).
fn run_definition<R: GraphRead + ?Sized>(
    store: &R,
    r: &Node,
) -> Result<(Option<String>, Option<String>)> {
    let graph = r
        .props
        .get(DEFINITION_DIGEST_PROP)
        .and_then(Value::as_str)
        .map(str::to_string);
    let mut mount = None;
    for e in store
        .outgoing(&r.id)?
        .into_iter()
        .filter(|e| e.ty == INSTANCE_OF)
    {
        if let Some(p) = live(store, &e.to)? {
            mount = mounted_process(&p);
        }
    }
    Ok((mount, graph))
}

fn same_definition(
    a: &(Option<String>, Option<String>),
    b: &(Option<String>, Option<String>),
) -> bool {
    matches!((&a.0, &b.0), (Some(x), Some(y)) if x == y)
        || matches!((&a.1, &b.1), (Some(x), Some(y)) if x == y)
}

/// Every live run in the store (all known namespaces).
pub(crate) fn all_runs<R: GraphRead + ?Sized>(store: &R) -> Result<Vec<Node>> {
    let view = config::fold(store)?;
    let mut out = Vec::new();
    for ns in view.known_namespaces() {
        out.extend(
            store
                .nodes_in(&Namespace::new(ns.as_str()))?
                .into_iter()
                .filter(|n| !n.tombstoned && n.kind == RUN_KIND),
        );
    }
    out.sort_by_key(|n| n.id);
    out.dedup_by_key(|n| n.id);
    Ok(out)
}

/// What an invocation view reports about its run: its lifecycle `status`
/// and its outcome record (ADR 0017: `outcome`, `terminal`, `success`,
/// `recorded`, and when terminal `reason`, `end`, `outputs`).
pub fn run_state<R: GraphRead + ?Sized>(store: &R, r: &Node) -> Result<Value> {
    let view = process::load_run_read(store, r.id)?;
    let mut v = view.outcome_json();
    v["status"] = json!(view.status);
    Ok(v)
}

fn view<R: GraphRead + ?Sized>(store: &R, r: &Node) -> Result<Value> {
    Ok(json!({
        "run": r.id.to_hex(),
        "namespace": r.ns.as_str(),
        "run_state": run_state(store, r)?,
        "binding": binding_of(r).cloned().map_or(Value::Null, Value::Object),
    }))
}

/// The plan an occurrence owner inherits: the plan of the invocation that
/// started its run, else that run's process mount name.
fn inherited_plan<R: GraphRead + ?Sized>(store: &R, owner: &Node) -> Result<Option<String>> {
    if owner.kind != OCCURRENCE_KIND {
        return Ok(None);
    }
    let rid = process::run_of(store, &owner.id)?;
    let Some(r) = live(store, &rid)? else {
        return Ok(None);
    };
    if let Some(b) = binding_of(&r) {
        return Ok(bstr(b, "plan").map(str::to_string));
    }
    let mut plan = None;
    for e in store
        .outgoing(&r.id)?
        .into_iter()
        .filter(|e| e.ty == INSTANCE_OF)
    {
        if let Some(p) = live(store, &e.to)? {
            plan = mount_of(&p).map(|m| m.0);
        }
    }
    Ok(plan)
}

/// The plan of a request for `owner` (`run invoke`, `run repeat`, `run
/// rounds`): `requested`, else a guarded owner's sealed plan for its
/// current generation (ADR 0019), else the owner's mount name, else its
/// inherited plan ([`inherited_plan`]); none of these is `invalid_args`
/// asking for `--plan`. A plan is 1..128 characters without control
/// characters; on a guarded owner any plan other than the sealed one is
/// `plan_mismatch`.
pub(crate) fn resolve_plan<R: GraphRead + ?Sized>(
    store: &R,
    owner: &Node,
    requested: Option<&str>,
) -> Result<String> {
    let generation = generation_of(owner);
    let sealed_plan = crate::closeguard::is_guarded(owner)
        .then(|| crate::closeguard::sealed_plan(owner, generation))
        .flatten();
    let plan = match requested {
        Some(p) => p.to_string(),
        None => match sealed_plan.clone().or_else(|| mount_of(owner).map(|m| m.0)) {
            Some(p) => p,
            None => inherited_plan(store, owner)?.ok_or_else(|| {
                Error::InvalidArgs(format!(
                    "owner {} is not mounted and has no calling plan; pass --plan",
                    owner.id.to_hex()
                ))
            })?,
        },
    };
    if plan.is_empty() || plan.len() > 128 || plan.chars().any(char::is_control) {
        return Err(Error::InvalidArgs(
            "--plan must be 1..128 characters without control characters".into(),
        ));
    }
    if let Some(sp) = &sealed_plan
        && *sp != plan
    {
        return Err(conflict(
            PLAN_MISMATCH,
            format!(
                "owner {} sealed plan {sp} for generation {generation}; the request names plan {plan}",
                owner.id.to_hex()
            ),
        ));
    }
    Ok(plan)
}

/// `run invoke`: ensure the run of one invocation key (module docs).
pub fn invoke<S: CommandStore>(
    store: &mut S,
    u: &UserInfo,
    req: &InvokeRequest<'_>,
) -> Result<Outcome> {
    if !is_alias(req.hook) {
        return Err(Error::InvalidArgs(format!(
            "hook {:?} must match ^[A-Za-z][A-Za-z0-9_.-]{{0,63}}$",
            req.hook
        )));
    }
    let params = match &req.params {
        None => json!({}),
        Some(v @ Value::Object(_)) => v.clone(),
        Some(_) => {
            return Err(Error::InvalidArgs("--params must be a JSON object".into()));
        }
    };
    let params_sha256 = sha256_json(&params);
    let run_ns = u.resolved.ns.clone();
    let owner_ns = req
        .owner_namespace
        .map_or_else(|| run_ns.clone(), Namespace::new);
    config::validate_user_ns(owner_ns.as_str())?;
    let owner = find_owner(store, &owner_ns, req.owner)?;
    check_owner(&owner)?;
    let generation = generation_of(&owner);
    if let Some(g) = req.generation
        && g != generation
    {
        return Err(conflict(
            STALE_GENERATION,
            format!(
                "owner {} is at generation {generation}, not {g}",
                owner.id.to_hex()
            ),
        ));
    }

    // The target definition.
    let pid = process::find_process(store, &run_ns, req.process)?;
    let def = process::definition(store, pid)?;
    let pnode =
        live(store, &pid)?.ok_or_else(|| Error::NotFound(format!("process {}", req.process)))?;
    let mount = mount_of(&pnode);
    let graph_sha256 = def.graph.digest();
    let target = (
        mount.as_ref().map(|m| m.1.clone()),
        Some(graph_sha256.clone()),
    );
    if let Some(d) = req.digest
        && Some(d) != target.0.as_deref()
        && d != graph_sha256
    {
        return Err(conflict(
            DEFINITION_MISMATCH,
            format!(
                "process `{}` has digest {} (graph {graph_sha256}), not {d}",
                def.key,
                target.0.as_deref().unwrap_or("unmounted")
            ),
        ));
    }

    // The owner's ancestry: for an occurrence, its run, that run's caller...
    let runs = all_runs(store)?;
    let mut parent_run: Option<NodeId> = None;
    if owner.kind == OCCURRENCE_KIND {
        let mut cur = Some(process::run_of(store, &owner.id)?);
        parent_run = cur;
        let mut seen = BTreeSet::new();
        while let Some(rid) = cur.take() {
            if !seen.insert(rid) {
                break;
            }
            let Some(r) = live(store, &rid)? else { break };
            let recursion_target = (mounted_process(&pnode), target.1.clone());
            if same_definition(&run_definition(store, &r)?, &recursion_target) {
                return Err(conflict(
                    RECURSIVE_INVOCATION,
                    format!(
                        "run {} in the ancestry of owner {} was started from the definition of `{}`",
                        rid.to_hex(),
                        owner.id.to_hex(),
                        def.key
                    ),
                ));
            }
            let Some(b) = binding_of(&r) else { break };
            let next = bstr(b, "owner").and_then(|o| NodeId::parse(o).ok());
            if let Some(o) = next
                && let Some(on) = live(store, &o)?
                && on.kind == OCCURRENCE_KIND
            {
                cur = Some(process::run_of(store, &on.id)?);
            }
        }
    }
    let plan = resolve_plan(store, &owner, req.plan)?;
    if req.expect_attempt.is_some() && !req.retry {
        return Err(Error::InvalidArgs(
            "--expect-attempt applies to --retry only".into(),
        ));
    }
    if req.retry && req.round.is_some() {
        return Err(Error::InvalidArgs(
            "review rounds advance with `run repeat`, not --retry".into(),
        ));
    }
    let mut key = json!({
        "plan": plan,
        "owner": owner.id.to_hex(),
        "hook": req.hook,
        "generation": generation,
    });
    let round = req.round.clone();
    if let Some(r) = &round {
        key["iteration"] = r.get("iteration").cloned().unwrap_or(Value::Null);
    }
    // Ensure: every invocation attempt of this key (ADR 0016), by number.
    let iteration = round.as_ref().and_then(|r| r.get("iteration")).cloned();
    let owner_hex = owner.id.to_hex();
    let mut attempts: Vec<(u64, &Node)> = runs
        .iter()
        .filter_map(|r| {
            let b = binding_of(r)?;
            let same = bstr(b, "plan") == Some(plan.as_str())
                && bstr(b, "owner") == Some(owner_hex.as_str())
                && bstr(b, "hook") == Some(req.hook)
                && b.get("generation").and_then(Value::as_u64) == Some(generation)
                && b.get("round").and_then(|x| x.get("iteration")).cloned() == iteration;
            same.then(|| (attempt_of(b), r))
        })
        .collect();
    attempts.sort_by_key(|(n, r)| (*n, r.id));
    if attempts.windows(2).any(|w| w[0].0 == w[1].0) {
        return Err(Error::InvalidArgs(format!(
            "malformed_run: two runs carry attempt {} of one invocation",
            attempts
                .iter()
                .map(|a| a.0.to_string())
                .collect::<Vec<_>>()
                .join(",")
        )));
    }
    let check_drift = |r: &Node| -> Result<()> {
        let b = binding_of(r).expect("filtered on the binding");
        // The pinned mounted identity: mount digest plus local process key
        // (one mount can hold several processes), as for recursion.
        let pinned_def = b.get("definition");
        let pinned = (
            pinned_def
                .and_then(|d| d.get("mount_sha256"))
                .and_then(Value::as_str)
                .zip(
                    pinned_def
                        .and_then(|d| d.get("process_key"))
                        .and_then(Value::as_str),
                )
                .map(|(d, k)| mounted_identity(d, k)),
            b.get("definition")
                .and_then(|d| d.get(DEFINITION_DIGEST_PROP))
                .and_then(Value::as_str)
                .map(str::to_string),
        );
        let target_mounted = mounted_process(&pnode);
        let def_same = match (&pinned.0, &target_mounted) {
            (Some(a), Some(b)) => a == b,
            (None, None) => pinned.1 == target.1,
            _ => false,
        };
        let round_same = b.get("round").cloned() == round;
        if !def_same || !round_same || bstr(b, "params_sha256") != Some(params_sha256.as_str()) {
            return Err(conflict(
                INVOCATION_DRIFT,
                format!(
                    "invocation (plan {plan}, owner {}, hook {}, generation {generation}) is bound to run {} with definition {} and params {}; the request has definition {} and params {params_sha256}",
                    owner.id.to_hex(),
                    req.hook,
                    r.id.to_hex(),
                    pinned.0.or(pinned.1).unwrap_or_default(),
                    bstr(b, "params_sha256").unwrap_or_default(),
                    target.0.clone().unwrap_or(graph_sha256.clone()),
                ),
            ));
        }
        Ok(())
    };
    let existing = |r: &Node, store: &S| -> Result<Outcome> {
        check_drift(r)?;
        let mut v = view(store, r)?;
        v["status"] = json!("existing");
        v["run_view"] = run_view(store, r)?;
        let human = format!("existing invocation: run {}", r.id.to_hex());
        Ok((v, human))
    };
    let attempt = match (req.retry, attempts.last()) {
        (false, None) => 1,
        (false, Some((_, r))) => return existing(r, store),
        (true, None) => {
            return Err(conflict(
                RETRY_NOT_ALLOWED,
                format!(
                    "owner {} has no invocation of hook {} (plan {plan}, generation {generation}) to retry",
                    owner.id.to_hex(),
                    req.hook
                ),
            ));
        }
        (true, Some((n, r))) => {
            if let Some(e) = req.expect_attempt {
                if let Some((_, hit)) = attempts.iter().find(|(m, _)| *m == e) {
                    return existing(hit, store);
                }
                if e != n + 1 {
                    return Err(conflict(
                        RETRY_NOT_ALLOWED,
                        format!("--expect-attempt {e}: the latest invocation attempt is {n}"),
                    ));
                }
            }
            let outcome = process::load_run_read(store, r.id)?.outcome().to_string();
            let terminal = process::TERMINAL_OUTCOMES.contains(&outcome.as_str());
            if !terminal || outcome == process::OUTCOME_SUCCEEDED {
                return Err(conflict(
                    RETRY_NOT_ALLOWED,
                    format!(
                        "invocation attempt {n} (run {}) is {outcome}; only an attempt that ended without success can be retried",
                        r.id.to_hex()
                    ),
                ));
            }
            check_drift(r)?;
            n + 1
        }
    };
    if attempt > 1 {
        key["attempt"] = json!(attempt);
    }
    let key_sha256 = sha256_json(&key);

    let mut binding = json!({
        "version": BINDING_VERSION,
        "key_sha256": key_sha256,
        "plan": plan,
        "owner": owner.id.to_hex(),
        "owner_namespace": owner.ns.as_str(),
        "owner_kind": owner.kind,
        "hook": req.hook,
        "generation": generation,
        "attempt": attempt,
        "definition": {
            "process": pid.to_hex(),
            "process_key": def.key,
            "mount": mount.as_ref().map(|m| m.0.clone()),
            "mount_sha256": mount.as_ref().map(|m| m.1.clone()),
            DEFINITION_DIGEST_PROP: graph_sha256,
        },
        "params": params,
        "params_sha256": params_sha256,
        "parent_run": parent_run.map(|r| r.to_hex()),
    });
    if let Some(r) = round {
        binding["round"] = r;
    }
    let (started, _) = process::start_with(
        store,
        u,
        &pid.to_hex(),
        req.by,
        [(INVOCATION_PROP.to_string(), binding)]
            .into_iter()
            .collect(),
    )?;
    let run = NodeId::parse(started["run"].as_str().unwrap_or_default())?;
    let r = live(store, &run)?.ok_or_else(|| Error::Internal("started run is missing".into()))?;
    let mut v = view(store, &r)?;
    v["status"] = json!("created");
    v["run_view"] = started;
    let human = format!(
        "invoked {} for {} hook {} (generation {generation}, attempt {attempt}): run {}",
        def.key,
        owner.id.to_hex(),
        req.hook,
        run.to_hex()
    );
    Ok((v, human))
}

/// The run's process view (`run show`), or its read-only history when its
/// definition changed after completion.
fn run_view<R: GraphRead + ?Sized>(store: &R, r: &Node) -> Result<Value> {
    Ok(process::load_run_read(store, r.id)?.to_json())
}

/// `run invocations OWNER`: every invocation the owner bound, by key.
pub fn invocations<R: GraphRead + ?Sized>(
    store: &R,
    u: &UserInfo,
    owner: &str,
    owner_namespace: Option<&str>,
) -> Result<Outcome> {
    let ns = owner_namespace.map_or_else(|| u.resolved.ns.clone(), Namespace::new);
    let owner = find_owner(store, &ns, owner)?;
    let id = owner.id.to_hex();
    let mut out: Vec<Value> = all_runs(store)?
        .iter()
        .filter(|r| binding_of(r).and_then(|b| bstr(b, "owner")) == Some(id.as_str()))
        .map(|r| view(store, r))
        .collect::<Result<_>>()?;
    out.sort_by(|a, b| {
        let k = |v: &Value| {
            (
                v["binding"]["plan"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string(),
                v["binding"]["hook"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string(),
                v["binding"]["generation"].as_u64().unwrap_or(0),
                // Rounds of one series in iteration order (ADR 0018), then
                // invocation attempts in order.
                v["binding"]["round"]["iteration"].as_u64().unwrap_or(0),
                v["binding"]["attempt"].as_u64().unwrap_or(1),
                v["run"].as_str().unwrap_or_default().to_string(),
            )
        };
        k(a).cmp(&k(b))
    });
    let human = format!("{} invocation(s) of {id}", out.len());
    Ok((
        json!({"owner": id, "owner_namespace": owner.ns.as_str(), "generation": generation_of(&owner), "invocations": out}),
        human,
    ))
}

/// `run caller RUN`: the binding of a run (`binding: null` for a run
/// started without one).
pub fn caller<R: GraphRead + ?Sized>(store: &R, u: &UserInfo, run: &str) -> Result<Outcome> {
    let rid = process::find_run(store, &u.resolved.ns, run)?;
    let r = live(store, &rid)?.ok_or_else(|| Error::NotFound(format!("run {run}")))?;
    let v = view(store, &r)?;
    let human = match binding_of(&r) {
        Some(b) => format!(
            "run {} invoked by {} hook {} (plan {}, generation {})",
            rid.to_hex(),
            bstr(b, "owner").unwrap_or_default(),
            bstr(b, "hook").unwrap_or_default(),
            bstr(b, "plan").unwrap_or_default(),
            b.get("generation").and_then(Value::as_u64).unwrap_or(0)
        ),
        None => format!("run {} has no caller", rid.to_hex()),
    };
    Ok((v, human))
}
