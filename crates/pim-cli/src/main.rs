//! `pim` command-line front end.

use clap::error::ErrorKind;
use clap::{CommandFactory, FromArgMatches, Parser, Subcommand};
use pim_app::envelope::Envelope;
use pim_app::{app, appcmd, builtins, dag, doccmd, init, node, prime, ref_cmd, store};
use pim_core::SCHEMA_VERSION;
use serde::Serialize;
use serde_json::Map;
use std::process::ExitCode;

mod appcli;

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Parser)]
#[command(
    name = "pim",
    version,
    about = "pim: agent memory system",
    after_help = "Global options may appear anywhere. The store resolves --store -> .pim/pim.json -> \
edn:<git-common-dir>/pim/store.edn inside Git or edn:<cwd>/.pim/store.edn outside Git. \
An existing LadybugDB store at the sibling path named store takes precedence during discovery. \
The namespace resolves --namespace -> .pim/pim.json -> \
the store's default. A namespace bound to an app (pim init / pim app bind) validates writes \
and adds that app's verbs to this list. Run `pim prime` for the full primer."
)]
struct Cli {
    /// Emit machine-readable JSON envelopes instead of human-readable text.
    #[arg(long, global = true)]
    json: bool,

    #[command(flatten)]
    global: store::GlobalArgs,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Show pim version and schema version.
    Status,
    /// The versioned consumer contract: contract version, build identity, backends and
    /// capabilities (ADR 0020). --require-contract / --require fail when not offered.
    Capabilities(pim_app::capabilities::CapabilitiesArgs),
    /// Create the store, import and bind an app, set the default namespace.
    Init(init::InitArgs),
    /// Export or import a whole graph through a local EDN file DSN, or mount a
    /// definition into the store.
    #[command(subcommand)]
    Graph(GraphCommand),
    /// Generic node verbs: create, show, update, close, reopen, rm, list.
    Node(node::NodeArgs),
    /// Edges between nodes: add, rm, list.
    Edge(dag::EdgeArgs),
    /// Labels on a node: add, rm.
    Label(dag::LabelArgs),
    /// Append a comment to a node.
    Comment(dag::CommentArgs),
    /// Apply a JSON array of write operations from stdin (or --file) as one atomic command.
    Batch(pim_app::batch::BatchArgs),
    /// AppSpec documents in the store: import, export, list, show, bind, unbind.
    App(app::AppArgs),
    /// Namespaces: list, create, default.
    Namespace(app::NamespaceArgs),
    /// Rewrite an edn: store file as its current state and remove its sidecar log
    /// (history is dropped). --log inline|sidecar also sets where later commands go.
    Compress(pim_app::compress::CompressArgs),
    /// Context primer for agents: contract, global options, resolution order, verbs, store summary.
    Prime(prime::PrimeArgs),
    /// External references on a node: add, list, rm.
    Ref(ref_cmd::RefArgs),
    /// PIM EDN documents: validate, instantiate, show, ready, claim, close, reopen, set,
    /// update, edit, freeze, restore, app-compile, app-export, run-start, run-ready, run-show,
    /// run-claim, run-complete, run-fail, export, format.
    Doc(doccmd::DocArgs),
    /// Per-store LadybugDB owner lifecycle: init, start, status, stop, reconcile, locate,
    /// maintenance, serve (the owner process itself), client (diagnostics).
    #[command(subcommand)]
    Owner(pim_owner::cli::OwnerCmd),
}

#[derive(Debug, Subcommand)]
enum GraphCommand {
    /// Write the store's graph to a new EDN file.
    Export { file_dsn: String },
    /// Restore an EDN archive to a fresh edn: path, preserving its identity and
    /// command chain. Use --fork for a new identity with the same graph state.
    /// A Ladybug backup restores to ladybug: or imports its events into a new edn: identity.
    Import {
        file_dsn: String,
        /// Create a new store with a fresh physical identity (ADR 0020).
        #[arg(long)]
        fork: bool,
    },
    /// Load a :definition document into its namespace of the store under a mount name.
    /// Aliases become NAME#ALIAS and every mounted node records its content digest.
    /// Repeating a mount returns the existing one; a conflicting binding writes nothing.
    Mount(pim_app::mount::MountArgs),
    /// List the mounted definitions: namespace, name and content digest.
    Mounts(pim_app::mount::MountsArgs),
}

#[derive(Debug, Serialize)]
struct StatusData {
    version: &'static str,
    schema_version: u32,
}

/// Outcome of running a command: a JSON envelope plus its human rendering.
struct Outcome {
    envelope: Envelope,
    human: String,
    /// A line for stderr in human mode only (never in `--json`).
    note: Option<String>,
}

fn run(command: &Command, global: &store::GlobalArgs) -> pim_core::Result<Outcome> {
    match command {
        Command::Status => {
            let data = StatusData {
                version: VERSION,
                schema_version: SCHEMA_VERSION,
            };
            Ok(Outcome {
                note: None,
                human: format!("pim {VERSION} (schema_version {SCHEMA_VERSION})"),
                envelope: Envelope::success(data),
            })
        }
        Command::Capabilities(args) => {
            let (data, human) = pim_app::capabilities::run(args)?;
            Ok(Outcome {
                note: None,
                human,
                envelope: Envelope::success(data),
            })
        }
        Command::Graph(command) => {
            let cwd = cwd()?;
            let path = |file_dsn: &str| -> pim_core::Result<std::path::PathBuf> {
                let path = pim_document::parse_file_dsn(file_dsn)
                    .map_err(|e| pim_core::Error::InvalidArgs(e.to_string()))?;
                Ok(cwd.join(path))
            };
            let (data, human) = match command {
                GraphCommand::Export { file_dsn } => {
                    pim_app::graph::export(global, &cwd, &path(file_dsn)?)?
                }
                GraphCommand::Import {
                    file_dsn,
                    fork: false,
                } => pim_app::graph::import(global, &cwd, &path(file_dsn)?)?,
                GraphCommand::Import {
                    file_dsn,
                    fork: true,
                } => pim_app::graph::fork(global, &cwd, &path(file_dsn)?)?,
                GraphCommand::Mount(args) => pim_app::mount::run(args, global, &cwd)?,
                GraphCommand::Mounts(args) => pim_app::mount::run_list(args, global, &cwd)?,
            };
            Ok(Outcome {
                note: None,
                human,
                envelope: Envelope::success(data),
            })
        }
        Command::Init(args) => {
            let (data, human) = init::run(args, global, &cwd()?)?;
            Ok(Outcome {
                note: None,
                human,
                envelope: Envelope::success(data),
            })
        }
        Command::Node(args) => {
            let (data, human) = node::run(args, global, &cwd()?)?;
            Ok(Outcome {
                note: None,
                human,
                envelope: Envelope::success(data),
            })
        }
        Command::Edge(args) => {
            let (data, human) = dag::run_edge(args, global, &cwd()?)?;
            Ok(Outcome {
                note: None,
                human,
                envelope: Envelope::success(data),
            })
        }
        Command::Label(args) => {
            let (data, human) = dag::run_label(args, global, &cwd()?)?;
            Ok(Outcome {
                note: None,
                human,
                envelope: Envelope::success(data),
            })
        }
        Command::Comment(args) => {
            let (data, human) = dag::run_comment(args, global, &cwd()?)?;
            Ok(Outcome {
                note: None,
                human,
                envelope: Envelope::success(data),
            })
        }
        Command::Batch(args) => {
            let (data, human) = pim_app::batch::run(args, global, &cwd()?)?;
            Ok(Outcome {
                note: None,
                human,
                envelope: Envelope::success(data),
            })
        }
        Command::App(args) => {
            let (data, human) = app::run(args, global, &cwd()?)?;
            Ok(Outcome {
                note: None,
                human,
                envelope: Envelope::success(data),
            })
        }
        Command::Namespace(args) => {
            let (data, human) = app::run_namespace(args, global, &cwd()?)?;
            Ok(Outcome {
                note: None,
                human,
                envelope: Envelope::success(data),
            })
        }
        Command::Compress(args) => {
            let (data, human) = pim_app::compress::run(args, global, &cwd()?)?;
            Ok(Outcome {
                note: None,
                human,
                envelope: Envelope::success(data),
            })
        }
        Command::Prime(args) => {
            let (data, human) = prime::run(args, global, &cwd()?, VERSION)?;
            Ok(Outcome {
                note: None,
                human,
                envelope: Envelope::success(data),
            })
        }
        Command::Ref(args) => {
            let (data, human) = ref_cmd::run(args, global, &cwd()?)?;
            Ok(Outcome {
                note: None,
                human,
                envelope: Envelope::success(data),
            })
        }
        Command::Owner(_) => Err(pim_core::Error::Internal(
            "owner commands are dispatched before run".into(),
        )),
        Command::Doc(args) => {
            let result = doccmd::run(args, global, &cwd()?);
            Ok(match result {
                Ok((data, human)) => Outcome {
                    // `app-compile`: stdout is exactly the canonical TOML, so
                    // the hash line goes to stderr.
                    note: match &args.command {
                        doccmd::DocCommand::AppCompile { .. } => {
                            data["app_hash"].as_str().map(|h| format!("# app_hash {h}"))
                        }
                        _ => None,
                    },
                    human,
                    envelope: Envelope::success(data),
                },
                // The shared section D mapping (pim_app::document::surface).
                Err(err) => Outcome {
                    note: None,
                    human: err.to_string(),
                    envelope: pim_app::document::surface::error_envelope(&err),
                },
            })
        }
    }
}

/// Names of the generic clap verbs (app commands may not shadow them).
/// Distinct from [`builtins`], the registry of spec-enabled verbs.
fn generic_verb_names() -> Vec<String> {
    Cli::command()
        .get_subcommands()
        .flat_map(|c| {
            std::iter::once(c.get_name().to_string()).chain(c.get_all_aliases().map(str::to_string))
        })
        .chain(["help".to_string()])
        .collect()
}

fn clap_failure(err: clap::Error, wants_json: bool) -> ExitCode {
    // Help and version are not failures.
    if matches!(
        err.kind(),
        ErrorKind::DisplayHelp | ErrorKind::DisplayVersion
    ) {
        let _ = err.print();
        return ExitCode::SUCCESS;
    }
    let env = Envelope::error("invalid_args", err.to_string().trim(), Map::new());
    if wants_json {
        println!("{}", env.to_json());
    } else {
        let _ = err.print();
    }
    exit(env.exit_code())
}

/// The global options of an invocation given `--compress-on-close`, for
/// [`emit`]: every exit path of a command goes through it.
static COMPRESS_ON_CLOSE: std::sync::OnceLock<store::GlobalArgs> = std::sync::OnceLock::new();

/// `--compress-on-close`: compress the `edn:` store after a successful
/// command. Every store handle of the command is closed by now. A failure
/// is a warning on standard error; the command's result and exit status
/// stand.
fn compress_on_close(ok: bool) {
    let Some(global) = COMPRESS_ON_CLOSE.get() else {
        return;
    };
    if !ok {
        return;
    }
    let result = cwd().and_then(|cwd| pim_app::compress::on_close(global, &cwd));
    if let Err(e) = result {
        eprintln!("warning: --compress-on-close: the store was not compressed: {e}");
    }
}

fn emit(mut outcome: Outcome, json: bool) -> ExitCode {
    compress_on_close(outcome.envelope.is_ok());
    // The durable receipt of the command this invocation committed on a
    // journal-authority store (one command per process).
    outcome.envelope = outcome.envelope.with_receipt(pim_app::take_last_receipt());
    if json {
        println!("{}", outcome.envelope.to_json());
    } else if outcome.envelope.is_ok() {
        if let Some(note) = &outcome.note {
            eprintln!("{note}");
        }
        println!("{}", outcome.human);
    } else {
        let code = outcome.envelope.code().unwrap_or("internal_error");
        eprintln!("error[{code}]: {}", outcome.human);
    }
    exit(outcome.envelope.exit_code())
}

fn outcome_of(result: pim_core::Result<(serde_json::Value, String)>) -> Outcome {
    match result {
        Ok((data, human)) => Outcome {
            note: None,
            human,
            envelope: Envelope::success(data),
        },
        Err(err) => Outcome {
            note: None,
            human: err.to_string(),
            envelope: Envelope::from_error(&err),
        },
    }
}

fn main() -> ExitCode {
    let raw: Vec<String> = std::env::args().collect();
    let wants_json = raw.iter().skip(1).any(|a| a == "--json");

    // App commands depend on the namespace binding, which depends on the
    // global options: pre-scan them (any position) and, unless the
    // subcommand is a built-in, resolve the bound spec first.
    let (mut global, sub) = appcli::prescan(&raw[1..]);
    global.actor = appcli::env_actor();
    global.owner = owner_command();
    if global.compress_on_close {
        let _ = COMPRESS_ON_CLOSE.set(global.clone());
    }
    let generic = generic_verb_names();
    let mut tree = Cli::command();
    let mut app_cmds = Vec::new();
    let mut unresolved = None;
    let mut unresolved_typed = None;
    if sub.as_ref().is_none_or(|s| !generic.contains(s)) {
        let cwd = std::env::current_dir().unwrap_or_default();
        match appcmd::resolve_commands_typed(&global, &cwd) {
            Ok(spec) => {
                for c in spec.commands {
                    if generic.contains(&c.name) {
                        continue;
                    }
                    if let Some(cmd) = appcli::clap_command(&spec.app.name, &c) {
                        tree = tree.subcommand(cmd);
                        app_cmds.push(c);
                    }
                }
            }
            Err(u) => {
                unresolved = Some(u.reason());
                unresolved_typed = u.typed();
            }
        }
    }

    let matches = match tree.try_get_matches_from(&raw) {
        Ok(m) => m,
        Err(err) => {
            // An unknown verb: a retired generic verb names the builtin an
            // app must enable; outside a bound namespace, say why no app
            // commands were available. Reported as the `invalid_args` core
            // error pim-app raises for the same call (`run_command`), so
            // the envelope message matches the bindings'.
            if err.kind() == ErrorKind::InvalidSubcommand
                && let Some(name) = &sub
            {
                // Report a refused store locator before reporting an unknown verb.
                if let Some(refusal) = refused_store(&global) {
                    return emit(outcome_of(Err(refusal)), wants_json);
                }
                // The app's commands could not be read because the store is
                // not current or a command outcome is unresolved: report
                // that typed result, never an unknown verb.
                if let Some(typed) = unresolved_typed {
                    return emit(outcome_of(Err(typed)), wants_json);
                }
                let retired = builtins::retired_verb(name);
                let Some(message) = builtins::no_such_verb(name, retired, unresolved.as_deref())
                else {
                    return clap_failure(err, wants_json);
                };
                return emit(
                    outcome_of(Err(pim_core::Error::InvalidArgs(message))),
                    wants_json,
                );
            }
            return clap_failure(err, wants_json);
        }
    };

    if let Some((name, sub_m)) = matches.subcommand()
        && let Some(cmd) = app_cmds.iter().find(|c| c.name == name)
    {
        let (args, by) = appcli::flatten(cmd, sub_m);
        let result = cwd().and_then(|cwd| {
            let mut cx = pim_app::open(&global, &cwd, appcmd::open_mode(cmd, &args))?;
            appcmd::run(cmd, &args, by.as_deref(), &mut cx)
        });
        return emit(outcome_of(result), wants_json);
    }

    let mut cli = match Cli::from_arg_matches(&matches) {
        Ok(cli) => cli,
        Err(err) => return clap_failure(err, wants_json),
    };
    cli.global.actor = appcli::env_actor();
    cli.global.owner = owner_command();
    if let Command::Owner(cmd) = &cli.command {
        return owner(cmd, cli.json);
    }
    let outcome = match run(&cli.command, &cli.global) {
        Ok(outcome) => outcome,
        Err(err) => Outcome {
            note: None,
            human: err.to_string(),
            envelope: Envelope::from_error(&err),
        },
    };
    emit(outcome, cli.json)
}

/// The `unsupported` refusal of the store this invocation resolves to, if
/// resolution itself refuses it (nothing is opened or created).
fn refused_store(global: &store::GlobalArgs) -> Option<pim_core::Error> {
    let cwd = std::env::current_dir().ok()?;
    let refused = store::find_local_config(&cwd)
        .and_then(|local| store::resolve_uri(global, &cwd, local.as_ref()).map(|_| ()))
        .err()?;
    (refused.code() == "unsupported").then_some(refused)
}

/// The owner executable `ladybug:PATH` stores auto-start: this very
/// executable (`pim owner serve`), never a PATH lookup. `None` when the
/// running executable cannot be located (a missing owner is then
/// `owner_unavailable`, never a fallback).
fn owner_command() -> Option<pim_owner::client::OwnerCommand> {
    let exe = std::env::current_exe().ok()?;
    pim_owner::client::OwnerCommand::new(exe, &["owner", "serve"]).ok()
}

/// `pim owner ...`: the per-store owner entrypoints. Auto-start launches
/// this very executable (`pim owner serve`), never a PATH lookup.
fn owner(cmd: &pim_owner::cli::OwnerCmd, json: bool) -> ExitCode {
    let exe = std::env::current_exe()
        .map_err(|e| pim_core::Error::Internal(format!("cannot locate the pim executable: {e}")))
        .and_then(|exe| {
            pim_owner::client::OwnerCommand::new(exe, &["owner", "serve"])
                .map_err(pim_core::Error::from)
        });
    let owner_cmd = match exe {
        Ok(o) => o,
        Err(err) => return emit(outcome_of(Err(err)), json),
    };
    let out = pim_owner::cli::run(cmd, &owner_cmd);
    let ok = out.envelope["ok"] == serde_json::Value::Bool(true);
    let envelope = if ok {
        Envelope::success(out.envelope["data"].clone())
    } else {
        let code = out.envelope["error"]["code"]
            .as_str()
            .unwrap_or("internal_error");
        let message = out.envelope["error"]["message"]
            .as_str()
            .unwrap_or("")
            .to_string();
        let mut env = Envelope::error(code, message, Map::new());
        // `serve` keeps the owner protocol's exit codes (3 = already owned)
        // that auto-starting clients rely on.
        if matches!(cmd, pim_owner::cli::OwnerCmd::Serve(_))
            && let Envelope::Error { exit_code, .. } = &mut env
        {
            *exit_code = out.exit;
        }
        env
    };
    let human = if ok {
        serde_json::to_string_pretty(&out.envelope["data"]).unwrap_or_default()
    } else {
        out.envelope["error"]["message"]
            .as_str()
            .unwrap_or("")
            .to_string()
    };
    // `serve` always reports JSON (its parent may parse it).
    let json = json || matches!(cmd, pim_owner::cli::OwnerCmd::Serve(_));
    emit(
        Outcome {
            envelope,
            human,
            note: None,
        },
        json,
    )
}

fn cwd() -> pim_core::Result<std::path::PathBuf> {
    Ok(std::env::current_dir()?)
}

fn exit(code: i32) -> ExitCode {
    ExitCode::from(u8::try_from(code).unwrap_or(1))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    /// `pim_app` validates specs against a constant generic-verb list; it
    /// must equal the list derived from this clap tree.
    #[test]
    fn generic_verbs_match_clap() {
        let clap: BTreeSet<String> = super::generic_verb_names().into_iter().collect();
        let constant: BTreeSet<String> = super::builtins::GENERIC_VERBS
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(clap, constant);
        assert_eq!(
            super::generic_verb_names().len(),
            super::builtins::GENERIC_VERBS.len()
        );
    }
}
