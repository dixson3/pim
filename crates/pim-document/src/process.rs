//! C12 process-definition profile validation (ADR 0014; operator
//! decision decisions-P6.md, Decision 1 = yes, Decision 2 = A).
//!
//! The rules mirror Momotron's graph validation and are
//! **not** core invariants: generic writes can bypass them, like the
//! `same_kind` runner check of the AppSpec rule layer. They run in two places:
//!
//! * at document compile time, on the resolved [`Definition`] of a
//!   namespace bound to the `process` app ([`validate_definition`]), so
//!   `compile_definition`, `validate` and `instantiate` refuse an invalid
//!   process before anything is applied; every violation is one
//!   `invalid_process` diagnostic with a `rule` and a source anchor;
//! * when a run starts, on the definition graph read back from a store
//!   (`pim_app::process`), through the same span-free [`check`].
//!
//! Rules ([`Violation::rule`]), checked per process in this order:
//!
//! | rule | refused |
//! | :-- | :-- |
//! | `missing_executor` | a `task` without an `:executor` |
//! | `invalid_outcomes` | a gateway whose `:outcomes` is not a non-empty vector of distinct names |
//! | `undeclared_default` | a gateway `:default` that is not one of its `:outcomes` |
//! | `invalid_end_result` | an end `:result` other than `:success` / `:exception` |
//! | `invalid_outputs` | an end `:outputs` that is not a contract map, or one on an exception end |
//! | `unknown_output_source` | an output `:from` that names no task of the process |
//! | `start_event_count` | not exactly one start event |
//! | `end_event_count` / `success_end_count` | no end event / no success end |
//! | `error_end_count` | more than one error end (an exception end without inflows) |
//! | `flow_into_start` / `flow_out_of_end` | a flow into a start or out of an end |
//! | `missing_outcome` | a gateway outflow without an `:outcome` |
//! | `undeclared_outcome` | an `:outcome` outside the gateway's `:outcomes` |
//! | `duplicate_outcome` | two outflows of one gateway with the same `:outcome` |
//! | `unexpected_outcome` | an `:outcome` on a flow out of a non-gateway |
//! | `implicit_parallel_split` | a second outflow of a start event or task: a parallel split, refused as `unsupported_bpmn_construct` (C12 register) |
//! | `process_cycle_unsupported` | a sequence-flow cycle (anchored at the cycle-closing flow) |
//! | `unreachable_element` / `cannot_reach_end` | an element (other than the error end) not reachable from start / unable to reach an end |
//! | `ambiguous_join` | an element conditional on a gateway that also depends on a flow from outside its branches |
//!
//! When the flow graph has a cycle, the reachability and join rules (which
//! assume a DAG) are skipped; when the start or end count is wrong,
//! reachability is skipped. At the definition level there are three more
//! rules: `element_outside_process` (an element not declared inside a
//! `(process ...)` scope), `cross_process_flow` (a flow between elements of
//! different processes) and `run_state_in_definition` (a run-state kind or
//! run link, which only the `process` builtin writes).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::diag::{Code, Diagnostic, Span, sort_diagnostics};
use crate::resolve::Definition;
use crate::syntax::Cst;

/// Kind of a process definition's root node.
pub const PROCESS_KIND: &str = "process";
/// Element kind: start event.
pub const START_KIND: &str = "start-event";
/// Element kind: end event.
pub const END_KIND: &str = "end-event";
/// Element kind: task.
pub const TASK_KIND: &str = "task";
/// Element kind: exclusive gateway.
pub const GATEWAY_KIND: &str = "exclusive-gateway";
/// Element kinds, in no particular order.
pub const ELEMENT_KINDS: &[&str] = &[START_KIND, END_KIND, TASK_KIND, GATEWAY_KIND];
/// Flow edge type.
pub const FLOW_EDGE: &str = "sequence-flow";
/// Membership edge type (element -> process).
pub const MEMBERSHIP_EDGE: &str = "element-of";
/// End-event prop: `success` (default) or `exception` (ADR 0017).
pub const END_RESULT_PROP: &str = "result";
/// End result: the run succeeds here (subject to the output contract).
pub const END_SUCCESS: &str = "success";
/// End result: the run ends in an exception here.
pub const END_EXCEPTION: &str = "exception";
/// Success-end prop: the declared output contract (ADR 0017).
pub const OUTPUTS_PROP: &str = "outputs";
/// Run-state node kinds (written only by the `process` builtin).
pub const RUN_KINDS: &[&str] = &["process-run", "occurrence", "attempt"];
/// Run-link edge types (written only by the `process` builtin).
pub const RUN_EDGES: &[&str] = &["instance-of", "occurrence-of", "in-run", "attempt-of"];

/// Element kind of a process graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ElementKind {
    /// `start-event`.
    Start,
    /// `end-event`.
    End,
    /// `task`.
    Task,
    /// `exclusive-gateway`.
    Gateway,
}

impl ElementKind {
    /// The element kind of a node kind, if it is one.
    pub fn of(kind: &str) -> Option<ElementKind> {
        match kind {
            START_KIND => Some(ElementKind::Start),
            END_KIND => Some(ElementKind::End),
            TASK_KIND => Some(ElementKind::Task),
            GATEWAY_KIND => Some(ElementKind::Gateway),
            _ => None,
        }
    }

    /// The node kind name.
    pub fn as_str(self) -> &'static str {
        match self {
            ElementKind::Start => START_KIND,
            ElementKind::End => END_KIND,
            ElementKind::Task => TASK_KIND,
            ElementKind::Gateway => GATEWAY_KIND,
        }
    }
}

/// One element of a process graph.
#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    /// Display key (qualified alias, or node id).
    pub key: String,
    /// Kind.
    pub kind: ElementKind,
    /// The element's props (`executor`, `outcomes`, `default`, ...).
    pub props: BTreeMap<String, Value>,
}

impl Element {
    /// Declared gateway outcomes, when `outcomes` is a vector of strings.
    pub fn outcomes(&self) -> Option<Vec<&str>> {
        self.props
            .get("outcomes")?
            .as_array()?
            .iter()
            .map(Value::as_str)
            .collect()
    }

    /// The result of an end event (`success` when absent); `None` for other
    /// kinds or an invalid value.
    pub fn end_result(&self) -> Option<&str> {
        if self.kind != ElementKind::End {
            return None;
        }
        match self.props.get(END_RESULT_PROP) {
            None | Some(Value::Null) => Some(END_SUCCESS),
            Some(v) => v
                .as_str()
                .filter(|r| [END_SUCCESS, END_EXCEPTION].contains(r)),
        }
    }

    /// The local name of the element: its key after the last `/`.
    pub fn local_name(&self) -> &str {
        self.key.rsplit('/').next().unwrap_or(&self.key)
    }

    /// The gateway `default` outcome, when it is a string.
    pub fn default_outcome(&self) -> Option<&str> {
        self.props.get("default").and_then(Value::as_str)
    }
}

/// One sequence flow of a process graph.
#[derive(Clone, Debug, PartialEq)]
pub struct Flow {
    /// Display key (qualified alias, or edge id).
    pub key: String,
    /// Index of the source element.
    pub from: usize,
    /// Index of the destination element.
    pub to: usize,
    /// The `outcome` prop, if any (any JSON value; checked here).
    pub outcome: Option<Value>,
}

/// Type of one declared output (ADR 0017).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputType {
    /// A JSON string.
    String,
    /// Any JSON number.
    Number,
    /// A JSON integer.
    Integer,
    /// `true` / `false`.
    Boolean,
    /// A JSON object.
    Object,
    /// A JSON array.
    Array,
    /// Any non-null value.
    Any,
}

impl OutputType {
    fn parse(s: &str) -> Option<OutputType> {
        Some(match s {
            "string" => OutputType::String,
            "number" => OutputType::Number,
            "integer" => OutputType::Integer,
            "boolean" => OutputType::Boolean,
            "object" => OutputType::Object,
            "array" => OutputType::Array,
            "any" => OutputType::Any,
            _ => return None,
        })
    }

    /// The type name.
    pub fn as_str(self) -> &'static str {
        match self {
            OutputType::String => "string",
            OutputType::Number => "number",
            OutputType::Integer => "integer",
            OutputType::Boolean => "boolean",
            OutputType::Object => "object",
            OutputType::Array => "array",
            OutputType::Any => "any",
        }
    }

    /// True if `v` (non-null) has this type.
    pub fn accepts(self, v: &Value) -> bool {
        match self {
            OutputType::String => v.is_string(),
            OutputType::Number => v.is_number(),
            OutputType::Integer => v.is_i64() || v.is_u64(),
            OutputType::Boolean => v.is_boolean(),
            OutputType::Object => v.is_object(),
            OutputType::Array => v.is_array(),
            OutputType::Any => !v.is_null(),
        }
    }
}

/// One declared output of a success end (ADR 0017).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutputSpec {
    /// Output name (a key of a task attempt's `outputs`).
    pub name: String,
    /// Required type.
    pub ty: OutputType,
    /// Must be present for the run to succeed (default true).
    pub required: bool,
    /// Producing task, by local name; `None`: the last task (in flow
    /// order) whose successful attempt reported it.
    pub from: Option<String>,
}

/// Parse an end event's `:outputs` contract: a map from name to a type
/// (`:string`, ...) or to `{:type T :required BOOL :from TASK}`. Absent or
/// null means no contract.
pub fn output_contract(e: &Element) -> Result<Vec<OutputSpec>, String> {
    let Some(v) = e.props.get(OUTPUTS_PROP).filter(|v| !v.is_null()) else {
        return Ok(Vec::new());
    };
    let m = v
        .as_object()
        .ok_or_else(|| format!("`:outputs` must be a map, got {v}"))?;
    let mut out = Vec::new();
    for (name, spec) in m {
        if name.is_empty() {
            return Err("an output name must not be empty".into());
        }
        let bad = |what: &str| format!("output `{name}`: {what}, got {spec}");
        let (ty, required, from) = match spec {
            Value::String(t) => (t.as_str(), true, None),
            Value::Object(o) => {
                if let Some(k) = o
                    .keys()
                    .find(|k| !["type", "required", "from"].contains(&k.as_str()))
                {
                    return Err(bad(&format!("unknown key `{k}`")));
                }
                let ty = match o.get("type") {
                    None => "any",
                    Some(t) => t
                        .as_str()
                        .ok_or_else(|| bad("`:type` must be a type name"))?,
                };
                let required = match o.get("required") {
                    None => true,
                    Some(r) => r
                        .as_bool()
                        .ok_or_else(|| bad("`:required` must be a boolean"))?,
                };
                let from = match o.get("from") {
                    None | Some(Value::Null) => None,
                    Some(f) => Some(
                        f.as_str()
                            .ok_or_else(|| bad("`:from` must name a task"))?
                            .to_string(),
                    ),
                };
                (ty, required, from)
            }
            _ => return Err(bad("expected a type name or a map")),
        };
        let ty = OutputType::parse(ty).ok_or_else(|| {
            bad("`:type` must be one of string, number, integer, boolean, object, array, any")
        })?;
        out.push(OutputSpec {
            name: name.clone(),
            ty,
            required,
            from,
        });
    }
    Ok(out)
}

/// A process definition as a graph: elements and flows in a stable order
/// (the order decides which flow closes a cycle).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProcessGraph {
    /// Display key of the process node.
    pub process: String,
    /// Elements.
    pub elements: Vec<Element>,
    /// Flows, between elements of this process.
    pub flows: Vec<Flow>,
}

/// What a violation is anchored on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subject {
    /// The process node.
    Process,
    /// An element (index).
    Element(usize),
    /// A prop value of an element.
    ElementProp(usize, &'static str),
    /// A flow (index).
    Flow(usize),
    /// A prop value of a flow.
    FlowProp(usize, &'static str),
}

/// One C12 rule violation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Violation {
    /// `invalid_process`, or `unsupported_bpmn_construct` for a construct
    /// in the C12 unsupported register (an implicit parallel split).
    pub code: Code,
    /// Rule id.
    pub rule: &'static str,
    /// Anchor.
    pub subject: Subject,
    /// Human-readable message.
    pub message: String,
    /// A second location (the other outflow of an implicit split). At the
    /// document layer the diagnostic is anchored on whichever of `subject`
    /// and `related` is declared later in the source; the other is given
    /// as `related`.
    pub related: Option<Subject>,
}

impl Violation {
    fn new(rule: &'static str, subject: Subject, message: String) -> Violation {
        Violation {
            code: Code::InvalidProcess,
            rule,
            subject,
            message,
            related: None,
        }
    }
}

fn outcome_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// Element props **not** covered by [`ProcessGraph::digest`]: the loader's
/// stamps (`app`, `app_hash`) and the runtime-only lifecycle `status`.
/// Every other element prop is hashed (routing, rework, execution, and
/// everything that goes into an executor packet: `title`, `description`,
/// `params`, `outputs`, ...). Alias carriers are labels, never props.
pub const DIGEST_EXCLUDED_PROPS: &[&str] = &["app", "app_hash", "status"];

impl ProcessGraph {
    /// sha256 hex of the canonical C12 graph: the process key, every
    /// element (key, kind and every prop outside [`DIGEST_EXCLUDED_PROPS`])
    /// and every flow (key, source
    /// and target keys, outcome), in graph order. A run records it at start
    /// and refuses to proceed on another definition
    /// (`process_definition_changed`).
    pub fn digest(&self) -> String {
        use sha2::{Digest, Sha256};
        let elements: Vec<Value> = self
            .elements
            .iter()
            .map(|e| {
                let props: serde_json::Map<String, Value> = e
                    .props
                    .iter()
                    // A null prop is an unset one (`--set k=null`).
                    .filter(|(k, v)| !DIGEST_EXCLUDED_PROPS.contains(&k.as_str()) && !v.is_null())
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect();
                serde_json::json!({"key": e.key, "kind": e.kind.as_str(), "props": props})
            })
            .collect();
        let flows: Vec<Value> = self
            .flows
            .iter()
            .map(|f| {
                serde_json::json!({
                    "key": f.key,
                    "from": self.elements[f.from].key,
                    "to": self.elements[f.to].key,
                    "outcome": f.outcome,
                })
            })
            .collect();
        let v = serde_json::json!({"process": self.process, "elements": elements, "flows": flows});
        let mut text = String::new();
        pim_core::model::canonical_json(&v, &mut text);
        hex::encode(Sha256::digest(text.as_bytes()))
    }

    /// Index of the only element of `kind`, if exactly one exists.
    pub fn only(&self, kind: ElementKind) -> Option<usize> {
        let mut it = self
            .elements
            .iter()
            .enumerate()
            .filter(|(_, e)| e.kind == kind)
            .map(|(i, _)| i);
        match (it.next(), it.next()) {
            (Some(i), None) => Some(i),
            _ => None,
        }
    }

    /// True for the error end: an `:exception` end event without inflows.
    /// It is never reached by flow; a run that cannot progress ends there
    /// (ADR 0017).
    pub fn is_error_end(&self, i: usize) -> bool {
        let e = &self.elements[i];
        e.end_result() == Some(END_EXCEPTION) && self.preds(i).next().is_none()
    }

    /// The error end, if the process declares one.
    pub fn error_end(&self) -> Option<usize> {
        (0..self.elements.len()).find(|i| self.is_error_end(*i))
    }

    /// Indices of the flows into element `i`.
    pub fn preds(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        self.flows
            .iter()
            .enumerate()
            .filter(move |(_, f)| f.to == i)
            .map(|(k, _)| k)
    }

    /// Indices of the flows out of element `i`.
    pub fn succs(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        self.flows
            .iter()
            .enumerate()
            .filter(move |(_, f)| f.from == i)
            .map(|(k, _)| k)
    }

    /// Elements in a deterministic topological order (Kahn's algorithm,
    /// ties broken by element order), or `None` if the flows have a cycle.
    pub fn topo(&self) -> Option<Vec<usize>> {
        let n = self.elements.len();
        let mut indeg = vec![0usize; n];
        for f in &self.flows {
            indeg[f.to] += 1;
        }
        let mut ready: BTreeSet<usize> = (0..n).filter(|i| indeg[*i] == 0).collect();
        let mut out = Vec::with_capacity(n);
        while let Some(i) = ready.pop_first() {
            out.push(i);
            for k in self.succs(i).collect::<Vec<_>>() {
                let t = self.flows[k].to;
                indeg[t] -= 1;
                if indeg[t] == 0 {
                    ready.insert(t);
                }
            }
        }
        (out.len() == n).then_some(out)
    }

    /// The first cycle-closing flow: a depth-first search from the start
    /// (then from every remaining element, in order), following flows in
    /// order; the first flow into an element still on the stack.
    fn back_edge(&self) -> Option<usize> {
        let n = self.elements.len();
        // 0 = unvisited, 1 = on stack, 2 = done.
        let mut state = vec![0u8; n];
        let roots = self
            .only(ElementKind::Start)
            .into_iter()
            .chain(0..n)
            .collect::<Vec<_>>();
        for root in roots {
            if state[root] != 0 {
                continue;
            }
            let mut stack: Vec<(usize, Vec<usize>, usize)> =
                vec![(root, self.succs(root).collect(), 0)];
            state[root] = 1;
            while let Some((node, succ, pos)) = stack.last_mut() {
                if *pos == succ.len() {
                    state[*node] = 2;
                    stack.pop();
                    continue;
                }
                let k = succ[*pos];
                *pos += 1;
                let t = self.flows[k].to;
                match state[t] {
                    1 => return Some(k),
                    0 => {
                        state[t] = 1;
                        stack.push((t, self.succs(t).collect(), 0));
                    }
                    _ => {}
                }
            }
        }
        None
    }

    fn reach(&self, from: &[usize], forward: bool) -> BTreeSet<usize> {
        let mut seen = BTreeSet::new();
        let mut stack = from.to_vec();
        while let Some(i) = stack.pop() {
            if !seen.insert(i) {
                continue;
            }
            for f in &self.flows {
                if forward && f.from == i {
                    stack.push(f.to);
                } else if !forward && f.to == i {
                    stack.push(f.from);
                }
            }
        }
        seen
    }
}

/// A valid `:repeat` value (see [`check`]).
fn valid_repeat(r: &Value) -> bool {
    r.as_object().is_some_and(|m| {
        m.iter().all(|(k, v)| match k.as_str() {
            "max_rounds" => v.as_u64().is_some_and(|n| n > 0),
            "independent" => v.is_boolean(),
            _ => false,
        })
    })
}

/// Check one process graph against the C12 rules; an empty result means
/// valid. Violations come in rule order, then element / flow order.
pub fn check(g: &ProcessGraph) -> Vec<Violation> {
    let mut out = Vec::new();
    // Element rules.
    for (i, e) in g.elements.iter().enumerate() {
        // `:repeat` (ADR 0018), on any element: a map with only
        // `:max_rounds` (a positive integer) and `:independent` (a boolean).
        if let Some(r) = e.props.get("repeat").filter(|r| !r.is_null())
            && !valid_repeat(r)
        {
            out.push(Violation::new(
                "invalid_repeat",
                Subject::ElementProp(i, "repeat"),
                format!(
                    "`{}`: `:repeat` must be a map with only `:max_rounds` (a positive integer) and `:independent` (a boolean), got {r}",
                    e.key
                ),
            ));
        }
        match e.kind {
            ElementKind::Task => {
                if e.props.get("executor").is_none_or(Value::is_null) {
                    out.push(Violation::new(
                        "missing_executor",
                        Subject::Element(i),
                        format!("task `{}` has no `:executor`", e.key),
                    ));
                }
                if let Some(r) = e.props.get("rework").filter(|r| !r.is_null()) {
                    let ok = r.as_object().is_some_and(|m| {
                        m.get("max_cycles")
                            .is_none_or(|v| v.is_null() || v.as_u64().is_some())
                    });
                    if !ok {
                        out.push(Violation::new(
                            "invalid_rework",
                            Subject::ElementProp(i, "rework"),
                            format!(
                                "task `{}`: `:rework` must be a map whose `:max_cycles` is a non-negative integer, got {r}",
                                e.key
                            ),
                        ));
                    }
                }
            }
            ElementKind::Gateway => {
                let outcomes = e.outcomes();
                let distinct = outcomes.as_ref().is_some_and(|o| {
                    !o.is_empty()
                        && o.iter().all(|s| !s.is_empty())
                        && o.iter().collect::<BTreeSet<_>>().len() == o.len()
                });
                if !distinct {
                    let subject = if e.props.contains_key("outcomes") {
                        Subject::ElementProp(i, "outcomes")
                    } else {
                        Subject::Element(i)
                    };
                    out.push(Violation::new(
                        "invalid_outcomes",
                        subject,
                        format!(
                            "exclusive-gateway `{}` needs `:outcomes`, a non-empty vector of distinct names",
                            e.key
                        ),
                    ));
                } else if let Some(d) = e.props.get("default") {
                    let ok = d
                        .as_str()
                        .is_some_and(|d| outcomes.as_ref().is_some_and(|o| o.contains(&d)));
                    if !ok {
                        out.push(Violation::new(
                            "undeclared_default",
                            Subject::ElementProp(i, "default"),
                            format!(
                                "`:default` {} of exclusive-gateway `{}` is not one of its `:outcomes`",
                                outcome_text(d),
                                e.key
                            ),
                        ));
                    }
                }
            }
            ElementKind::End => {
                match e.end_result() {
                    None => out.push(Violation::new(
                        "invalid_end_result",
                        Subject::ElementProp(i, END_RESULT_PROP),
                        format!(
                            "end event `{}`: `:result` must be :success or :exception",
                            e.key
                        ),
                    )),
                    Some(r) => match output_contract(e) {
                        Err(m) => out.push(Violation::new(
                            "invalid_outputs",
                            Subject::ElementProp(i, OUTPUTS_PROP),
                            format!("end event `{}`: {m}", e.key),
                        )),
                        Ok(c) if !c.is_empty() && r == END_EXCEPTION => out.push(Violation::new(
                            "invalid_outputs",
                            Subject::ElementProp(i, OUTPUTS_PROP),
                            format!(
                                "end event `{}` is an exception end; only success ends declare `:outputs`",
                                e.key
                            ),
                        )),
                        Ok(c) => {
                            for spec in c {
                                let Some(f) = &spec.from else { continue };
                                let found = g.elements.iter().any(|t| {
                                    t.kind == ElementKind::Task && t.local_name() == f
                                });
                                if !found {
                                    out.push(Violation::new(
                                        "unknown_output_source",
                                        Subject::ElementProp(i, OUTPUTS_PROP),
                                        format!(
                                            "end event `{}`: output `{}` names `:from {f}`, which is not a task of process `{}`",
                                            e.key, spec.name, g.process
                                        ),
                                    ));
                                }
                            }
                        }
                    },
                }
            }
            _ => {}
        }
    }
    // Start / end counts.
    let mut counts_ok = true;
    let starts: Vec<usize> = (0..g.elements.len())
        .filter(|i| g.elements[*i].kind == ElementKind::Start)
        .collect();
    if starts.len() != 1 {
        counts_ok = false;
        let subject = starts
            .get(1)
            .map_or(Subject::Process, |i| Subject::Element(*i));
        out.push(Violation::new(
            "start_event_count",
            subject,
            format!(
                "process `{}` needs exactly one start-event, found {}",
                g.process,
                starts.len()
            ),
        ));
    }
    let ends: Vec<usize> = (0..g.elements.len())
        .filter(|i| g.elements[*i].kind == ElementKind::End)
        .collect();
    if ends.is_empty() {
        counts_ok = false;
        out.push(Violation::new(
            "end_event_count",
            Subject::Process,
            format!("process `{}` needs at least one end-event", g.process),
        ));
    } else if !ends
        .iter()
        // An invalid `:result` is reported once, by `invalid_end_result`.
        .any(|i| g.elements[*i].end_result() != Some(END_EXCEPTION))
    {
        out.push(Violation::new(
            "success_end_count",
            Subject::Element(ends[0]),
            format!(
                "process `{}` needs at least one success end (an end-event whose `:result` is :success or absent)",
                g.process
            ),
        ));
    }
    let error_ends: Vec<usize> = ends
        .iter()
        .copied()
        .filter(|i| g.is_error_end(*i))
        .collect();
    if error_ends.len() > 1 {
        out.push(Violation::new(
            "error_end_count",
            Subject::Element(error_ends[1]),
            format!(
                "process `{}` declares {} exception ends without inflows; at most one error end is allowed",
                g.process,
                error_ends.len()
            ),
        ));
    }
    // Flow rules.
    let mut seen_outcomes: BTreeMap<(usize, String), usize> = BTreeMap::new();
    let mut plain_out: BTreeMap<usize, usize> = BTreeMap::new();
    for (k, f) in g.flows.iter().enumerate() {
        let (src, dst) = (&g.elements[f.from], &g.elements[f.to]);
        if matches!(src.kind, ElementKind::Start | ElementKind::Task) {
            if let Some(first) = plain_out.get(&f.from) {
                out.push(Violation {
                    code: Code::UnsupportedBpmnConstruct,
                    rule: "implicit_parallel_split",
                    subject: Subject::Flow(k),
                    message: format!(
                        "flows `{}` and `{}` both leave `{}`: an implicit parallel split is outside the v1 process profile; branch with an exclusive-gateway",
                        g.flows[*first].key, f.key, src.key
                    ),
                    related: Some(Subject::Flow(*first)),
                });
            } else {
                plain_out.insert(f.from, k);
            }
        }
        if dst.kind == ElementKind::Start {
            out.push(Violation::new(
                "flow_into_start",
                Subject::Flow(k),
                format!("flow `{}` enters start event `{}`", f.key, dst.key),
            ));
        }
        if src.kind == ElementKind::End {
            out.push(Violation::new(
                "flow_out_of_end",
                Subject::Flow(k),
                format!("flow `{}` leaves end event `{}`", f.key, src.key),
            ));
        }
        let outcome = f.outcome.as_ref().filter(|v| !v.is_null());
        match (src.kind, outcome) {
            (ElementKind::Gateway, None) => out.push(Violation::new(
                "missing_outcome",
                Subject::Flow(k),
                format!(
                    "flow `{}` leaves exclusive-gateway `{}` without an `:outcome`",
                    f.key, src.key
                ),
            )),
            (ElementKind::Gateway, Some(v)) => {
                let declared = src.outcomes().unwrap_or_default();
                match v.as_str().filter(|s| declared.contains(s)) {
                    None => out.push(Violation::new(
                        "undeclared_outcome",
                        Subject::FlowProp(k, "outcome"),
                        format!(
                            "flow `{}`: outcome {} is not declared by exclusive-gateway `{}` (outcomes: {})",
                            f.key,
                            outcome_text(v),
                            src.key,
                            declared.join(", ")
                        ),
                    )),
                    Some(s) => {
                        if let Some(first) = seen_outcomes.insert((f.from, s.to_string()), k) {
                            seen_outcomes.insert((f.from, s.to_string()), first);
                            out.push(Violation::new(
                                "duplicate_outcome",
                                Subject::FlowProp(k, "outcome"),
                                format!(
                                    "flow `{}`: outcome `{s}` of exclusive-gateway `{}` is already taken by flow `{}`",
                                    f.key, src.key, g.flows[first].key
                                ),
                            ));
                        }
                    }
                }
            }
            (_, Some(v)) => out.push(Violation::new(
                "unexpected_outcome",
                Subject::FlowProp(k, "outcome"),
                format!(
                    "flow `{}` carries outcome {} but leaves `{}`, which is not an exclusive-gateway",
                    f.key,
                    outcome_text(v),
                    src.key
                ),
            )),
            (_, None) => {}
        }
    }
    // Cycles: refused; the DAG rules below are then skipped.
    if let Some(k) = g.back_edge() {
        let f = &g.flows[k];
        out.push(Violation::new(
            "process_cycle_unsupported",
            Subject::Flow(k),
            format!(
                "flow `{}` ({} -> {}) closes a sequence-flow cycle; loops are outside the v1 profile (use bounded rework)",
                f.key, g.elements[f.from].key, g.elements[f.to].key
            ),
        ));
        return out;
    }
    if counts_ok {
        let start = g.only(ElementKind::Start).expect("one start");
        let fwd = g.reach(&[start], true);
        let back = g.reach(&ends, false);
        for (i, e) in g.elements.iter().enumerate() {
            if g.is_error_end(i) {
                continue;
            }
            if !fwd.contains(&i) {
                out.push(Violation::new(
                    "unreachable_element",
                    Subject::Element(i),
                    format!("`{}` is not reachable from the start event", e.key),
                ));
            } else if !back.contains(&i) {
                out.push(Violation::new(
                    "cannot_reach_end",
                    Subject::Element(i),
                    format!("`{}` cannot reach an end event", e.key),
                ));
            }
        }
    }
    out.extend(ambiguous_joins(g));
    out
}

/// Momotron `_check_mixed_joins`: for each gateway, the region reachable
/// from each outcome's targets; an element in some but not all regions
/// whose predecessor (other than the gateway) lies outside every region is
/// an ambiguous join, anchored at that flow.
fn ambiguous_joins(g: &ProcessGraph) -> Vec<Violation> {
    let mut out = Vec::new();
    let mut reported = BTreeSet::new();
    for (gid, ge) in g.elements.iter().enumerate() {
        if ge.kind != ElementKind::Gateway {
            continue;
        }
        let mut by_outcome: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for k in g.succs(gid) {
            let o = g.flows[k].outcome.as_ref().map(outcome_text);
            by_outcome
                .entry(o.unwrap_or_default())
                .or_default()
                .push(g.flows[k].to);
        }
        let regions: Vec<BTreeSet<usize>> = by_outcome.values().map(|t| g.reach(t, true)).collect();
        let union: BTreeSet<usize> = regions.iter().flatten().copied().collect();
        for &nid in &union {
            if regions.iter().all(|r| r.contains(&nid)) {
                continue;
            }
            for k in g.preds(nid) {
                let src = g.flows[k].from;
                if src == gid || union.contains(&src) || !reported.insert(k) {
                    continue;
                }
                out.push(Violation::new(
                    "ambiguous_join",
                    Subject::Flow(k),
                    format!(
                        "`{}` is conditional on exclusive-gateway `{}` but flow `{}` joins it from `{}`, outside the gateway's branches",
                        g.elements[nid].key, ge.key, g.flows[k].key, g.elements[src].key
                    ),
                ));
            }
        }
    }
    out
}

fn invalid(span: Span, rule: &str, message: impl Into<String>) -> Diagnostic {
    Diagnostic::at(Code::InvalidProcess, span, message).with_rule(rule)
}

/// C12 profile validation of a resolved definition bound to the `process`
/// app: one `invalid_process` diagnostic (with `rule`, anchor and alias)
/// per violation, sorted (§D). Empty means valid.
pub fn validate_definition(cst: &Cst, def: &Definition) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for n in &def.nodes {
        if RUN_KINDS.contains(&n.kind.as_str()) {
            diags.push(
                invalid(
                    n.span,
                    "run_state_in_definition",
                    format!(
                        "`{}` declares run state (kind `{}`); runs, occurrences and attempts are written only by the `run` verb",
                        n.alias, n.kind
                    ),
                )
                .with_alias(n.alias.clone())
                .with_form(n.form.clone()),
            );
        }
    }
    for e in &def.edges {
        if RUN_EDGES.contains(&e.ty.as_str()) {
            diags.push(
                invalid(
                    e.span,
                    "run_state_in_definition",
                    format!(
                        "`{}` declares a run link (edge type `{}`); run links are written only by the `run` verb",
                        e.alias, e.ty
                    ),
                )
                .with_alias(e.alias.clone())
                .with_form(e.form.clone()),
            );
        }
    }
    // Group elements by their enclosing process scope.
    let processes: BTreeMap<&str, &crate::resolve::NodeDecl> = def
        .nodes
        .iter()
        .filter(|n| n.kind == PROCESS_KIND)
        .map(|n| (n.alias.as_str(), n))
        .collect();
    let mut graphs: BTreeMap<
        &str,
        (
            ProcessGraph,
            Vec<&crate::resolve::NodeDecl>,
            Vec<&crate::resolve::EdgeDecl>,
        ),
    > = processes
        .keys()
        .map(|p| {
            (
                *p,
                (
                    ProcessGraph {
                        process: p.to_string(),
                        ..ProcessGraph::default()
                    },
                    Vec::new(),
                    Vec::new(),
                ),
            )
        })
        .collect();
    let mut where_of: BTreeMap<&str, (&str, usize)> = BTreeMap::new();
    for n in &def.nodes {
        let Some(kind) = ElementKind::of(&n.kind) else {
            continue;
        };
        match n
            .scope
            .as_deref()
            .and_then(|s| graphs.get_mut(s).map(|g| (s, g)))
        {
            Some((s, (g, decls, _))) => {
                where_of.insert(n.alias.as_str(), (s, g.elements.len()));
                g.elements.push(Element {
                    key: n.alias.clone(),
                    kind,
                    props: n.props.clone(),
                });
                decls.push(n);
            }
            None => diags.push(
                invalid(
                    n.span,
                    "element_outside_process",
                    format!(
                        "`{}` ({}) is not declared inside a `(process ...)` scope",
                        n.alias, n.kind
                    ),
                )
                .with_alias(n.alias.clone())
                .with_form(n.form.clone()),
            ),
        }
    }
    for e in def.edges.iter().filter(|e| e.ty == FLOW_EDGE) {
        let (Some(&(ps, from)), Some(&(pt, to))) =
            (where_of.get(e.from.as_str()), where_of.get(e.to.as_str()))
        else {
            // An endpoint that is not an element of any process: the
            // edge type's from/to lists refuse it at apply (core), or the
            // element itself is already reported above.
            continue;
        };
        if ps != pt {
            diags.push(
                invalid(
                    e.span,
                    "cross_process_flow",
                    format!(
                        "flow `{}` connects `{}` (process `{ps}`) to `{}` (process `{pt}`)",
                        e.alias, e.from, e.to
                    ),
                )
                .with_alias(e.alias.clone())
                .with_form(e.form.clone()),
            );
            continue;
        }
        let (g, _, flows) = graphs.get_mut(ps).expect("grouped");
        g.flows.push(Flow {
            key: e.alias.clone(),
            from,
            to,
            outcome: e.props.get("outcome").cloned(),
        });
        flows.push(e);
    }
    for (p, (g, elements, flows)) in &graphs {
        let pnode = processes[p];
        for v in check(g) {
            let locate = |s: Subject| match s {
                Subject::Process => (pnode.span, &pnode.alias, &pnode.form),
                Subject::Element(i) => (elements[i].span, &elements[i].alias, &elements[i].form),
                Subject::ElementProp(i, key) => (
                    elements[i]
                        .prop_nodes
                        .get(key)
                        .map_or(elements[i].span, |id| cst.node(*id).span),
                    &elements[i].alias,
                    &elements[i].form,
                ),
                Subject::Flow(k) => (flows[k].span, &flows[k].alias, &flows[k].form),
                Subject::FlowProp(k, key) => (
                    flows[k]
                        .prop_nodes
                        .get(key)
                        .map_or(flows[k].span, |id| cst.node(*id).span),
                    &flows[k].alias,
                    &flows[k].form,
                ),
            };
            let mut at = locate(v.subject);
            let mut other = v.related.map(locate);
            // Anchor on the later declaration; the earlier one is related.
            if let Some(o) = other.as_mut()
                && o.0.byte_start > at.0.byte_start
            {
                std::mem::swap(&mut at, o);
            }
            let (span, alias, form) = at;
            let mut d = Diagnostic::at(v.code, span, v.message)
                .with_rule(v.rule)
                .with_alias(alias.clone())
                .with_form(form.clone());
            if let Some((ospan, oalias, _)) = other {
                d = d.with_related(ospan, format!("the other outflow `{oalias}`"));
            }
            diags.push(d);
        }
    }
    sort_diagnostics(&mut diags);
    diags
}
