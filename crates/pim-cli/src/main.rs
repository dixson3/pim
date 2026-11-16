//! `pim` command-line front end.

use clap::error::ErrorKind;
use clap::{CommandFactory, FromArgMatches, Parser, Subcommand};
use pim_app::envelope::Envelope;
use pim_app::{app, appcmd, builtins, dag, doccmd, formula, init, node, prime, ref_cmd, store};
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
    after_help = "Global options may appear anywhere. The store resolves --store -> .pim/pim.toml -> \
the enclosing git repository -> .pim/pim.db; the namespace --namespace -> .pim/pim.toml -> \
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
    /// Create the store, import and bind an app, set the default namespace.
    Init(init::InitArgs),
    /// Generic node verbs: create, show, update, close, reopen, rm, list.
    Node(node::NodeArgs),
    /// Edges between nodes: add, rm, list.
    Edge(dag::EdgeArgs),
    /// Labels on a node: add, rm.
    Label(dag::LabelArgs),
    /// Append a comment to a node.
    Comment(dag::CommentArgs),
    /// AppSpec documents in the store: import, export, list, show, bind, unbind.
    App(app::AppArgs),
    /// Namespaces: list, create, default.
    Namespace(app::NamespaceArgs),
    /// Context primer for agents: contract, global options, resolution order, verbs, store summary.
    Prime(prime::PrimeArgs),
    /// Formula (DAG template) commands: pour into the resolved namespace.
    Formula(formula::FormulaArgs),
    /// External references on a node: add, list, rm.
    Ref(ref_cmd::RefArgs),
    /// PIM EDN documents: validate, instantiate, show, ready, claim, close, reopen, set,
    /// update, edit, freeze, restore, app-compile, app-export, run-start, run-ready, run-show,
    /// run-claim, run-complete, run-fail, export, format.
    Doc(doccmd::DocArgs),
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
        Command::Prime(args) => {
            let (data, human) = prime::run(args, global, &cwd()?, VERSION)?;
            Ok(Outcome {
                note: None,
                human,
                envelope: Envelope::success(data),
            })
        }
        Command::Formula(args) => {
            let (data, human) = formula::run(args, global, &cwd()?)?;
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

fn emit(outcome: Outcome, json: bool) -> ExitCode {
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
    let generic = generic_verb_names();
    let mut tree = Cli::command();
    let mut app_cmds = Vec::new();
    let mut unresolved = None;
    if sub.as_ref().is_none_or(|s| !generic.contains(s)) {
        let cwd = std::env::current_dir().unwrap_or_default();
        match appcmd::resolve_commands(&global, &cwd) {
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
            Err(reason) => unresolved = Some(reason),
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
            let mut cx = pim_app::open(&global, &cwd, store::OpenMode::Existing)?;
            appcmd::run(cmd, &args, by.as_deref(), &mut cx)
        });
        return emit(outcome_of(result), wants_json);
    }

    let mut cli = match Cli::from_arg_matches(&matches) {
        Ok(cli) => cli,
        Err(err) => return clap_failure(err, wants_json),
    };
    cli.global.actor = appcli::env_actor();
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
