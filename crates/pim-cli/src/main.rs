//! `pim` command-line front end.

mod app;
mod config;
mod dag;
mod envelope;
mod formula;
mod gate;
mod init;
mod node;
mod prime;
mod ready;
mod ref_cmd;
mod store;

use clap::error::ErrorKind;
use clap::{Parser, Subcommand};
use envelope::Envelope;
use pim_core::SCHEMA_VERSION;
use serde::Serialize;
use serde_json::Map;
use std::process::ExitCode;

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Parser)]
#[command(name = "pim", version, about = "pim: agent memory system")]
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
    /// Context primer for agents: envelope contract, commands, store summary.
    Prime(prime::PrimeArgs),
    /// Formula (DAG template) commands.
    Formula(formula::FormulaArgs),
    /// Gate commands (resolve, show).
    Gate(gate::GateArgs),
    /// List ready work, derived from an AppSpec.
    Ready(ready::ReadyArgs),
    /// External reference commands (add, list, rm).
    Ref(ref_cmd::RefArgs),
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
}

fn run(command: &Command, global: &store::GlobalArgs) -> pim_core::Result<Outcome> {
    match command {
        Command::Status => {
            let data = StatusData {
                version: VERSION,
                schema_version: SCHEMA_VERSION,
            };
            Ok(Outcome {
                human: format!("pim {VERSION} (schema_version {SCHEMA_VERSION})"),
                envelope: Envelope::success(data),
            })
        }
        Command::Init(args) => {
            let (data, human) = init::run(args, global, &cwd()?)?;
            Ok(Outcome {
                human,
                envelope: Envelope::success(data),
            })
        }
        Command::Node(args) => {
            let (data, human) = node::run(args, global, &cwd()?)?;
            Ok(Outcome {
                human,
                envelope: Envelope::success(data),
            })
        }
        Command::Edge(args) => {
            let (data, human) = dag::run_edge(args, global, &cwd()?)?;
            Ok(Outcome {
                human,
                envelope: Envelope::success(data),
            })
        }
        Command::Label(args) => {
            let (data, human) = dag::run_label(args, global, &cwd()?)?;
            Ok(Outcome {
                human,
                envelope: Envelope::success(data),
            })
        }
        Command::Comment(args) => {
            let (data, human) = dag::run_comment(args, global, &cwd()?)?;
            Ok(Outcome {
                human,
                envelope: Envelope::success(data),
            })
        }
        Command::App(args) => {
            let (data, human) = app::run(args, global, &cwd()?)?;
            Ok(Outcome {
                human,
                envelope: Envelope::success(data),
            })
        }
        Command::Namespace(args) => {
            let (data, human) = app::run_namespace(args, global, &cwd()?)?;
            Ok(Outcome {
                human,
                envelope: Envelope::success(data),
            })
        }
        Command::Prime(args) => {
            let (data, human) = prime::run(args, global, &cwd()?, VERSION)?;
            Ok(Outcome {
                human,
                envelope: Envelope::success(data),
            })
        }
        Command::Formula(args) => {
            let (data, human) = formula::run(args, global, &cwd()?)?;
            Ok(Outcome {
                human,
                envelope: Envelope::success(data),
            })
        }
        Command::Gate(args) => {
            let (data, human) = gate::run(args, global, &cwd()?)?;
            Ok(Outcome {
                human,
                envelope: Envelope::success(data),
            })
        }
        Command::Ready(args) => {
            let (data, human) = ready::run(args, global, &cwd()?)?;
            Ok(Outcome {
                human,
                envelope: Envelope::success(data),
            })
        }
        Command::Ref(args) => {
            let (data, human) = ref_cmd::run(args, global, &cwd()?)?;
            Ok(Outcome {
                human,
                envelope: Envelope::success(data),
            })
        }
    }
}

fn main() -> ExitCode {
    let raw: Vec<String> = std::env::args().collect();
    let cli = match Cli::try_parse_from(&raw) {
        Ok(cli) => cli,
        Err(err) => {
            // Help and version are not failures.
            if matches!(
                err.kind(),
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion
            ) {
                let _ = err.print();
                return ExitCode::SUCCESS;
            }
            let wants_json = raw.iter().skip(1).any(|a| a == "--json");
            let env = Envelope::error("invalid_args", err.to_string().trim(), Map::new());
            if wants_json {
                println!("{}", env.to_json());
            } else {
                let _ = err.print();
            }
            return exit(env.exit_code());
        }
    };

    let outcome = match run(&cli.command, &cli.global) {
        Ok(outcome) => outcome,
        Err(err) => Outcome {
            human: err.to_string(),
            envelope: Envelope::from_error(&err),
        },
    };
    if cli.json {
        println!("{}", outcome.envelope.to_json());
    } else if outcome.envelope.is_ok() {
        println!("{}", outcome.human);
    } else {
        let code = outcome.envelope.code().unwrap_or("internal_error");
        eprintln!("error[{code}]: {}", outcome.human);
    }
    exit(outcome.envelope.exit_code())
}

fn cwd() -> pim_core::Result<std::path::PathBuf> {
    Ok(std::env::current_dir()?)
}

fn exit(code: i32) -> ExitCode {
    ExitCode::from(u8::try_from(code).unwrap_or(1))
}
