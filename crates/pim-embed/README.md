# pim-embed

`pim-embed` is the Rust library that the `pim` command line, the Node binding and the Python binding run through. A Rust program uses it to open a pim store and run the operations `pim` runs. Because the CLI itself runs through these functions, a call returns the `data` that `pim --json` prints for the same command; the tests in `crates/pim-cli/tests/embed_*.rs` compare the two.

A pim store holds a graph. Each record in it is a **node**, such as a task. An **edge** is a link with a defined meaning, such as one task depending on another. A **namespace** is a named section of the store. An **app** (for example the shipped `issue` app) is a set of rules and commands. Binding the `issue` app to a namespace adds the `create`, `ready`, `claim` and `close` commands for that namespace's tasks. An **actor** is the name pim records as the author of a change, such as `ann`.

Each operation in the [operation table](#operations) has one function in this crate. An operation's CLI command and binding method both call that function. It is the only place the crate calls the application layer (`pim-app`) for that operation. `Pim::call` is the one raw path outside this rule ([Building a front end](#building-a-front-end)).

## Quick start

This example runs as a doc test (`cargo test -p pim-embed --doc`). It opens a store kept in one EDN (extensible data notation) file, an `edn:` store, initialises the issue app, creates a task, reads the ready list, claims the task and closes it:

```rust
use pim_embed::{OpenOpts, Pim, coerce_args};
use serde_json::json;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let store = format!("edn:{}", dir.path().join("store.edn").display());
    let mut pim = Pim::open(
        &store,
        Some("work"),
        OpenOpts {
            actor: Some("ann".into()),
            cwd: Some(dir.path().to_path_buf()),
            create: true,
            ..OpenOpts::default()
        },
    )?;

    // `pim init --app issue`: import the app and bind namespace `work` to it.
    pim.init(dir.path().to_str().unwrap(), "issue", json!({}))?;

    // App commands take a map of strings.
    let created = pim.run("create", &coerce_args(json!({"title": "Write the guide"}))?, None)?;
    let id = created.data["node"]["id"].as_str().unwrap().to_string();

    let ready = pim.run("ready", &coerce_args(json!({}))?, None)?;
    assert_eq!(ready.data["ready"][0]["id"], id);

    let claimed = pim.run("claim", &coerce_args(json!({"id": id}))?, None)?;
    assert_eq!(claimed.data["node"]["props"]["status"], "in_progress");
    assert_eq!(claimed.data["node"]["props"]["assignee"], "ann");

    let closed = pim.run("close", &coerce_args(json!({"id": id, "reason": "done"}))?, None)?;
    assert_eq!(closed.data["node"]["status"], "closed");
    Ok(())
}
```

Each call returns the `data` that `pim --json` prints for the same command. The CLI equivalent is `pim --store edn:store.edn --namespace work create "Write the guide"`.

## Using the handle

### Threads and async hosts

`Pim` is `Send` but not `Sync`. You can move a handle to another thread, but two threads cannot share it without a lock. The example below opens a `ladybug-memory:` store, so it needs the `ladybug` feature ([Without the Ladybug engine](#without-the-ladybug-engine)).

Every call blocks while it does its I/O: file reads and writes for `edn:`, or requests to the store's owner process for `ladybug:` (see [Opening a `ladybug:` store](#opening-a-ladybug-store)). An async host keeps the handle behind a mutex and makes each call on a blocking thread. In tokio that is `spawn_blocking`.

```rust,ladybug
use std::sync::{Arc, Mutex};

use pim_embed::{OpenOpts, Pim};
use serde_json::json;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    fn assert_send<T: Send>() {}
    assert_send::<Pim>();

    let pim = Arc::new(Mutex::new(Pim::open("ladybug-memory:", Some("work"), OpenOpts::default())?));
    let worker = {
        let pim = Arc::clone(&pim);
        std::thread::spawn(move || {
            pim.lock().unwrap().verb("node_create", json!({"kind": "task"}))
        })
    };
    let made = worker.join().unwrap()?;
    assert_eq!(made.data["node"]["kind"], "task");
    Ok(())
}
```

Sharing a handle without the mutex does not compile:

```rust,compile_fail
fn assert_sync<T: Sync>() {}
assert_sync::<pim_embed::Pim>();
```

### Arguments: JSON objects and string maps

The functions a binding calls with JSON arguments take two shapes:

- Generic verbs, the operations every namespace has (`Pim::verb` with a name from `VERBS`, such as `node_create`), take a JSON object decoded into the CLI's argument struct. The keys are the CLI's long option names (`prop-str`, `to-namespace`) or the positional argument's name. Booleans are JSON booleans and numbers are JSON numbers.
- App commands (`Pim::run`) and builtins take a map of strings. A builtin is a command pim provides, such as `readiness` or `gate.show`, that an app enables in its command list (`Pim::builtin`). `coerce_args` turns a JSON object of strings and booleans into that map (`true` becomes `"true"`) and refuses other values.

The example opens a `ladybug-memory:` store, so it needs the `ladybug` feature.

```rust,ladybug
use pim_embed::{OpenOpts, Pim, coerce_args};
use serde_json::json;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut pim = Pim::open("ladybug-memory:", Some("work"), OpenOpts::default())?;
    pim.verb("node_create", json!({"kind": "task", "prop-str": ["title=a"]}))?;
    pim.verb("node_create", json!({"kind": "task", "prop-str": ["title=b"]}))?;

    // A generic verb: a JSON number for `limit`.
    let listed = pim.verb("node_list", json!({"limit": 1}))?;
    assert_eq!(listed.data["count"], 1);

    // An app command or builtin argument map: strings only.
    let args = coerce_args(json!({"title": "t", "explain": true}))?;
    assert_eq!(args["explain"], "true");
    assert_eq!(coerce_args(json!({"limit": 1})).unwrap_err().code(), "invalid_args");
    Ok(())
}
```

Issue #90 records the two shapes as an observation. No issue tracks unifying them.

Which commands take an actor argument (`by`) is a separate question, covered by issue #95.

### What a call returns, and which stores issue receipts

A call that runs a command returns an `Outcome`, which carries:

- `data`: what `pim --json` prints under `data`;
- `human`: what `pim` prints without `--json`;
- `receipt`: the receipt of the command the call committed, or `None`.

A **receipt** records a command committed to a store's **command journal**, the ordered record of every committed command. The receipt holds the status, journal id, command id and the journal head after the commit. In the CLI it is the `command` member of the **envelope**, the JSON object `pim --json` prints around `data`. `Outcome::envelope` builds that envelope.

Two stores issue receipts, and both need the `ladybug` feature. Both are journal-authority LadybugDB stores, in which the command journal is the authority and the graph is derived from it:

- `ladybug:` is a persistent store served by its owner process;
- `ladybug-memory:` is a store held in this process's memory.

An `edn:` store and `offline:` (read-only inspection of an exported capture of a store) commit without a receipt.

A read or a failed call returns no receipt. `Pim::last_command` reports the receipt of the handle's last call.

```rust,ladybug
use pim_embed::{OpenOpts, Pim};
use serde_json::json;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut memory = Pim::open("ladybug-memory:", Some("work"), OpenOpts::default())?;
    let made = memory.verb("node_create", json!({"kind": "task"}))?;
    let receipt = made.receipt.clone().expect("ladybug-memory: issues a receipt");
    assert_eq!(receipt["status"], "committed_applied");
    assert_eq!(memory.last_command(), Some(&receipt));
    assert!(!made.human.is_empty());
    assert!(made.envelope().to_json().contains("\"command\""));

    // A read commits nothing.
    assert_eq!(memory.verb("node_list", json!({}))?.receipt, None);

    let dir = tempfile::tempdir()?;
    let store = format!("edn:{}", dir.path().join("s.edn").display());
    let mut edn = Pim::open(&store, Some("work"), OpenOpts { create: true, ..OpenOpts::default() })?;
    assert_eq!(edn.verb("node_create", json!({"kind": "task"}))?.receipt, None);
    Ok(())
}
```

### Opening a `ladybug:` store

This section needs the `ladybug` feature. Without it, a `ladybug:` store is refused with `unsupported` and `OpenOpts::owner` does not exist.

A per-store **owner** process serves a persistent LadybugDB store (`ladybug:DIR`). When no owner is running, the handle starts one. It never searches `PATH`. Which executable it starts depends on who opens the store:

| Who opens the store | Owner it starts |
| :-- | :-- |
| The `pim` CLI | its own executable, as `pim owner serve` |
| The Node and Python packages | the bundled `pim-owner` next to the native library, which the handle checks against the bundle's manifest before starting it |
| Any other Rust program | the command you pass as `OpenOpts::owner`, used as given and not verified |

A Rust program has no bundled owner. Without `OpenOpts::owner` the open fails with `owner_unavailable`, before anything is created:

```rust,ladybug
use pim_embed::{OpenOpts, Pim};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let store = dir.path().join("store");
    let opts = OpenOpts { create: true, ..OpenOpts::default() };
    let err = match Pim::open(&format!("ladybug:{}", store.display()), Some("work"), opts) {
        Ok(_) => panic!("no owner was supplied"),
        Err(e) => e,
    };
    assert!(format!("{err}").contains("owner_unavailable"), "{err}");
    assert!(!store.exists());
    Ok(())
}
```

To open the store, pass an absolute path to an executable that serves the owner protocol, such as `pim owner serve` or `pim-owner serve`. The handle does not check a command you supply, so the executable must come from the same pim build as your program; the bundled owner is checked against its manifest, a supplied command is not.

Two tests run this path: `crates/pim-node/tests/owner_command.rs` with a test owner binary, and `crates/pim-cli/tests/embed_store_ops.rs` with `pim`:

```rust,no_run,ladybug
use pim_embed::owner::OwnerCommand;
use pim_embed::{OpenOpts, Pim};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let owner = OwnerCommand::new("/usr/local/bin/pim", &["owner", "serve"])?;
    let opts = OpenOpts { create: true, owner: Some(owner), ..OpenOpts::default() };
    let mut pim = Pim::open("ladybug:/var/lib/pim/store", Some("work"), opts)?;
    pim.verb("node_list", serde_json::json!({}))?;
    Ok(())
}
```

`OpenOpts::owner` and `OpenOpts::owner_dir` are Rust-only: the Node and Python option objects cannot set them.

### Gate commands

A gate can hold `command` conditions, which `gate.resolve` executes. Whoever opens a handle decides whether the handle executes them, through the `GateCommandPolicy` in the store locator (`StoreLocator::gate_commands`). The policy has three states:

| Policy | Who runs a gate command |
| :-- | :-- |
| `Refuse` (the default) | nobody: no process is spawned |
| `Shell` | `sh -c` (`cmd /C` on Windows), as the `pim` CLI does |
| `Runner` | the `CommandRunner` the embedder supplies |

`OpenOpts::gate_commands = true` selects `Shell`, and `OpenOpts::gate_runner` (Rust only) selects `Runner`. When both are set, the supplied runner is used. A supplied runner receives each command, and the `cwd` argument of `gate.resolve`, through `CommandRunner::run_in`. Its outcome resolves the condition exactly as the shell's would. The default applies to every handle that does not choose a policy: `Pim::open` with default options, `Pim::open_global` with a `GlobalArgs` that sets none, `Context::from_handle` and `Context::in_memory`, and the pim-app document `Instance` (`run_command`, `run_builtin`). Before this policy existed, each of these executed gate commands, so this is a behavior change for Rust callers as well as for the Node and Python handles. The CLI sets `Shell`, so `pim resolve` behaves as before.

On a refusing handle, `gate.resolve` behaves as follows:

- With `run`, the call fails with code `unsupported` when at least one command condition would run. It writes nothing, and the gate stays unchanged. `details.reason` is `gate_command_refused`, `details.gate` is the gate's id, `details.alias` is its alias or `null` when it has none, and `details.commands` lists each such condition as `{condition, command, cwd}`. `cwd` is the absolute path of the directory the command would have used. That is the `cwd` argument when given, joined to the process's working directory when it is relative, otherwise the process's working directory (`OpenOpts::cwd` does not apply to gate commands). When no command condition would run, the call proceeds as under any policy.
- Without `run`, when the call has nothing this actor can report by hand and a command condition is open, the call does not fail. It checks the gate instead, so a timer can still close it, and adds `commands_not_run` to the data, with the same entries. This also applies when the gate has another approver's pending condition or a timer that has not expired.

Unknown gates and conditions, a node that is not a gate, a resolved gate and a non-command `condition` are reported as before, ahead of any refusal. Reporting a condition by hand and `gate.show` do not depend on the policy. A document `Instance` builds its locator from the default and so refuses. No `pim doc` operation runs a gate command.

Handling a refusal. The error is a `pim_core::Error`. `gate_command_refusal` returns the gate and the commands it would have run, which is what an approval prompt shows:

```rust
use pim_embed::{OpenOpts, Pim, coerce_args};
use serde_json::{Value, json};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let store = format!("edn:{}", dir.path().join("work.edn").display());
    let marker = dir.path().join("built");
    let spec = json!({"composition": {"mode": "all"}, "conditions": [
        {"id": "build", "kind": "command", "command": format!("touch '{}'", marker.display())}]});
    let opts = OpenOpts { create: true, ..OpenOpts::default() };
    let mut pim = Pim::open(&store, Some("work"), opts)?;
    pim.init(dir.path().to_str().unwrap(), "issue", Value::Null)?;
    let node = pim.verb("node_create", json!({"kind": "gate", "prop": [format!("gate={spec}")], "prop-str": ["title=build"]}))?;
    let args = coerce_args(json!({"gate": node.data["node"]["id"], "run": true}))?;
    let err = pim.builtin("gate.resolve", &args).unwrap_err();
    assert_eq!(err.code(), "unsupported");
    let refusal = err.gate_command_refusal().expect("a gate-command refusal");
    for c in &refusal.commands {
        println!("approve {:?} in {} for condition {}?", c.command, c.cwd, c.condition);
    }
    assert_eq!(refusal.commands[0].condition, "build");
    assert!(!marker.exists());
    Ok(())
}
```

Opting in to the shell policy, as the CLI does:

```rust
use pim_embed::{OpenOpts, Pim, coerce_args};
use serde_json::{Value, json};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let store = format!("edn:{}", dir.path().join("work.edn").display());
    let marker = dir.path().join("built");
    let spec = json!({"composition": {"mode": "all"}, "conditions": [
        {"id": "build", "kind": "command", "command": format!("touch '{}'", marker.display())}]});
    let opts = OpenOpts { create: true, gate_commands: true, ..OpenOpts::default() };
    let mut pim = Pim::open(&store, Some("work"), opts)?;
    pim.init(dir.path().to_str().unwrap(), "issue", Value::Null)?;
    let node = pim.verb("node_create", json!({"kind": "gate", "prop": [format!("gate={spec}")], "prop-str": ["title=build"]}))?;
    let args = coerce_args(json!({"gate": node.data["node"]["id"], "run": true}))?;
    let out = pim.builtin("gate.resolve", &args)?;
    assert_eq!(out.data["closed_now"], true);
    assert!(marker.exists());
    Ok(())
}
```

Supplying a runner. It receives each command and the call's `cwd` argument through `run_in`, and its `CommandOutcome` decides the condition. This runner stands in for a sandbox or an approval step: it records the command and reports a pass without spawning anything:

```rust
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use pim_core::gate::CommandOutcome;
use pim_embed::{CommandRunner, GateRunner, OpenOpts, Pim, coerce_args};
use serde_json::{Value, json};

struct Sandbox(Arc<Mutex<Vec<(String, Option<PathBuf>)>>>);

impl CommandRunner for Sandbox {
    fn run(&self, command: &str) -> CommandOutcome {
        self.run_in(command, None)
    }

    fn run_in(&self, command: &str, cwd: Option<&Path>) -> CommandOutcome {
        self.0.lock().unwrap().push((command.to_string(), cwd.map(Path::to_path_buf)));
        CommandOutcome { exit_code: Some(0), stdout: String::new(), stderr: String::new() }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let store = format!("edn:{}", dir.path().join("work.edn").display());
    let marker = dir.path().join("built");
    let spec = json!({"composition": {"mode": "all"}, "conditions": [
        {"id": "build", "kind": "command", "command": format!("touch '{}'", marker.display())}]});
    let seen = Arc::new(Mutex::new(Vec::new()));
    let opts = OpenOpts {
        create: true,
        gate_runner: Some(GateRunner::new(Sandbox(seen.clone()))),
        ..OpenOpts::default()
    };
    let mut pim = Pim::open(&store, Some("work"), opts)?;
    pim.init(dir.path().to_str().unwrap(), "issue", Value::Null)?;
    let node = pim.verb("node_create", json!({"kind": "gate", "prop": [format!("gate={spec}")], "prop-str": ["title=build"]}))?;
    let args = coerce_args(json!({"gate": node.data["node"]["id"], "run": true}))?;
    let out = pim.builtin("gate.resolve", &args)?;
    assert_eq!(out.data["closed_now"], true);
    assert_eq!(seen.lock().unwrap()[0].0, format!("touch '{}'", marker.display()));
    assert!(!marker.exists());
    Ok(())
}
```

### EDN read sessions

`Pim::read_session` captures one view of an `edn:` store. A `ReadSession` answers a fixed set of read queries from that capture and never sees later writes. The queries are `node_show`, `node_list`, `ref_list`, `ref_show`, `graph_mounts`, `guard_show`, `readiness`, `rounds`, `invocations`, `run_ready` and `run_show`. `cursor` identifies the capture (store id, head and sequence):

```rust
use pim_embed::{OpenOpts, Pim};
use serde_json::json;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let store = format!("edn:{}", dir.path().join("s.edn").display());
    let mut pim = Pim::open(&store, Some("work"), OpenOpts { create: true, ..OpenOpts::default() })?;
    pim.verb("node_create", json!({"kind": "task"}))?;

    let session = pim.read_session()?;
    pim.verb("node_create", json!({"kind": "task"}))?;

    assert_eq!(session.execute("node_list", json!({}))?["count"], 1);
    assert_eq!(pim.verb("node_list", json!({}))?.data["count"], 2);
    assert_eq!(session.cursor()["seq"], 1);
    // Writes are not read queries.
    assert_eq!(session.execute("node_create", json!({"kind": "task"})).unwrap_err().code(), "invalid_args");
    Ok(())
}
```

A store other than `edn:` refuses `read_session` with `unsupported`.

### EDN lock waits

An `edn:` store is guarded by an advisory lock on `NAME.edn.lock`. A call waits for that lock when another process holds it. `OpenOpts::lock_timeout_ms` (whole milliseconds; `lock-timeout-ms` in `GlobalOpts`; `GlobalArgs::lock_timeout_ms`, the CLI's `--lock-timeout-ms`) sets the longest time one call waits. The wait in force comes from, in order: a value given for one call with `LockBudget`, the handle's `lock_timeout_ms`, the `PIM_EDN_LOCK_TIMEOUT_MS` environment variable, and 10 seconds. The environment variable is read at each call, and only when no option sets the wait, so an invalid value of it is `invalid_args` only then. 0 means one attempt per acquisition. On a store other than `edn:` the option is accepted and has no effect. The low-level `Facade` store keeps the environment variable as its only setting.

The wait is a budget for the whole call, not for each acquisition. A writing app command opens the store read-only to find its row and again for writing; both opens, and the compression of `compress_on_close`, share one wait. An acquisition that starts with nothing left makes one attempt. Two acquisitions are exceptions. The re-acquire after a gate command's child process may wait the full wait again, because the child's run time is not lock waiting. Compress-on-close gets what is left, at least one attempt, and its failure stays a warning. No test exercises either exception.

A wait that runs out is `db_busy` (exit code 5). Its message gives the milliseconds the call actually waited, and its details are `{"waited_ms": N, "lock_timeout_ms": M}`, where M is the wait in force. Other `db_busy` errors, such as a busy owner, have no such details. On `pim doc` the same CLI flag is the instance-file lock wait; that `db_busy` carries `document_code: lock_unavailable` and no `waited_ms` ([ADR 0021](../../docs/adr/0021-edn-file-stores.md#amendment-for-the-lock-wait-option-issue-74)).

`LockBudget::enter(bound)` returns a guard. While it lives, every pim-embed call on the same thread shares its budget, and `Some(ms)` replaces the handle's wait for those calls only. A front end uses it to place several calls under one budget, such as `Pim::app_commands`, `Pim::run` and `front::compress_on_close` for one CLI command. A binding uses it to bound one call. Scopes nest: an inner guard joins the outer one, and its bound is ignored. The guard is per thread and cannot be sent to another thread.

```rust
use pim_embed::{LockBudget, OpenOpts, Pim};
use serde_json::json;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let store = format!("edn:{}", dir.path().join("s.edn").display());
    let opts = OpenOpts { create: true, lock_timeout_ms: Some(5000), ..OpenOpts::default() };
    let mut pim = Pim::open(&store, Some("work"), opts)?;
    {
        // This call waits at most 50 ms in total; later calls wait up to 5000 ms.
        let _bound = LockBudget::enter(Some(50));
        pim.verb("node_create", json!({"kind": "task"}))?;
    }
    assert_eq!(pim.verb("node_list", json!({}))?.data["count"], 1);
    Ok(())
}
```

## Operations

Each row names the one function that the CLI command and the binding entry call. The binding entry is the pim-embed function a binding calls. It decodes the JSON arguments into the argument struct the CLI parses (`pim_embed::args`) and then calls the function in the middle column. Python's convenience methods (`node_create`, `graph_mount`, ...) call `verb`.

| CLI command | pim-embed function | Binding entry |
| :-- | :-- | :-- |
| `status` | `status(version)` | `status` with the binding's package version (Node and Python `status`) |
| `capabilities` | `capabilities_run` | `capabilities` (Node `capabilities`, Python `capabilities`) |
| `init` | `Pim::init_with` with `InitCommit::Steps` | `Pim::init`, which calls `Pim::init_with` with `InitCommit::OneCommand` (Node and Python `init`) |
| `graph export` | `graph_export` | `graph_export_value` (Node `graphExport`, Python `graph_export`) |
| `graph import` | `graph_import` | `graph_import_value` (Node `graphImport`, Python `graph_import`) |
| `graph import --fork` | `graph_fork` | `graph_fork_value` (Node `graphFork`, Python `graph_fork`) |
| `graph mount` | `Pim::mount` | `Pim::verb("graph_mount")` (Node `graphMount`, Python `graph_mount`) |
| `graph mounts` | `Pim::mounts` | `Pim::verb("graph_mounts")` (Node `graphMounts`, Python `graph_mounts`; read sessions) |
| `node create`, `show`, `update`, `close`, `reopen`, `rm`, `list` | `Pim::node` | `Pim::verb("node_*")` (Node `nodeCreate` ..., Python `node_create` ...; read sessions for show and list) |
| `node guard enable`, `seal`, `show` | `Pim::node` (`NodeCommand::Guard`) | `Pim::verb("guard_*")` (Node `guardEnable` ..., Python `guard_enable` ...; read sessions for show) |
| `edge add`, `rm`, `list` | `Pim::edge` | `Pim::verb("edge_*")` |
| `label add`, `rm` | `Pim::label` | `Pim::verb("label_*")` |
| `comment` | `Pim::comment` | `Pim::verb("comment")` |
| `batch` | `Pim::batch_ops` | `Pim::batch` (Node and Python `batch`) |
| `app bind`, `show` | `Pim::app` | `Pim::verb("app_bind")`, `Pim::verb("app_show")` |
| `app import`, `export`, `list`, `unbind` | `Pim::app` | `Pim::app_import`, `app_export`, `app_list`, `app_unbind` (Node `appImport` ..., Python `app_import` ...) |
| `namespace list` | `Pim::namespaces` | `Pim::verb("namespace_list")` |
| `namespace create`, `default` | `Pim::namespaces` | `Pim::namespace_create`, `namespace_default` (Node `namespaceCreate`, `namespaceDefault`, Python `namespace_create`, `namespace_default`) |
| `compress` | `compress_run(args, global, cwd)`. With a path it does not resolve the store. The arguments `redact-value` and `redact-values-file` replace named values with `REDACTION_MARKER`, which this crate re-exports. | `Pim::compress`, which calls `Pim::compress_with` with the handle's locator (Node and Python `compress`) |
| `prime` | `prime(args, global, cwd, version)` | `prime_value` with the binding's package version (Node and Python `prime`) |
| `ref add`, `list` | `Pim::refs` | `Pim::verb("ref_add")`, `Pim::verb("ref_list")` (read sessions for list) |
| `ref rm` | `Pim::refs` | `Pim::ref_rm` (Node `refRm`, Python `ref_rm`) |
| `doc ...` | `doc_run` | `doc`, `doc_value` (Node and Python `doc`) |
| `owner ...` | `owner::owner` | none |
| a bound app's commands (`create`, `ready`, `claim`, `close`, ...) | `Pim::run` | `coerce_args` + `Pim::run` (Node and Python `run`; read sessions for `rounds`, `invocations`, `run_ready`, `run_show`) |
| none: the CLI runs a builtin only as an app command row | `Pim::builtin` | `coerce_args` + `Pim::builtin` (Node and Python `builtin`; read sessions for `readiness`) |
| none: the CLI has no command | `Pim::store_identity` (reads through `pim_app::graph::store_identity`) | `Pim::store_identity` (Node `storeIdentity`, Python `store_identity`) |

The binding entries for `prime` and the graph functions decode the CLI's global options by flag name (`GlobalOpts`: `store`, `namespace`, `app`, `replica`, `raw`, `sidecar-log`, `compress-on-close`, `lock-timeout-ms`, `actor`, `cwd`) into a `GlobalArgs` with `global_args`. As in the CLI, `sidecar-log` changes only an import or fork into an `edn:` store, and the entries compress the selected `edn:` store after a successful call when `compress-on-close` is set. The typed functions `prime` and `graph_*` leave compression to their front end, as the CLI does. These entries keep the default gate-command policy, which refuses; none of them resolves a gate. When the options select a `ladybug:` store, `global_args` attaches the bundled, verified owner as `Pim::open` does, so both bindings start an owner where the CLI starts one. A build without the `ladybug` feature attaches none ([Without the Ladybug engine](#without-the-ladybug-engine)). `status` and `prime` report the version the caller passes; each binding passes its own package version, which is the workspace version today. The CLI creates a missing store for `app import`, `namespace create` and `namespace default`; a binding handle has already opened its store, so open it with `create` for a new one.

`Pim::store_identity` returns `{backend, store_id, journal_id, head, seq}` for the open store, with the field names of the read-session cursor, `last_command` and `graph export`. The value formats differ by backend:

- `edn:` and `offline:` over an EDN store file: `head` is the command chain's hash string and `seq` is the number of the last committed command, as in the cursor and the EDN export. `journal_id` is the chain's genesis head, which is derived from `store_id` but is a different value; the EDN export reports it as `journal_id`.
- `ladybug:`, `ladybug-memory:` and `offline:` over a Ladybug authority backup: `head` is `{sequence, id}`, as in the receipt and the Ladybug export, and `seq` equals `head.sequence`. An owner-served `ladybug:` store is read from its command journal on disk, which gives the journal head that the receipt and `graph export` report; the owner protocol has no request that returns the journal id.
- `offline:` over a directory, which `offline:` reads as a Ladybug store's command journal: every field but `backend` is null. A directory that is not a Ladybug store is refused.

It writes nothing, takes no lock beyond the read of that store and issues no receipt. Like every handle call, it clears `last_command`.

Left out of the table:

- `owner serve`, `client`, `maintenance`, `reconcile`, `manifest`, `backup` and `restore-backup` run through `owner::owner`, as the other owner subcommands do. `crates/pim-cli/tests/embed_graph_owner.rs` compares `init`, `start`, `status`, `stop`, `locate` and `identity` with the CLI but not these. The `pim_embed::owner` module documentation gives the reason for each.
- `ref_show` exists only in read sessions; the CLI has no `ref show`.
- Binding-only entries with no CLI command: `Pim::store_identity` (the row above), `bundle::native_identity` (Node `nativeIdentity`, Python `native_identity`), `result_digest` (Node `resultDigest`, Python `result_digest`) and the low-level `Facade` store (Node `PimStore`, Python `Store`, described below).

`init` is the one operation whose CLI and bindings commit differently. `pim init` runs without a transaction: each write is its own command, and no receipt is reported. The bindings' `init` runs as one command with one receipt. Issue #90 keeps both behaviors unchanged, so `Pim::init_with` takes the choice as `InitCommit`, and `crates/pim-embed/tests/init_commit.rs` pins each one.

## Building a front end

`pim_embed::front` has what the CLI does around a command. Its module documentation maps each CLI step to its function:

- `GlobalArgs`, the CLI's global options;
- `.pim/pim.json` discovery (`find_local_config`) and store resolution (`resolve_uri`, `refused_store`);
- the opt-in environment actor (`env_actor`), which the bindings never use;
- the bound app's commands before argument parsing (`app_commands`) and the unknown-verb answers (`unknown_command`);
- the envelopes (`Envelope`, `error_envelope`, `doc_error_envelope`);
- `--compress-on-close` (`compress_on_close`);
- one lock-wait budget across the calls of one command (`LockBudget`, see [EDN lock waits](#edn-lock-waits)).

A front end opens its handle with `Pim::open_global(global, cwd, create)`. `open_global` resolves the store immediately but does not open it. The first call opens it, in the mode that call needs. The CLI does the same: it opens a store once per command.

- **Open modes:** an `edn:` store is opened for each call. Reads take a shared file lock and writes take the exclusive lock. `init`, `app import`, `namespace create` and `namespace default` open in create mode, which creates a missing store. Other stores keep one context.
- **App commands:** `Pim::app_commands` keeps the bound app's definition on the handle, so the next app command opens an `edn:` store once.
- **Compress-on-close:** an `open_global` handle checks `--compress-on-close` but does not compress. The front end compresses, once per command. A `Pim::open` handle compresses after each successful call.

`Pim::call` is a raw path outside the one-function rule. It hands the open `pim_app::Context` to a closure, for tests that need a context the typed functions do not offer. The CLI does not use it.

## Without the Ladybug engine

The crate's `ladybug` feature, on by default, carries the LadybugDB engine and its owner process. The CLI and both bindings name it in their dependency on pim-embed. A Rust program can turn it off with `default-features = false`, which also turns off pim-app's feature of the same name; the build then contains neither the engine nor pim-owner nor gix.

Without the feature, the crate serves `edn:` stores and `offline:` inspection of EDN store files and EDN archives:

- `Pim`, `ReadSession`, the document API (`doc`, `doc_value`, `doc_run`), the `front` module, `capabilities`, `result_digest` and `Facade` compile and work on those stores.
- `Pim::open`, `Pim::open_global` and `Facade::open` parse `ladybug:PATH` and `ladybug-memory:` and refuse to open them with `unsupported`, naming the store and saying the build has no Ladybug engine. `open_global` resolves a store without opening it, so its refusal comes from the first call.
- Store discovery inside a Git repository is refused with `unsupported`; name the store with `--store edn:PATH` (`GlobalArgs::store`) or in `.pim/pim.json`.
- Frozen document instances (`doc` freeze, restore and each `--frozen` form) and graph interchange with a Ladybug backup are refused with `unsupported`.
- `Pim::store_identity` reports an `edn:` store, an `offline:` EDN store file and an `offline:` EDN archive. It refuses a `ladybug:` store, an `offline:` directory and any other `offline:` file with `unsupported`, because only the engine can read a Ladybug store or recognise a Ladybug authority backup.
- `global_args` attaches no owner. When `prime` or a graph entry selects a `ladybug:` store, pim-app refuses to open it with `unsupported`.
- The gate-command policy does not depend on the engine. A handle refuses gate commands unless its opener allows them, as in the full build.
- `capabilities` omits the `ladybug` and `ladybug-memory` backends and reports `build.features.ladybug` as `false`.
- These items are absent, because their types come from pim-owner or exist only to find and verify an owner: the `owner` module (the `owner ...` subcommands), the `bundle` module (`bundle::native_identity` among it), `front::OwnerCommand`, `OpenOpts::owner`, `OpenOpts::owner_dir` and `Facade::open_with`.

The examples above that open a Ladybug store are compiled only with the feature. The quick start, the gate-command examples and the read session example open `edn:` stores and run in both builds.

## The low-level store

`Facade` is the original low-level API, behind Node's `PimStore` and Python's `Store`. It applies raw mutations, reads nodes by id and answers simple queries. `Facade::open` takes `":memory:"` or the empty string for a LadybugDB memory store and a plain path for a `ladybug:` store directory; it also takes an explicit `edn:` or `offline:` URI. Without the `ladybug` feature only the explicit `edn:` and `offline:` URIs open: the other forms name LadybugDB stores and are `unsupported`. It bypasses the app layer, so nothing guards the app rules or the process run state (runs, occurrences, attempts and their links) written through it. Its JSON shapes:

- A **mutation** is `{"target"?: "<64 hex>", "by"?: "<actor>", "op": <Op>}`, where `<Op>` is pim-core's `"op"`-tagged `Op` JSON.
  - For `edge_add` and `ref_add` you may omit the derived `id` (and the edge's `from`); the store fills them in.
  - The store refuses any key other than `op`, `target` and `by`. `target` must parse as a node id, and `by` must be a string.
  - An absent key and JSON `null` mean the same thing: no target, the default actor.
  - A refusal is `invalid_args`. It names the key and the mutation's zero-based index in the batch.
- An **apply report** is `{"created": ["<hex>", ...], "iotas": n}`: the ids of the nodes the batch created and the number of change records (iotas) it wrote.
- A **node** is pim-core's `Node` JSON.
- A **query** is `{"kind"?, "status"?, "label"?, "ids"?: [..], "props"?: {..}, "limit"?}`.
  - Every key present must match. The result is an array of nodes in id order.
  - The store refuses any other key. `null` for a key means the key is absent.
  - `kind`, `status` and `label` are strings. `limit` is a non-negative whole number; a value too large for the store is clamped.
  - Each `props` entry must equal the stored property by JSON equality with no coercion: `1` does not match `"1"`. `null` matches a property that is unset or null.

## Not yet possible

- **A full-engine build outside this workspace needs the engine pin.** An `edn:`-only build works outside this workspace: depend on `pim-embed` with `default-features = false`. It needs no environment variables and no native engine, and the binary links no OpenSSL. `scripts/check-edn-only-consumer.sh` builds such a crate under the system temporary directory and runs the quick start in it. With the default features, the build compiles the LadybugDB engine. The workspace's `.cargo/config.toml` pins that engine, but Cargo applies it only to builds started inside this checkout. Add the same pin to an `[env]` table in your own project's `.cargo/config.toml`:

  ```toml
  [env]
  LBUG_VERSION = { value = "0.22.3", force = true }
  LBUG_LINUX_VARIANT = { value = "compat", force = true }
  ```

  `LBUG_LINUX_VARIANT` matters only on Linux x86_64. Without `LBUG_VERSION`, pim-ladybug's build script fails with an instruction that shows the `[env]` lines your target needs; on macOS arm64 that is the `LBUG_VERSION` line. That instruction does not stop the download: in the check run on macOS arm64, the build failed with the instruction, and the `lbug` build script had already downloaded the mutable `latest` engine when it appeared. Cargo does not order the two build scripts, so your build can differ. The `lbug` build script can fail first, for example when its download and its fallback source build both fail, and the build can then stop with `lbug`'s error before pim-ladybug's instruction appears. With the pin, the build links the pinned engine.
- **Installing from a registry.** The internal dependencies (`pim-core`, `pim-app`, `pim-document`, `pim-ladybug`, `pim-owner`) are path dependencies without versions, so `cargo publish -p pim-embed --dry-run` stops with `dependency pim-app does not specify a version`. Publication waits on versioned internal dependencies.

## License

MIT. Copyright (c) 2026 James Dixson (dixson3).
