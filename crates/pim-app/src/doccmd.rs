//! `pim doc`: PIM EDN documents from the command line (plan
//! edn-native-pim P3; contracts.md C5.2, C8, C10, §D).
//!
//! ```text
//! pim doc validate    FILE
//! pim doc instantiate DEFINITION OUT [--instance-id ID]
//! pim doc show        INSTANCE [ALIAS]
//! pim doc ready       INSTANCE
//! pim doc claim       INSTANCE ALIAS
//! pim doc close       INSTANCE ALIAS [--reason R]
//! pim doc reopen      INSTANCE ALIAS
//! pim doc set         INSTANCE ALIAS [--set K=EDN] [--set-str K=TEXT] [--unset K]
//!                                    [--add-label L] [--rm-label L]
//! pim doc update      INSTANCE DEFINITION
//! pim doc edit        DEFINITION ALIAS [--set K=EDN] [--set-str K=TEXT] [--unset K]
//!                                      [--expected-sha256 H]
//! pim doc export      INSTANCE [--definition] [--out FILE]
//! pim doc format      DEFINITION [--out FILE]
//! pim doc freeze      INSTANCE DB [--lock-timeout-ms N]
//! pim doc restore     INSTANCE DB
//! pim doc app-compile APP.edn
//! pim doc app-export  APP.toml [--out FILE]
//! pim doc run-start    INSTANCE PROCESS
//! pim doc run-ready    INSTANCE RUN
//! pim doc run-show     INSTANCE RUN
//! pim doc run-claim    INSTANCE OCCURRENCE
//! pim doc run-complete INSTANCE OCCURRENCE [--outputs JSON] [--result JSON] [--attempt ID]
//! pim doc run-fail     INSTANCE OCCURRENCE [--reason TEXT] [--attempt ID]
//! ```
//!
//! **Process runs** (P6, contracts.md C12): the `run-*` subcommands run the
//! `process` app's `process` builtin on an instance of a process
//! definition (PROCESS = process alias; RUN = run id or prefix;
//! OCCURRENCE = occurrence id or prefix, or `RUN:ELEMENT-ALIAS`).
//! `run-ready` is process activation; `ready` is AppSpec dependency
//! readiness, which the `process` app does not enable.
//!
//! **Canonical definition export** (contracts.md C8.6): `format` compiles
//! a `:definition` (any other role is `role_mismatch`) and prints its
//! canonical declarations ([`pim_document::format`]): stdout by default
//! (exactly the bytes), or a **new** file with `--out` (an existing path is
//! `destination_not_empty`; temp file then no-clobber link, no lock file).
//! The source is only read. Nothing else ever reformats a document.
//!
//! **App definitions** (P5, contracts.md C6.7 Option A): `app-compile`
//! compiles an EDN `:app-definition` to its canonical AppSpec TOML and
//! prints exactly the TOML bytes on stdout, the `# app_hash H` line on
//! stderr (JSON: `name`, `version`, `app_hash`, `source_sha256`,
//! `toml`); the app hash is blake2b-256 of that TOML. `app-export` prints
//! the canonical app-definition of an AppSpec TOML file
//! (`nonrepresentable_value` names any field with no EDN form).
//! `--app-file` accepts `.edn` / `.pim` app-definitions as well as TOML.
//!
//! **Frozen stores** (P4, contracts.md C7.5, C10.5, C11): `freeze` restores
//! an instance file (read under its lock, never written) verbatim into a
//! persistent LadybugDB store directory DB; `restore` does the same for any
//! instance document. Both run the full C11.3 check order; DB is a new
//! path (published without clobbering) or an existing valid store, and
//! `already_restored` is a success that writes nothing. With `--frozen`,
//! INSTANCE names a frozen store instead of an instance file for `show`,
//! `ready`, `claim`, `close`, `reopen`, `set`, `update`, `export` and
//! `run-*`; each runs under the store's exclusive owner-protocol lock
//! (`--lock-timeout-ms` is the wait; a store served by a live owner is
//! `lock_unavailable`) and a mutation imports its new events in one native
//! transaction. Frozen operations require an admitted LadybugDB store.
//!
//! Mutating instance commands take `--expected-frontier REV`
//! (`revision_conflict`) and `--lock-timeout-ms N` (`lock_unavailable`),
//! and `--by ACTOR` (default: the injected actor, else `cli`). The global
//! `--replica` injects the writer-session replica (default: a fresh
//! `pim-doc-<uuid-v4>`). `--app-file PATH` adds an app document's bytes to
//! the catalog (C6.2; an `.edn` / `.pim` file is an `:app-definition`); the
//! embedded shipped apps are always present.
//! `--store`, `--namespace`, `--app` and `--raw` do not apply.
//!
//! Errors use the shared §D mapping ([`crate::document::surface`]).
//! Nothing here launches a process: parse, instantiate and every operation
//! only read and write the named files (C3.8).

use std::path::{Path, PathBuf};
use std::time::Duration;

use clap::{Args, Subcommand};
use pim_core::Error;
use pim_document::{AppCatalog, EditOp};
use serde_json::{Value, json};

use crate::document::file::{self, Committed, FileOptions};
use crate::document::frozen::{self, FrozenOptions, RestoreReport};
use crate::document::{
    self, CompleteRequest, DocumentError, Instance, InstantiateOptions, ResumeOptions, SetRequest,
    Validated,
};
use crate::store::{self, GlobalArgs};

/// `pim doc` arguments.
#[derive(Debug, Args, Clone)]
pub struct DocArgs {
    #[command(subcommand)]
    pub command: DocCommand,
    /// Add an app document by path or local file DSN (repeatable).
    #[arg(long = "app-file", value_name = "PATH_OR_FILE_DSN", global = true)]
    pub app_files: Vec<PathBuf>,
    /// INSTANCE names a frozen store (see `freeze`), not an instance file.
    #[arg(long, global = true)]
    pub frozen: bool,
}

/// Options shared by mutating instance commands.
#[derive(Debug, Args, Clone, Default)]
pub struct WriteArgs {
    /// Acting actor (default: the injected actor, else `cli`).
    #[arg(long)]
    pub by: Option<String>,
    /// Refuse unless the file is at this revision (`revision_conflict`).
    #[arg(long, value_name = "REV")]
    pub expected_frontier: Option<String>,
    /// Lock wait in milliseconds before `lock_unavailable` (default 10000).
    #[arg(long, value_name = "MS")]
    pub lock_timeout_ms: Option<u64>,
}

/// Prop/label changes (`set`, `edit`).
#[derive(Debug, Args, Clone, Default)]
pub struct PropArgs {
    /// Set a prop: `key=VALUE`, VALUE in PIM EDN (`"text"`, `3`, `[1 2]`, `{:a 1}`, `nil`).
    #[arg(long = "set", value_name = "KEY=EDN")]
    pub sets: Vec<String>,
    /// Set a prop to a string: `key=TEXT`.
    #[arg(long = "set-str", value_name = "KEY=TEXT")]
    pub set_strs: Vec<String>,
    /// Unset a prop.
    #[arg(long = "unset", value_name = "KEY")]
    pub unsets: Vec<String>,
}

/// `pim doc` subcommands.
#[derive(Debug, Subcommand, Clone)]
pub enum DocCommand {
    /// Validate a document of any role (an instance gets every integrity and closure check).
    Validate {
        /// Document file (.edn / .pim).
        file: PathBuf,
    },
    /// Instantiate a definition into a new instance file (refused if OUT exists).
    Instantiate {
        /// Definition file.
        definition: PathBuf,
        /// New instance file.
        out: PathBuf,
        /// Instance id (default: a fresh uuid).
        #[arg(long)]
        instance_id: Option<String>,
        /// Acting actor.
        #[arg(long)]
        by: Option<String>,
    },
    /// Show an instance summary, or one node by alias.
    Show {
        /// Instance file.
        file: PathBuf,
        /// Node alias.
        alias: Option<String>,
    },
    /// Ready nodes, through the bound app's readiness builtin.
    Ready {
        /// Instance file.
        file: PathBuf,
    },
    /// Claim a node through the bound app's `claim` command.
    Claim {
        /// Instance file.
        file: PathBuf,
        /// Node alias.
        alias: String,
        #[command(flatten)]
        write: WriteArgs,
    },
    /// Complete (close) a node through the bound app's `close` command.
    Close {
        /// Instance file.
        file: PathBuf,
        /// Node alias.
        alias: String,
        /// Why it was closed.
        #[arg(long)]
        reason: Option<String>,
        #[command(flatten)]
        write: WriteArgs,
    },
    /// Reopen a node through the bound app's `reopen` command.
    Reopen {
        /// Instance file.
        file: PathBuf,
        /// Node alias.
        alias: String,
        #[command(flatten)]
        write: WriteArgs,
    },
    /// Set/unset props and add/remove labels on a node, as one atomic batch.
    Set {
        /// Instance file.
        file: PathBuf,
        /// Node alias.
        alias: String,
        #[command(flatten)]
        props: PropArgs,
        /// Add a label (repeatable).
        #[arg(long = "add-label")]
        add_labels: Vec<String>,
        /// Remove a label (repeatable).
        #[arg(long = "rm-label")]
        rm_labels: Vec<String>,
        #[command(flatten)]
        write: WriteArgs,
    },
    /// Apply a new revision of the instance's definition (additive, alias-keyed).
    Update {
        /// Instance file.
        file: PathBuf,
        /// The new definition revision.
        definition: PathBuf,
        #[command(flatten)]
        write: WriteArgs,
    },
    /// Edit a definition file in place, changing only the edited values' bytes.
    Edit {
        /// Definition file.
        file: PathBuf,
        /// Node alias.
        alias: String,
        #[command(flatten)]
        props: PropArgs,
        /// Refuse unless the file's sha256 is this (`stale_document`).
        #[arg(long, value_name = "SHA256")]
        expected_sha256: Option<String>,
        /// Lock wait in milliseconds before `lock_unavailable`.
        #[arg(long, value_name = "MS")]
        lock_timeout_ms: Option<u64>,
    },
    /// Freeze an instance file into a LadybugDB store (verbatim restore; the file is not changed).
    Freeze {
        /// Instance file.
        file: PathBuf,
        /// LadybugDB store directory: a new path, or an existing empty store.
        db: PathBuf,
        /// Instance-file lock wait in milliseconds before `lock_unavailable`.
        #[arg(long, value_name = "MS")]
        lock_timeout_ms: Option<u64>,
    },
    /// Restore an instance document into a LadybugDB store (C11 checks; destination states).
    Restore {
        /// Instance document.
        file: PathBuf,
        /// LadybugDB store directory: a new path, or an existing store.
        db: PathBuf,
    },
    /// Compile an EDN app-definition to canonical AppSpec TOML (prints the TOML and its hash).
    AppCompile {
        /// App-definition file (.edn / .pim).
        file: PathBuf,
    },
    /// Export an AppSpec TOML file as a canonical EDN app-definition.
    AppExport {
        /// AppSpec TOML file.
        file: PathBuf,
        /// Write to this new file instead of returning the text.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Start a process run (activation; not dependency readiness).
    RunStart {
        /// Instance file.
        file: PathBuf,
        /// Process alias (or node id).
        process: String,
        #[command(flatten)]
        write: WriteArgs,
    },
    /// A run's actionable occurrences (process activation).
    RunReady {
        /// Instance file.
        file: PathBuf,
        /// Run id (or unique prefix).
        run: String,
    },
    /// A run's occurrence states, attempts and selections.
    RunShow {
        /// Instance file.
        file: PathBuf,
        /// Run id (or unique prefix).
        run: String,
    },
    /// Claim an actionable occurrence: open a new attempt.
    RunClaim {
        /// Instance file.
        file: PathBuf,
        /// Occurrence id (or prefix), or RUN:ELEMENT-ALIAS.
        occurrence: String,
        #[command(flatten)]
        write: WriteArgs,
    },
    /// Complete the running attempt of an occurrence.
    RunComplete {
        /// Instance file.
        file: PathBuf,
        /// Occurrence id (or prefix), or RUN:ELEMENT-ALIAS.
        occurrence: String,
        /// The attempt's outputs, a JSON object (`route` drives a gateway).
        #[arg(long, value_name = "JSON")]
        outputs: Option<String>,
        /// The attempt's result, any JSON value.
        #[arg(long, value_name = "JSON")]
        result: Option<String>,
        /// The attempt (id or prefix): refuse unless it is running, or
        /// acknowledge an identical recorded result (ADR 0020).
        #[arg(long, value_name = "ID")]
        attempt: Option<String>,
        /// Refuse unless the submitted result has this digest.
        #[arg(long = "result-sha256", value_name = "SHA256")]
        result_sha256: Option<String>,
        #[command(flatten)]
        write: WriteArgs,
    },
    /// Fail the running attempt of an occurrence (retry within rework.max_cycles, else blocked).
    RunFail {
        /// Instance file.
        file: PathBuf,
        /// Occurrence id (or prefix), or RUN:ELEMENT-ALIAS.
        occurrence: String,
        /// Why the attempt failed.
        #[arg(long)]
        reason: Option<String>,
        /// The attempt (id or prefix): refuse unless it is running, or
        /// acknowledge an identical recorded result (ADR 0020).
        #[arg(long, value_name = "ID")]
        attempt: Option<String>,
        /// Refuse unless the submitted result has this digest.
        #[arg(long = "result-sha256", value_name = "SHA256")]
        result_sha256: Option<String>,
        #[command(flatten)]
        write: WriteArgs,
    },
    /// Export an instance: the canonical instance document, or a definition snapshot.
    Export {
        /// Instance file.
        file: PathBuf,
        /// Export a reusable `:definition` snapshot (no history, no ids).
        #[arg(long)]
        definition: bool,
        /// Write to this new file instead of returning the text.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Print a definition's canonical form (C8.6): stdout, or a new file with --out.
    Format {
        /// Definition file (.edn / .pim); never modified.
        file: PathBuf,
        /// Write to this new file (refused if it exists) instead of stdout.
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

impl DocArgs {
    /// Resolve DSNs only for document arguments. Frozen-store directories and
    /// `db` destinations belong to the store layer.
    fn resolve_file_dsns(&mut self, cwd: &Path) -> Result<(), Error> {
        let resolve = |path: &mut PathBuf| -> Result<(), Error> {
            if let Some(dsn) = path.to_str().filter(|s| s.starts_with("file:")) {
                let local = pim_document::parse_file_dsn(dsn)
                    .map_err(|e| Error::InvalidArgs(e.to_string()))?;
                *path = cwd.join(local);
            }
            Ok(())
        };
        for path in &mut self.app_files {
            resolve(path)?;
        }
        use DocCommand::*;
        match &mut self.command {
            Instantiate {
                definition, out, ..
            } => {
                resolve(definition)?;
                resolve(out)
            }
            Update {
                file, definition, ..
            } => {
                resolve(definition)?;
                if !self.frozen {
                    resolve(file)?;
                }
                Ok(())
            }
            Export { file, out, .. } | AppExport { file, out } | Format { file, out } => {
                if !self.frozen {
                    resolve(file)?;
                }
                if let Some(out) = out {
                    resolve(out)?;
                }
                Ok(())
            }
            Validate { file }
            | AppCompile { file }
            | Freeze { file, .. }
            | Restore { file, .. }
            | Show { file, .. }
            | Ready { file }
            | Claim { file, .. }
            | Close { file, .. }
            | Reopen { file, .. }
            | Set { file, .. }
            | Edit { file, .. }
            | RunStart { file, .. }
            | RunReady { file, .. }
            | RunShow { file, .. }
            | RunClaim { file, .. }
            | RunComplete { file, .. }
            | RunFail { file, .. } => {
                if !self.frozen {
                    resolve(file)?;
                }
                Ok(())
            }
        }
    }
}

fn catalog(args: &DocArgs) -> Result<AppCatalog, DocumentError> {
    let mut c = AppCatalog::embedded();
    for p in &args.app_files {
        let bytes = std::fs::read(p).map_err(Error::Io)?;
        document::appdef::add_app_file(&mut c, p, &bytes).map_err(|e| match e {
            DocumentError::Core(e) => Error::InvalidArgs(format!("{}: {e}", p.display())).into(),
            e => at(e, p),
        })?;
    }
    Ok(c)
}

fn read_def(p: &Path) -> Result<Vec<u8>, DocumentError> {
    match pim_document::read_document_path(p) {
        Ok(b) => Ok(b),
        Err(pim_document::envelope::PathError::Diagnostic(d)) => {
            Err(DocumentError::Diagnostics(vec![d]))
        }
        Err(pim_document::envelope::PathError::Io(e)) => Err(Error::Io(e).into()),
    }
}

fn parse_edn_value(raw: &str) -> Result<Value, DocumentError> {
    let cst = pim_document::parse_str(raw).map_err(|d| DocumentError::Diagnostics(vec![d]))?;
    match cst.roots() {
        [one] => Ok(pim_document::profile::value_to_json(&cst, *one)?),
        _ => Err(Error::InvalidArgs(format!("`{raw}` is not exactly one EDN value")).into()),
    }
}

fn split_kv<'a>(raw: &'a str, flag: &str) -> Result<(&'a str, &'a str), DocumentError> {
    raw.split_once('=')
        .filter(|(k, _)| !k.is_empty())
        .ok_or_else(|| Error::InvalidArgs(format!("{flag} expects KEY=VALUE, got {raw:?}")).into())
}

fn prop_sets(p: &PropArgs) -> Result<Vec<(String, Value)>, DocumentError> {
    let mut out = Vec::new();
    for raw in &p.sets {
        let (k, v) = split_kv(raw, "--set")?;
        out.push((k.to_string(), parse_edn_value(v)?));
    }
    for raw in &p.set_strs {
        let (k, v) = split_kv(raw, "--set-str")?;
        out.push((k.to_string(), Value::String(v.to_string())));
    }
    Ok(out)
}

fn file_opts(w: &WriteArgs) -> FileOptions {
    FileOptions {
        lock_timeout: w
            .lock_timeout_ms
            .map_or(file::DEFAULT_LOCK_TIMEOUT, Duration::from_millis),
        expected_frontier: w.expected_frontier.clone(),
        before_rename: None,
    }
}

fn actor(global: &GlobalArgs, by: Option<&str>) -> String {
    store::actor(by, global.actor.as_deref())
}

fn resume_opts(global: &GlobalArgs, by: Option<&str>, cwd: &Path) -> ResumeOptions {
    ResumeOptions {
        actor: actor(global, by),
        replica: global.replica.clone(),
        cwd: Some(cwd.to_path_buf()),
    }
}

fn committed(file: &Path, c: &Committed, result: Value) -> Value {
    json!({
        "file": file.display().to_string(),
        "frontier": c.frontier,
        "previous_frontier": c.previous_frontier,
        "written": c.written,
        "result": result,
    })
}

#[allow(clippy::too_many_arguments)]
fn mutate(
    file: &Path,
    frozen_store: bool,
    global: &GlobalArgs,
    cwd: &Path,
    w: &WriteArgs,
    verb: &str,
    f: impl FnOnce(&mut Instance) -> Result<Value, DocumentError>,
) -> Result<(Value, String), DocumentError> {
    let ropts = resume_opts(global, w.by.as_deref(), cwd);
    let (v, c) = if frozen_store {
        let fopts = FrozenOptions {
            busy_timeout: w
                .lock_timeout_ms
                .map_or(frozen::DEFAULT_BUSY_TIMEOUT, Duration::from_millis),
            expected_frontier: w.expected_frontier.clone(),
        };
        frozen::with_frozen(file, &ropts, &fopts, f)?
    } else {
        file::with_instance(file, &ropts, &file_opts(w), f)?
    };
    let human = format!(
        "{verb}: {} -> revision {}{}",
        file.display(),
        &c.frontier[..12],
        if c.written { "" } else { " (unchanged)" }
    );
    Ok((committed(file, &c, v), human))
}

/// Run one `pim doc` subcommand.
pub fn run(
    args: &DocArgs,
    global: &GlobalArgs,
    cwd: &Path,
) -> Result<(Value, String), DocumentError> {
    if global.store.is_some() || global.namespace.is_some() || global.app.is_some() || global.raw {
        return Err(Error::InvalidArgs(
            "`pim doc` works on document files: --store, --namespace, --app and --raw do not apply"
                .into(),
        )
        .into());
    }
    let mut resolved = args.clone();
    resolved.resolve_file_dsns(cwd)?;
    let args = &resolved;
    let read_opts = || resume_opts(global, None, cwd);
    let fz = args.frozen;
    let open = |f: &Path| {
        if fz {
            frozen::open_frozen(f, &read_opts())
        } else {
            file::open_instance(f, &read_opts())
        }
    };
    if fz
        && matches!(
            args.command,
            DocCommand::Validate { .. }
                | DocCommand::Instantiate { .. }
                | DocCommand::Edit { .. }
                | DocCommand::Freeze { .. }
                | DocCommand::Restore { .. }
                | DocCommand::AppCompile { .. }
                | DocCommand::AppExport { .. }
                | DocCommand::Format { .. }
        )
    {
        return Err(Error::InvalidArgs(
            "--frozen applies to show, ready, claim, close, reopen, set, update, export and run-*"
                .into(),
        )
        .into());
    }
    match &args.command {
        DocCommand::Validate { file } => {
            let bytes = read_def(file)?;
            let v = document::validate(&bytes, &catalog(args)?).map_err(|e| at(e, file))?;
            let (data, human) = match v {
                Validated::Definition {
                    namespace,
                    app,
                    semantic_sha256,
                } => (
                    json!({"valid": true, "role": "definition", "namespace": namespace,
                           "app": app, "semantic_sha256": semantic_sha256}),
                    format!("valid definition of `{namespace}` (app {app})"),
                ),
                Validated::Instance {
                    id,
                    namespace,
                    frontier,
                    events,
                } => (
                    json!({"valid": true, "role": "instance", "id": id, "namespace": namespace,
                           "frontier": frontier, "events": events}),
                    format!("valid instance {id} of `{namespace}` ({events} events)"),
                ),
                Validated::AppDefinition {
                    name,
                    version,
                    app_hash,
                    source_sha256,
                } => (
                    json!({"valid": true, "role": "app-definition", "app": name,
                           "version": version, "app_hash": app_hash,
                           "source_sha256": source_sha256}),
                    format!(
                        "valid app-definition of app `{name}` v{version} (app_hash {app_hash})"
                    ),
                ),
            };
            Ok((data, human))
        }
        DocCommand::AppCompile { file } => {
            let bytes = read_def(file)?;
            let c = document::appdef::compile_app(&bytes).map_err(|e| at(e, file))?;
            Ok((
                json!({"app": c.spec.app.name, "version": c.spec.app.version,
                       "app_hash": c.app_hash, "source_sha256": c.source_sha256,
                       "toml": c.toml}),
                // Human output is exactly the TOML bytes (the CLI's println
                // restores the final newline); the CLI prints the hash on
                // stderr.
                c.toml.strip_suffix('\n').unwrap_or(&c.toml).to_string(),
            ))
        }
        DocCommand::AppExport { file, out } => {
            let text = std::fs::read_to_string(file).map_err(Error::Io)?;
            let edn = document::appdef::export_app(&text).map_err(|e| at(e, file))?;
            match out {
                Some(o) => {
                    write_new(o, edn.as_bytes())?;
                    Ok((
                        json!({"role": "app-definition", "file": o.display().to_string()}),
                        format!("exported app-definition to {}", o.display()),
                    ))
                }
                None => Ok((json!({"role": "app-definition", "text": edn}), edn)),
            }
        }
        DocCommand::Format { file, out } => {
            let bytes = read_def(file)?;
            let canon = pim_document::format_definition(&bytes, &catalog(args)?)
                .map_err(|ds| at(DocumentError::Diagnostics(ds), file))?;
            let text = String::from_utf8(canon).map_err(|e| Error::Internal(e.to_string()))?;
            match out {
                Some(o) => {
                    pim_document::check_extension(o)
                        .map_err(|d| DocumentError::Diagnostics(vec![d]))?;
                    file::write_new_atomic(o, text.as_bytes())?;
                    Ok((
                        json!({"role": "definition", "file": o.display().to_string()}),
                        format!("formatted definition to {}", o.display()),
                    ))
                }
                // Human output is exactly the canonical bytes (the CLI's
                // println restores the final newline).
                None => {
                    let human = text.strip_suffix('\n').unwrap_or(&text).to_string();
                    Ok((json!({"role": "definition", "text": text}), human))
                }
            }
        }
        DocCommand::Instantiate {
            definition,
            out,
            instance_id,
            by,
        } => {
            let bytes = read_def(definition)?;
            let opts = InstantiateOptions {
                actor: actor(global, by.as_deref()),
                replica: global.replica.clone(),
                cwd: Some(cwd.to_path_buf()),
                instance_id: instance_id.clone(),
                source: definition
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(str::to_string),
            };
            let inst = file::instantiate_file(
                &bytes,
                &catalog(args)?,
                &opts,
                out,
                &FileOptions::default(),
            )
            .map_err(|e| at(e, definition))?;
            let s = inst.summary().0;
            let human = format!(
                "instantiated {} as {} ({} nodes)",
                inst.namespace(),
                out.display(),
                s["nodes"].as_array().map_or(0, Vec::len)
            );
            Ok((
                json!({"file": out.display().to_string(), "instance": s}),
                human,
            ))
        }
        DocCommand::Show { file, alias } => {
            let inst = open(file)?;
            match alias {
                Some(a) => {
                    let v = inst.show(a)?;
                    let human = format!("{a}: {}", v["node"]);
                    Ok((v, human))
                }
                None => {
                    let s = inst.summary().0;
                    let mut human = format!(
                        "instance {} of `{}` (app {}), revision {}",
                        s["instance_id"].as_str().unwrap_or_default(),
                        inst.namespace(),
                        inst.app().name,
                        &inst.frontier()[..12]
                    );
                    for n in s["nodes"].as_array().into_iter().flatten() {
                        human.push_str(&format!(
                            "\n  {} [{} {}] {}",
                            n["alias"]
                                .as_str()
                                .unwrap_or(n["id"].as_str().unwrap_or("")),
                            n["kind"].as_str().unwrap_or_default(),
                            n["status"].as_str().unwrap_or_default(),
                            n["title"].as_str().unwrap_or_default()
                        ));
                    }
                    Ok((s, human))
                }
            }
        }
        DocCommand::Ready { file } => {
            let mut inst = open(file)?;
            let ready = inst.ready_aliases()?;
            let human = if ready.is_empty() {
                "nothing ready".to_string()
            } else {
                ready.join("\n")
            };
            Ok((json!({"ready": ready, "frontier": inst.frontier()}), human))
        }
        DocCommand::Claim { file, alias, write } => {
            mutate(file, fz, global, cwd, write, "claimed", |i| {
                i.claim(alias, write.by.as_deref())
            })
        }
        DocCommand::Close {
            file,
            alias,
            reason,
            write,
        } => mutate(file, fz, global, cwd, write, "closed", |i| {
            i.close(alias, reason.as_deref(), write.by.as_deref())
        }),
        DocCommand::Reopen { file, alias, write } => {
            mutate(file, fz, global, cwd, write, "reopened", |i| {
                i.reopen(alias, write.by.as_deref())
            })
        }
        DocCommand::Set {
            file,
            alias,
            props,
            add_labels,
            rm_labels,
            write,
        } => {
            let req = SetRequest {
                sets: prop_sets(props)?,
                unsets: props.unsets.clone(),
                add_labels: add_labels.clone(),
                rm_labels: rm_labels.clone(),
            };
            mutate(file, fz, global, cwd, write, "updated", |i| {
                i.set(alias, &req, write.by.as_deref())
            })
        }
        DocCommand::Update {
            file,
            definition,
            write,
        } => {
            let bytes = read_def(definition)?;
            mutate(file, fz, global, cwd, write, "updated", |i| {
                let r = document::update(i, &bytes).map_err(|e| at(e, definition))?;
                Ok(json!({
                    "created": r.created.iter().map(|(a, id)| json!({"alias": a, "id": id.to_hex()})).collect::<Vec<_>>(),
                    "iotas": r.iotas,
                }))
            })
        }
        DocCommand::Edit {
            file,
            alias,
            props,
            expected_sha256,
            lock_timeout_ms,
        } => {
            let mut edits: Vec<EditOp> = prop_sets(props)?
                .into_iter()
                .map(|(key, value)| EditOp::SetProp {
                    alias: alias.clone(),
                    key,
                    value,
                })
                .collect();
            edits.extend(props.unsets.iter().map(|k| EditOp::UnsetProp {
                alias: alias.clone(),
                key: k.clone(),
            }));
            let fopts = FileOptions {
                lock_timeout: lock_timeout_ms
                    .map_or(file::DEFAULT_LOCK_TIMEOUT, Duration::from_millis),
                ..FileOptions::default()
            };
            let o = file::edit_file(
                file,
                expected_sha256.as_deref(),
                &catalog(args)?,
                &edits,
                &fopts,
            )?;
            let human = format!(
                "edited {} ({} change(s)); sha256 {}",
                file.display(),
                o.patches.len(),
                o.source_sha256
            );
            Ok((
                json!({
                    "file": file.display().to_string(),
                    "previous_sha256": o.previous_sha256,
                    "source_sha256": o.source_sha256,
                    "semantic_sha256": o.compiled.semantic_hash,
                    "patches": o.patches.iter().map(|(a, b)| json!([a, b])).collect::<Vec<_>>(),
                }),
                human,
            ))
        }
        DocCommand::Freeze {
            file,
            db,
            lock_timeout_ms,
        } => {
            let r = frozen::freeze_file(
                file,
                db,
                lock_timeout_ms.map_or(file::DEFAULT_LOCK_TIMEOUT, Duration::from_millis),
            )?;
            Ok(restored("froze", file, db, &r))
        }
        DocCommand::Restore { file, db } => {
            let bytes = read_def(file)?;
            let r = frozen::restore(&bytes, db).map_err(|e| at(e, file))?;
            Ok(restored("restored", file, db, &r))
        }
        DocCommand::RunStart {
            file,
            process,
            write,
        } => mutate(file, fz, global, cwd, write, "run started", |i| {
            i.run_start(process, write.by.as_deref())
        }),
        DocCommand::RunReady { file, run } => {
            let mut inst = open(file)?;
            let mut v = inst.run_ready(run)?;
            v["frontier"] = json!(inst.frontier());
            let human = run_human(&v);
            Ok((v, human))
        }
        DocCommand::RunShow { file, run } => {
            let mut inst = open(file)?;
            let mut v = inst.run_show(run)?;
            v["frontier"] = json!(inst.frontier());
            let mut human = format!(
                "run {} of {} ({})",
                v["run"].as_str().unwrap_or_default(),
                v["process_key"].as_str().unwrap_or_default(),
                v["status"].as_str().unwrap_or_default()
            );
            for o in v["occurrences"].as_array().into_iter().flatten() {
                human.push_str(&format!(
                    "\n  {} [{}] {}{}",
                    o["element"].as_str().unwrap_or_default(),
                    o["kind"].as_str().unwrap_or_default(),
                    o["status"].as_str().unwrap_or_default(),
                    o["selection"]
                        .as_str()
                        .map_or(String::new(), |s| format!(" -> {s}"))
                ));
            }
            Ok((v, human))
        }
        DocCommand::RunClaim {
            file,
            occurrence,
            write,
        } => mutate(file, fz, global, cwd, write, "run claimed", |i| {
            i.run_claim(occurrence, write.by.as_deref())
        }),
        DocCommand::RunComplete {
            file,
            occurrence,
            outputs,
            result,
            attempt,
            result_sha256,
            write,
        } => {
            let req = CompleteRequest {
                outputs: json_flag("outputs", outputs.as_deref())?,
                result: json_flag("result", result.as_deref())?,
                attempt: attempt.clone(),
                result_sha256: result_sha256.clone(),
            };
            mutate(file, fz, global, cwd, write, "run completed", |i| {
                i.run_complete(occurrence, &req, write.by.as_deref())
            })
        }
        DocCommand::RunFail {
            file,
            occurrence,
            reason,
            attempt,
            result_sha256,
            write,
        } => mutate(file, fz, global, cwd, write, "run failed", |i| {
            i.run_fail_identified(
                occurrence,
                reason.as_deref(),
                attempt.as_deref(),
                result_sha256.as_deref(),
                write.by.as_deref(),
            )
        }),
        DocCommand::Export {
            file,
            definition,
            out,
        } => {
            let inst = open(file)?;
            let bytes = if *definition {
                document::export_definition(&inst)?
            } else {
                document::export_instance(&inst)?
            };
            let text = String::from_utf8(bytes).map_err(|e| Error::Internal(e.to_string()))?;
            let role = if *definition {
                "definition"
            } else {
                "instance"
            };
            match out {
                Some(o) => {
                    let fopts = FileOptions::default();
                    let _lock = file::lock(o, fopts.lock_timeout)?;
                    if o.exists() {
                        return Err(DocumentError::Diagnostics(vec![
                            pim_document::Diagnostic::error(
                                pim_document::Code::DestinationNotEmpty,
                                None,
                                format!("{} already exists", o.display()),
                            ),
                        ]));
                    }
                    pim_document::check_extension(o)
                        .map_err(|d| DocumentError::Diagnostics(vec![d]))?;
                    file::write_atomic(o, text.as_bytes(), &fopts)?;
                    Ok((
                        json!({"role": role, "file": o.display().to_string()}),
                        format!("exported {role} to {}", o.display()),
                    ))
                }
                None => Ok((json!({"role": role, "text": text}), text)),
            }
        }
    }
}

/// Parse a `--outputs` / `--result` JSON flag.
fn json_flag(name: &str, raw: Option<&str>) -> Result<Option<Value>, DocumentError> {
    raw.map(|s| {
        serde_json::from_str(s)
            .map_err(|e| Error::InvalidArgs(format!("--{name} must be JSON: {e}")).into())
    })
    .transpose()
}

/// Human line for an actionable set.
fn run_human(v: &Value) -> String {
    let keys: Vec<&str> = v["actionable"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| a["element"].as_str())
        .collect();
    format!(
        "run {} ({}): actionable: {}",
        v["run"].as_str().unwrap_or_default(),
        v["status"].as_str().unwrap_or_default(),
        if keys.is_empty() {
            "none".to_string()
        } else {
            keys.join(", ")
        }
    )
}

/// Write a new document file (refused if it exists; `.edn` / `.pim` only).
fn write_new(o: &Path, bytes: &[u8]) -> Result<(), DocumentError> {
    let fopts = FileOptions::default();
    let _lock = file::lock(o, fopts.lock_timeout)?;
    if o.exists() {
        return Err(DocumentError::Diagnostics(vec![
            pim_document::Diagnostic::error(
                pim_document::Code::DestinationNotEmpty,
                None,
                format!("{} already exists", o.display()),
            ),
        ]));
    }
    pim_document::check_extension(o).map_err(|d| DocumentError::Diagnostics(vec![d]))?;
    file::write_atomic(o, bytes, &fopts)
}

fn restored(verb: &str, file: &Path, db: &Path, r: &RestoreReport) -> (Value, String) {
    let human = format!(
        "{verb} instance {} ({} events) into {}{}",
        r.instance_id,
        r.events,
        db.display(),
        if r.status == frozen::RestoreStatus::AlreadyRestored {
            " (already restored; unchanged)"
        } else {
            ""
        }
    );
    (
        json!({
            "status": r.status.as_str(),
            "file": file.display().to_string(),
            "store": db.display().to_string(),
            "instance_id": r.instance_id,
            "namespace": r.namespace,
            "events": r.events,
            "frontier": r.frontier,
        }),
        human,
    )
}

/// Attach the file name to diagnostics without one.
fn at(e: DocumentError, file: &Path) -> DocumentError {
    match e {
        DocumentError::Diagnostics(mut ds) => {
            for d in &mut ds {
                if d.file.is_none() {
                    d.file = Some(file.display().to_string());
                }
            }
            DocumentError::Diagnostics(ds)
        }
        other => other,
    }
}
