//! Surface cells.
//!
//! * `cli` — the real `pim` executable (explicit path, never discovered),
//!   one fresh child process per command, an explicit scratch `--store`
//!   URI, a scrubbed environment and a scratch cwd. Semantics are asserted
//!   on the JSON envelopes of FRESH processes after the load (reopen), not
//!   on exit codes alone.
//! * `rust-facade` — the existing `pim-node` Rust facade tests, consumed as
//!   a captured cargo receipt and labelled `rust-facade`. This is NOT Node
//!   or Python runtime evidence, and the older `Facade` it partly covers is
//!   SQLite-only.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

use serde_json::{Value, json};

use crate::RunOptions;
use crate::adapter::SetupError;
use crate::fixture::CellSpec;
use crate::loader::{Corpus, sha256_hex};
use crate::result::CellRecord;
use crate::runner::{evaluate, finish};
use crate::scratch::Scratch;

/// One CLI load invocation.
struct Inv {
    id: &'static str,
    actor: &'static str,
    args: &'static [&'static str],
    /// Label for `data.node.id`.
    node: Option<&'static str>,
    /// Label for `data.node.edges_out[0].id` (the edge this command added).
    edge: Option<&'static str>,
    /// Label for `data.added.id` (the ref this command added).
    reference: Option<&'static str>,
}

const fn inv(id: &'static str, actor: &'static str, args: &'static [&'static str]) -> Inv {
    Inv {
        id,
        actor,
        args,
        node: None,
        edge: None,
        reference: None,
    }
}

/// A post-load query: name, argv, normalizer.
type Q = (&'static str, &'static [&'static str], &'static str);

struct Program {
    ns: &'static str,
    app: &'static str,
    load: &'static [Inv],
    reopen: &'static [Q],
}

const I1: Program = Program {
    ns: "work",
    app: "issue",
    load: &[
        Inv {
            node: Some("t1"),
            ..inv("create", "alice", &["create", "Ship record"])
        },
        inv("claim", "alice", &["claim", "$t1"]),
        inv(
            "comment",
            "alice",
            &["comment", "$t1", "evidence: logs attached"],
        ),
        Inv {
            reference: Some("r1"),
            ..inv(
                "ref",
                "alice",
                &[
                    "ref",
                    "add",
                    "$t1",
                    "--kind",
                    "url",
                    "--target",
                    "https://example.invalid/pr/1",
                    "--role",
                    "evidence",
                ],
            )
        },
        inv("close1", "alice", &["close", "$t1", "--reason", "shipped"]),
        inv("reopen", "bob", &["reopen", "$t1"]),
        inv(
            "close2",
            "bob",
            &["close", "$t1", "--reason", "shipped again"],
        ),
    ],
    reopen: &[
        ("app_list", &["app", "list"], "bindings"),
        ("show_t1", &["node", "show", "$t1"], "node"),
        ("ready", &["ready"], "ready"),
        (
            "invalid",
            &["node", "create", "--kind", "bogus", "--prop-str", "title=x"],
            "error",
        ),
        ("show_t1_after", &["node", "show", "$t1"], "node"),
        ("list_after", &["node", "list"], "nodes"),
    ],
};

const G1: Program = Program {
    ns: "rules",
    app: "guidance",
    load: &[
        Inv {
            node: Some("old"),
            ..inv(
                "old",
                "alice",
                &[
                    "remember",
                    "Use tabs",
                    "--scope",
                    "repo",
                    "--strength",
                    "should",
                ],
            )
        },
        Inv {
            node: Some("new"),
            edge: Some("sup"),
            ..inv(
                "new",
                "alice",
                &[
                    "remember",
                    "Use spaces",
                    "--scope",
                    "repo",
                    "--supersedes",
                    "$old",
                ],
            )
        },
    ],
    reopen: &[
        ("app_list", &["app", "list"], "bindings"),
        ("recall_repo", &["recall", "--scope", "repo"], "nodes"),
        ("show_old", &["node", "show", "$old"], "node"),
        ("show_new", &["node", "show", "$new"], "node"),
    ],
};

const P1: Program = Program {
    ns: "prov",
    app: "provenance",
    load: &[
        Inv {
            node: Some("src"),
            ..inv(
                "src",
                "alice",
                &[
                    "node",
                    "create",
                    "--kind",
                    "source",
                    "--prop-str",
                    "title=Paper",
                    "--label",
                    "source:paper",
                ],
            )
        },
        Inv {
            node: Some("c1"),
            edge: Some("cite"),
            ..inv(
                "c1",
                "alice",
                &["claim-fact", "Water boils at 100C", "--source", "$src"],
            )
        },
        Inv {
            node: Some("e1"),
            edge: Some("sup"),
            ..inv(
                "e1",
                "alice",
                &[
                    "support",
                    "$c1",
                    "measured at sea level",
                    "--evidence",
                    "measurement",
                ],
            )
        },
        Inv {
            node: Some("e2"),
            edge: Some("ref"),
            ..inv(
                "e2",
                "alice",
                &[
                    "refute",
                    "$c1",
                    "differs at altitude",
                    "--confidence",
                    "0.6",
                ],
            )
        },
    ],
    reopen: &[
        ("app_list", &["app", "list"], "bindings"),
        ("incoming", &["edge", "list", "$c1", "--incoming"], "edges"),
        ("show_c1", &["node", "show", "$c1"], "node"),
    ],
};

/// What a CLI cell's observation must contain, derived from the program
/// (trusted), never from the report (review round 2, H1).
pub struct CliShape {
    pub app: &'static str,
    pub load: Vec<&'static str>,
    pub reopen: Vec<&'static str>,
    pub nodes: Vec<&'static str>,
    pub edges: Vec<&'static str>,
    pub refs: Vec<&'static str>,
}

pub fn cli_shape(family: &str) -> Option<CliShape> {
    let p = program(family)?;
    let mut load = vec!["init"];
    load.extend(p.load.iter().map(|i| i.id));
    Some(CliShape {
        app: p.app,
        load,
        reopen: p.reopen.iter().map(|q| q.0).collect(),
        nodes: p.load.iter().filter_map(|i| i.node).collect(),
        edges: p.load.iter().filter_map(|i| i.edge).collect(),
        refs: p.load.iter().filter_map(|i| i.reference).collect(),
    })
}

fn program(family: &str) -> Option<&'static Program> {
    match family {
        "I1" => Some(&I1),
        "G1" => Some(&G1),
        "P1" => Some(&P1),
        _ => None,
    }
}

pub fn run(
    corpus: &Corpus,
    spec: &CellSpec,
    scratch: &Scratch,
    opts: &RunOptions,
    r: CellRecord,
) -> Result<CellRecord, SetupError> {
    match spec.surface.as_str() {
        "cli" => {
            let bin = opts
                .pim_bin
                .as_deref()
                .ok_or_else(|| SetupError("cli cell needs --pim-bin (the built pim executable); a missing binary is an infrastructure failure, not a skip".into()))?;
            if !bin.is_file() {
                return Err(SetupError(format!(
                    "pim binary {} does not exist",
                    bin.display()
                )));
            }
            let prog = program(&spec.family)
                .ok_or_else(|| SetupError(format!("no CLI program for {}", spec.family)))?;
            let obs = run_cli(prog, &spec.backend, bin, scratch)?;
            let a = evaluate(corpus, spec, &obs);
            let mut rec = finish(r, a, &obs);
            rec.identity_mode = "subprocess".into();
            rec.evidence["api"] = json!(format!(
                "real pim executable {} in fresh child processes with explicit --store",
                bin.display()
            ));
            rec.evidence["pim_bin_sha256"] = json!(sha256_hex(&std::fs::read(bin)?));
            Ok(rec)
        }
        "rust-facade" => {
            let path = opts.facade_receipt.as_deref().ok_or_else(|| {
                SetupError(
                    "rust-facade cell needs --facade-receipt (captured selector output)".into(),
                )
            })?;
            let obs = facade(path)?;
            let a = evaluate(corpus, spec, &obs);
            let mut rec = finish(r, a, &obs);
            rec.identity_mode = "none".into();
            rec.evidence["api"] = json!(
                "captured `cargo test --locked -p pim-node --test roundtrip --test verbs_roundtrip --test app_verbs` (rust-facade, not native runtime)"
            );
            Ok(rec)
        }
        s => Err(SetupError(format!("no surface adapter for {s}"))),
    }
}

fn cli(
    bin: &Path,
    cwd: &Path,
    home: &Path,
    actor: &str,
    args: &[String],
) -> Result<(i32, Value), SetupError> {
    let mut c = Command::new(bin);
    c.env_clear()
        .current_dir(cwd)
        .env("HOME", home)
        .env("PIM_ACTOR", actor)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .args(args);
    if let Some(p) = std::env::var_os("PATH") {
        c.env("PATH", p);
    }
    let out = c.output()?;
    let v: Value = serde_json::from_slice(&out.stdout).map_err(|e| {
        SetupError(format!(
            "pim {args:?}: stdout is not a JSON envelope ({e}): {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ))
    })?;
    Ok((out.status.code().unwrap_or(-1), v))
}

/// JSON type name; `null` and absent are distinct from empty containers.
pub fn type_name(v: Option<&Value>) -> &'static str {
    match v {
        None => "absent",
        Some(Value::Null) => "null",
        Some(Value::Bool(_)) => "boolean",
        Some(Value::Number(_)) => "number",
        Some(Value::String(_)) => "string",
        Some(Value::Array(_)) => "array",
        Some(Value::Object(_)) => "object",
    }
}

fn hex64(v: &Value) -> bool {
    v.as_str()
        .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Required fields of one payload element: `(field, accepted types)`, where
/// `"id"` means a 64-hex string.
fn element_schema(key: &str) -> Option<&'static [(&'static str, &'static [&'static str])]> {
    Some(match key {
        "node" => &[
            ("id", &["id"]),
            ("kind", &["string"]),
            ("status", &["string"]),
            ("ns", &["string"]),
        ],
        "ready" => &[
            ("id", &["id"]),
            ("kind", &["string"]),
            ("status", &["string"]),
            ("ready", &["boolean"]),
            ("blocked", &["boolean"]),
        ],
        "nodes" => &[
            ("id", &["id"]),
            ("kind", &["string"]),
            ("status", &["string"]),
            ("ns", &["string"]),
            ("tombstoned", &["boolean"]),
        ],
        "edges" => &[
            ("id", &["id"]),
            ("type", &["string"]),
            ("from", &["id"]),
            ("to", &["id"]),
        ],
        "namespaces" => &[
            ("namespace", &["string"]),
            ("ambiguous", &["boolean"]),
            ("app", &["string", "null"]),
            ("hash", &["string", "null"]),
            ("binding", &["string", "null"]),
        ],
        _ => return None,
    })
}

fn element_ok(schema: &[(&str, &[&str])], e: &Value) -> Result<(), String> {
    let m = e
        .as_object()
        .ok_or_else(|| format!("element is {}, not an object", type_name(Some(e))))?;
    for (f, types) in schema {
        let v = m.get(*f);
        let ok = types.iter().any(|t| match *t {
            "id" => v.is_some_and(hex64),
            t => type_name(v) == t,
        });
        if !ok {
            return Err(format!(
                "field {f} is {} (want {})",
                type_name(v),
                types.join("|")
            ));
        }
    }
    Ok(())
}

/// Per-element payload validation BEFORE normalization (round 3, H4): a
/// list payload is valid only if it is an array whose EVERY element carries
/// its required fields with the right types (`[{}]`, `[null]`, a missing,
/// null or malformed id, or a mixed valid+invalid array are all invalid);
/// an object payload must carry its required fields. A `count` member, when
/// present, must equal the list length.
pub fn validate_payload(key: &str, data: &Value) -> Option<Result<(), String>> {
    let schema = element_schema(key)?;
    let v = data.get(key)?;
    Some((|| {
        if key == "node" {
            // `node` is either a node object (mutation/show payloads) or the
            // 64-hex id of the queried node (`edge list`). Where an object is
            // required, the oracle additionally pins data_types.node.
            if hex64(v) {
                return Ok(());
            }
            return element_ok(schema, v);
        }
        let a = v
            .as_array()
            .ok_or_else(|| format!("{key} is {}, not an array", type_name(Some(v))))?;
        for (i, e) in a.iter().enumerate() {
            element_ok(schema, e).map_err(|x| format!("{key}[{i}]: {x}"))?;
        }
        if let Some(c) = data.get("count")
            && matches!(key, "nodes")
            && c.as_u64() != Some(a.len() as u64)
        {
            return Err(format!("count {c} != {} {key}", a.len()));
        }
        Ok(())
    })())
}

/// The envelope of one CLI invocation, recorded in full (review H4): status,
/// schema, the TYPE of every data member (before any normalization), and the
/// keys of an object `node` payload.
fn envelope(code: i32, v: &Value) -> Value {
    let keys: Vec<String> = v["data"]
        .as_object()
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default();
    let types: serde_json::Map<String, Value> = v["data"]
        .as_object()
        .map(|m| {
            m.iter()
                .map(|(k, x)| (k.clone(), json!(type_name(Some(x)))))
                .collect()
        })
        .unwrap_or_default();
    let node = v.pointer("/data/node");
    let mut valid = serde_json::Map::new();
    let mut errors = serde_json::Map::new();
    if let Some(m) = v["data"].as_object() {
        for k in m.keys() {
            if let Some(r) = validate_payload(k, &v["data"]) {
                valid.insert(k.clone(), json!(r.is_ok()));
                if let Err(e) = r {
                    errors.insert(k.clone(), json!(e));
                }
            }
        }
    }
    json!({
        "payload_valid": valid,
        "payload_errors": errors,
        "exit": code,
        "ok": v["ok"],
        "schema_version": v["schema_version"],
        "data_type": type_name(v.get("data")),
        "data_keys": keys,
        "data_types": types,
        "node_keys": node.and_then(Value::as_object).map(|m| m.keys().cloned().collect::<Vec<_>>()),
        "node_id_type": type_name(node.and_then(|n| n.get("id"))),
        "data_app": v["data"]["app"],
        "error_code": v["error"]["code"],
    })
}

fn run_cli(
    prog: &Program,
    backend: &str,
    bin: &Path,
    scratch: &Scratch,
) -> Result<Value, SetupError> {
    let dir = scratch.fresh_dir(&format!("cli-{}-{backend}", prog.app))?;
    let cwd = scratch.fresh_dir(&format!("cli-{}-{backend}-cwd", prog.app))?;
    let home = scratch.fresh_dir(&format!("cli-{}-{backend}-home", prog.app))?;
    let store = match backend {
        "sqlite" => dir.join("cli.db"),
        _ => dir.join("cli.git"),
    };
    scratch.owned(&store)?;
    let uri = format!("{backend}:{}", store.display());
    let global = |rest: Vec<String>| -> Vec<String> {
        let mut v = vec![
            "--json".to_string(),
            "--store".into(),
            uri.clone(),
            "--namespace".into(),
            prog.ns.to_string(),
        ];
        v.extend(rest);
        v
    };
    // Exact ids returned by the load processes (review H5).
    let mut nodes: BTreeMap<String, String> = BTreeMap::new();
    let mut edges: BTreeMap<String, String> = BTreeMap::new();
    let mut refs: BTreeMap<String, String> = BTreeMap::new();
    let subst =
        |args: &[&str], nodes: &BTreeMap<String, String>| -> Result<Vec<String>, SetupError> {
            args.iter()
                .map(|a| match a.strip_prefix('$') {
                    Some(l) => nodes
                        .get(l)
                        .cloned()
                        .ok_or_else(|| SetupError(format!("unresolved ${l}"))),
                    None => Ok(a.to_string()),
                })
                .collect()
        };
    let mut processes = 0;
    let mut load = serde_json::Map::new();
    let (code, v) = cli(
        bin,
        &cwd,
        &home,
        "alice",
        &global(vec!["init".into(), "--app".into(), prog.app.into()]),
    )?;
    processes += 1;
    let mut e = envelope(code, &v);
    e["hash"] = v["data"]["hash"].clone();
    load.insert("init".into(), e);
    for i in prog.load {
        let (code, v) = cli(bin, &cwd, &home, i.actor, &global(subst(i.args, &nodes)?))?;
        processes += 1;
        let d = &v["data"];
        let grab = |p: &str, what: &str| -> Result<String, SetupError> {
            d.pointer(p)
                .and_then(Value::as_str)
                .map(str::to_string)
                .ok_or_else(|| SetupError(format!("{}: no {what} at data{p} in {v}", i.id)))
        };
        if let Some(l) = i.node {
            nodes.insert(l.into(), grab("/node/id", "node id")?);
        }
        if let Some(l) = i.edge {
            edges.insert(l.into(), grab("/node/edges_out/0/id", "edge id")?);
        }
        if let Some(l) = i.reference {
            refs.insert(l.into(), grab("/added/id", "ref id")?);
        }
        load.insert(i.id.to_string(), envelope(code, &v));
    }
    let all: Vec<(&String, &String)> = nodes
        .iter()
        .chain(edges.iter())
        .chain(refs.iter())
        .collect();
    let name_of = |hex: &str| {
        all.iter()
            .find(|(_, v)| v.as_str() == hex)
            .map(|(k, _)| (*k).clone())
            .unwrap_or_else(|| format!("#{}", &hex[..hex.len().min(12)]))
    };
    let node = |n: &Value| {
        json!({
            "id": n["id"],
            "kind": n["kind"], "status": n["status"], "effective_status": n["effective_status"],
            "close_reason": n["close_reason"], "labels": n["labels"],
            "props": {"assignee": n["props"]["assignee"], "status": n["props"]["status"], "text": n["props"]["text"], "app": n["props"]["app"], "app_hash": n["props"]["app_hash"]},
            "comments": n["comments"].as_array().map(|a| a.iter().map(|c| json!({"body": c["body"], "by": c["by"]})).collect::<Vec<_>>()),
            "refs": n["refs"].as_array().map(|a| a.iter().map(|r| json!({"id": r["id"], "kind": r["kind"], "target": r["target"], "role": r["role"]})).collect::<Vec<_>>()),
            "edges_out": n["edges_out"].as_array().map(|a| a.iter().map(|e| json!({
                "id": e["id"], "type": e["type"], "to": name_of(e["to"].as_str().unwrap_or("")), "to_id": e["to"], "props": e["props"],
            })).collect::<Vec<_>>()),
        })
    };
    // Only a payload that passed per-element validation is normalized; an
    // invalid one becomes null — never [] and never a partial list (no
    // element is silently dropped).
    let ids = |data: &Value, key: &str| -> Value {
        if !matches!(validate_payload(key, data), Some(Ok(()))) {
            return Value::Null;
        }
        let mut v: Vec<String> = data[key]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| name_of(n["id"].as_str().unwrap()))
            .collect();
        v.sort();
        json!(v)
    };
    let valid = |data: &Value, key: &str| matches!(validate_payload(key, data), Some(Ok(())));
    let mut reopen = serde_json::Map::new();
    for (name, args, kind) in prog.reopen {
        let (code, v) = cli(bin, &cwd, &home, "alice", &global(subst(args, &nodes)?))?;
        processes += 1;
        let d = &v["data"];
        let norm = match *kind {
            "node" if valid(d, "node") => node(&d["node"]),
            "node" => Value::Null,
            "ready" => ids(d, "ready"),
            "nodes" => ids(d, "nodes"),
            "bindings" if !valid(d, "namespaces") => Value::Null,
            "bindings" => {
                json!({"namespaces": d["namespaces"].as_array().map(|a| a.iter().map(|n| json!({
                "namespace": n["namespace"], "app": n["app"], "hash": n["hash"], "ambiguous": n["ambiguous"],
            })).collect::<Vec<_>>())})
            }
            "edges" if !valid(d, "edges") => Value::Null,
            "edges" => {
                let mut v: Vec<Value> = d["edges"]
                    .as_array()
                    .map(|a| a.iter().map(|e| json!({
                        "id": e["id"], "type": e["type"], "from": name_of(e["from"].as_str().unwrap_or("")), "from_id": e["from"],
                        "to_id": e["to"], "confidence": e["props"]["confidence"],
                    })).collect())
                    .unwrap_or_default();
                v.sort_by_key(|e| e["type"].as_str().unwrap_or("").to_string());
                json!(v)
            }
            _ => Value::Null,
        };
        let mut e = envelope(code, &v);
        e["value"] = norm;
        reopen.insert(name.to_string(), e);
    }
    Ok(json!({
        "processes": processes,
        "store_backend": backend,
        "app": prog.app,
        "load": load,
        "reopen": reopen,
        "label_map": {"nodes": nodes, "edges": edges, "refs": refs},
    }))
}

/// Parse a captured cargo test receipt into per-test results.
fn facade(path: &Path) -> Result<Value, SetupError> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| SetupError(format!("facade receipt {}: {e}", path.display())))?;
    let mut tests = serde_json::Map::new();
    let mut targets = serde_json::Map::new();
    let mut current = String::new();
    let mut failed = 0usize;
    let mut exit = None;
    for line in text.lines() {
        if let Some(rest) = line.trim().strip_prefix("Running tests/") {
            current = rest.split(".rs").next().unwrap_or("").to_string();
        } else if let Some(rest) = line.strip_prefix("test ")
            && let Some((name, res)) = rest.rsplit_once(" ... ")
        {
            tests.insert(name.to_string(), json!(res.trim()));
        } else if let Some(rest) = line.strip_prefix("test result: ") {
            let num = |k: &str| {
                rest.split(';').find_map(|p| {
                    p.trim()
                        .strip_suffix(k)
                        .and_then(|n| n.trim().rsplit(' ').next()?.parse::<usize>().ok())
                })
            };
            let f = num("failed").unwrap_or(0);
            failed += f;
            targets.insert(
                current.clone(),
                json!({"passed": num("passed"), "failed": f}),
            );
        } else if let Some(code) = line.strip_prefix("EXIT_CODE=") {
            exit = code.trim().parse::<i32>().ok();
        }
    }
    Ok(json!({
        "receipt_sha256": sha256_hex(text.as_bytes()),
        "exit": exit,
        "targets": targets,
        "tests": tests,
        "failed_total": failed,
        "label": "rust-facade (not Node/Python runtime)",
    }))
}
