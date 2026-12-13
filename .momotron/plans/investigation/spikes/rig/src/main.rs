//! Spike: one PIM handle exposed to a rig agent as a tool.
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use pim_node::facade::{OpenOpts, Pim};
use rig::prelude::*;
use rig::tool::{Tool, ToolContext};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Clone)]
struct PimIssue {
    pim: Arc<Mutex<Pim>>,
    actor: String,
}

#[derive(Deserialize)]
struct IssueArgs {
    /// create | ready | claim | unclaim | close | reopen
    command: String,
    #[serde(default)]
    args: BTreeMap<String, String>,
}

#[derive(Debug, thiserror::Error)]
#[error("[{code}] {message}")]
struct PimToolError { code: String, message: String }

impl Tool for PimIssue {
    const NAME: &'static str = "pim_issue";
    type Args = IssueArgs;
    type Output = Value;
    type Error = PimToolError;

    fn description(&self) -> String {
        "Durable task graph. `ready` lists tasks nothing blocks; `claim` takes one; `close` finishes it.".into()
    }
    fn parameters(&self) -> Value {
        json!({"type": "object",
               "properties": {
                 "command": {"type": "string", "enum": ["create", "ready", "claim", "unclaim", "close", "reopen"]},
                 "args": {"type": "object", "additionalProperties": {"type": "string"}}},
               "required": ["command"]})
    }
    async fn call(&self, _cx: &mut ToolContext, a: IssueArgs) -> Result<Value, PimToolError> {
        let (pim, actor) = (self.pim.clone(), self.actor.clone());
        // PIM is synchronous file I/O under a lock: keep it off the async workers.
        tokio::task::spawn_blocking(move || {
            let by = (a.command != "ready").then_some(actor.as_str());
            pim.lock().unwrap().run(&a.command, &a.args, by)
        })
        .await
        .map_err(|e| PimToolError { code: "join".into(), message: e.to_string() })?
        .map_err(|e| PimToolError { code: e.code().to_string(), message: e.to_string() })
    }
}

fn kv(p: &[(&str, &str)]) -> BTreeMap<String, String> {
    p.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

#[tokio::main]
async fn main() {
    let dir = tempfile::tempdir().unwrap();
    let mut pim = Pim::open(
        &format!("edn:{}", dir.path().join("store.edn").display()),
        Some("work"),
        OpenOpts { actor: Some("operator".into()), create: true, cwd: Some(dir.path().into()), ..Default::default() },
    ).unwrap();
    pim.init(dir.path().to_str().unwrap(), "issue", json!({})).unwrap();
    let tool = PimIssue { pim: Arc::new(Mutex::new(pim)), actor: "rig-agent".into() };

    // Drive the tool exactly as rig would, without a model.
    let mut cx = ToolContext::default();
    let call = |command: &str, args: BTreeMap<String, String>| IssueArgs { command: command.into(), args };
    let a = tool.call(&mut cx, call("create", kv(&[("title", "write the brief")]))).await.unwrap();
    let id = a["node"]["id"].as_str().unwrap().to_string();
    let ready = tool.call(&mut cx, call("ready", kv(&[]))).await.unwrap();
    println!("ready: {}", ready["ready"].as_array().unwrap().len());
    let c = tool.call(&mut cx, call("claim", kv(&[("id", &id)]))).await.unwrap();
    println!("claimed by {}", c["node"]["props"]["assignee"]);
    let e = tool.call(&mut cx, call("claim", kv(&[("id", "ffff")]))).await.unwrap_err();
    println!("typed error reaches the model as: {e}");
    tool.call(&mut cx, call("close", kv(&[("id", &id), ("reason", "done")]))).await.unwrap();

    // The same tool attached to an agent: type-checks against AgentBuilder.
    // (No model call is made here; the endpoint is a placeholder.)
    let client = rig::providers::openai::OpenAIConfig::new("unused")
        .with_base_url("http://127.0.0.1:9/v1")
        .client();
    let agent = AgentBuilder::new(client.chat("placeholder-model"))
        .preamble("You work a durable task graph. Call pim_issue.")
        .tool(tool.clone())
        .default_max_turns(20)
        .build();
    let _ = &agent;
    println!("agent built with pim_issue attached");
}
