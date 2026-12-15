//! `pim` command-line front end: argument parsing, the JSON envelope, human
//! output, compress-on-close and the process exit. Every command executes
//! through pim-embed.

use clap::error::ErrorKind;
use clap::{CommandFactory, FromArgMatches, Parser, Subcommand};
use pim_embed::args::{self as a, GlobalArgs};
use pim_embed::front::{self, Envelope, Unresolved};
use pim_embed::owner::{OwnerCmd, OwnerCommand};
use pim_embed::{InitCommit, Pim};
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
    global: a::GlobalArgs,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Show pim version and schema version.
    Status,
    /// The versioned consumer contract: contract version, build identity, backends and
    /// capabilities (ADR 0020). --require-contract / --require fail when not offered.
    Capabilities(a::CapabilitiesArgs),
    /// Create the store, import and bind an app, set the default namespace.
    Init(a::InitArgs),
    /// Export or import a whole graph through a local EDN file DSN, or mount a
    /// definition into the store.
    #[command(subcommand)]
    Graph(GraphCommand),
    /// Generic node verbs: create, show, update, close, reopen, rm, list.
    Node(a::NodeArgs),
    /// Edges between nodes: add, rm, list.
    Edge(a::EdgeArgs),
    /// Labels on a node: add, rm.
    Label(a::LabelArgs),
    /// Append a comment to a node.
    Comment(a::CommentArgs),
    /// Apply a JSON array of write operations from stdin (or --file) as one atomic command.
    Batch(a::BatchArgs),
    /// AppSpec documents in the store: import, export, list, show, bind, unbind.
    App(a::AppArgs),
    /// Namespaces: list, create, default.
    Namespace(a::NamespaceArgs),
    /// Rewrite an edn: store file as its current state and remove its sidecar log
    /// (history is dropped). --log inline|sidecar also sets where later commands go.
    Compress(a::CompressArgs),
    /// Context primer for agents: contract, global options, resolution order, verbs, store summary.
    Prime(a::PrimeArgs),
    /// External references on a node: add, list, rm.
    Ref(a::RefArgs),
    /// PIM EDN documents: validate, instantiate, show, ready, claim, close, reopen, set,
    /// update, edit, freeze, restore, app-compile, app-export, run-start, run-ready, run-show,
    /// run-claim, run-complete, run-fail, export, format.
    Doc(a::DocArgs),
    /// Per-store LadybugDB owner lifecycle: init, start, status, stop, reconcile, locate,
    /// maintenance, serve (the owner process itself), client (diagnostics).
    #[command(subcommand)]
    Owner(OwnerCmd),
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
    Mount(a::MountArgs),
    /// List the mounted definitions: namespace, name and content digest.
    Mounts(a::MountsArgs),
}

/// Outcome of running a command: a JSON envelope plus its human rendering.
struct Outcome {
    envelope: Envelope,
    human: String,
    /// A line for stderr in human mode only (never in `--json`).
    note: Option<String>,
}

impl Outcome {
    /// A pim-embed result: its envelope (with the receipt of the command it
    /// committed) and human rendering.
    fn of(r: pim_core::Result<pim_embed::Outcome>) -> pim_core::Result<Outcome> {
        r.map(|o| Outcome {
            note: None,
            envelope: o.envelope(),
            human: o.human,
        })
    }
}

/// The handle one command runs on: the store the global options select.
/// A handle from `Pim::open_global` checks `--compress-on-close` but leaves
/// the compression to the CLI ([`compress_on_close`] in [`emit`]).
fn handle(global: &GlobalArgs) -> pim_core::Result<Pim> {
    Pim::open_global(global.clone(), &cwd()?, false)
}

/// `pim batch`: the operations from `--file` (relative to the working
/// directory) or standard input.
fn batch_ops(args: &a::BatchArgs) -> pim_core::Result<Vec<a::BatchOp>> {
    use std::io::Read;
    let text = match &args.file {
        Some(p) => std::fs::read_to_string(cwd()?.join(p))?,
        None => {
            let mut s = String::new();
            std::io::stdin().read_to_string(&mut s)?;
            s
        }
    };
    a::parse_ops(&text)
}

fn run(command: &Command, global: &GlobalArgs) -> pim_core::Result<Outcome> {
    match command {
        Command::Status => Outcome::of(Ok(pim_embed::status(VERSION))),
        Command::Capabilities(args) => Outcome::of(pim_embed::capabilities_run(args)),
        Command::Graph(command) => {
            let cwd = cwd()?;
            Outcome::of(match command {
                GraphCommand::Export { file_dsn } => {
                    pim_embed::graph_export(global, &cwd, file_dsn)
                }
                GraphCommand::Import {
                    file_dsn,
                    fork: false,
                } => pim_embed::graph_import(global, &cwd, file_dsn),
                GraphCommand::Import {
                    file_dsn,
                    fork: true,
                } => pim_embed::graph_fork(global, &cwd, file_dsn),
                GraphCommand::Mount(args) => handle(global)?.mount(args),
                GraphCommand::Mounts(args) => handle(global)?.mounts(args),
            })
        }
        // `--app` names the spec to import; `pim init` runs without a
        // transaction (InitCommit::Steps).
        Command::Init(args) => Outcome::of(handle(global)?.init_with(
            &cwd()?,
            global.app.as_deref(),
            args,
            InitCommit::Steps,
        )),
        Command::Node(args) => Outcome::of(handle(global)?.node(&args.command)),
        Command::Edge(args) => Outcome::of(handle(global)?.edge(&args.command)),
        Command::Label(args) => Outcome::of(handle(global)?.label(&args.command)),
        Command::Comment(args) => Outcome::of(handle(global)?.comment(args)),
        Command::Batch(args) => {
            let ops = batch_ops(args)?;
            Outcome::of(handle(global)?.batch_ops(&ops))
        }
        Command::App(args) => Outcome::of(handle(global)?.app(&args.command)),
        Command::Namespace(args) => Outcome::of(handle(global)?.namespaces(&args.command)),
        // No handle: with a path, `pim compress` does not resolve the store.
        Command::Compress(args) => Outcome::of(pim_embed::compress_run(args, global, &cwd()?)),
        Command::Prime(args) => Outcome::of(pim_embed::prime(args, global, &cwd()?, VERSION)),
        Command::Ref(args) => Outcome::of(handle(global)?.refs(&args.command)),
        Command::Owner(_) => Err(pim_core::Error::Internal(
            "owner commands are dispatched before run".into(),
        )),
        Command::Doc(args) => {
            let result = pim_embed::doc_run(args, global, &cwd()?);
            Ok(match result {
                Ok(out) => Outcome {
                    // `app-compile`: stdout is exactly the canonical TOML, so
                    // the hash line goes to stderr.
                    note: match &args.command {
                        a::DocCommand::AppCompile { .. } => out.data["app_hash"]
                            .as_str()
                            .map(|h| format!("# app_hash {h}")),
                        _ => None,
                    },
                    envelope: out.envelope(),
                    human: out.human,
                },
                // The shared document error mapping (section D).
                Err(err) => Outcome {
                    note: None,
                    human: err.to_string(),
                    envelope: front::doc_error_envelope(&err),
                },
            })
        }
    }
}

/// Names of the generic clap verbs (app commands may not shadow them).
/// Distinct from the registry of spec-enabled builtins.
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
static COMPRESS_ON_CLOSE: std::sync::OnceLock<GlobalArgs> = std::sync::OnceLock::new();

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
    let result = cwd().and_then(|cwd| front::compress_on_close(global, &cwd));
    if let Err(e) = result {
        eprintln!("warning: --compress-on-close: the store was not compressed: {e}");
    }
}

/// Print `outcome` and exit. Its envelope already carries the receipt of
/// the command this invocation committed on a journal-authority store.
fn emit(outcome: Outcome, json: bool) -> ExitCode {
    compress_on_close(outcome.envelope.is_ok());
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

fn failure(err: pim_core::Error) -> Outcome {
    Outcome {
        note: None,
        human: err.to_string(),
        envelope: front::error_envelope(&err),
    }
}

fn outcome_of(result: pim_core::Result<Outcome>) -> Outcome {
    result.unwrap_or_else(failure)
}

fn main() -> ExitCode {
    let raw: Vec<String> = std::env::args().collect();
    let wants_json = raw.iter().skip(1).any(|a| a == "--json");

    // App commands depend on the namespace binding, which depends on the
    // global options: pre-scan them (any position) and, unless the
    // subcommand is a built-in, resolve the bound spec first.
    let (mut global, sub, bad_lock_timeout) = appcli::prescan(&raw[1..]);
    // One lock-wait budget for every store call of this command:
    // `app_commands`, the command itself and `--compress-on-close` in
    // [`emit`]. The wait is `--lock-timeout-ms`, else the environment.
    let _budget = pim_embed::LockBudget::enter(None);
    global.actor = front::env_actor();
    global.owner = owner_command();
    global.gate_commands = pim_embed::GateCommandPolicy::Shell;
    if global.compress_on_close {
        let _ = COMPRESS_ON_CLOSE.set(global.clone());
    }
    let generic = generic_verb_names();
    let mut tree = Cli::command();
    let mut app_cmds = Vec::new();
    let mut unresolved: Option<Unresolved> = None;
    let here = std::env::current_dir().unwrap_or_default();
    // The handle an app command runs on; it keeps the resolved spec, so
    // the command opens the store once, in its row's mode.
    let mut session = None;
    if sub.as_ref().is_none_or(|s| !generic.contains(s)) {
        // The store is opened before clap validates: refuse an unparsable
        // wait here, before any lock is taken. A generic verb is left to clap.
        if let Some(raw) = &bad_lock_timeout {
            return clap_failure(appcli::lock_timeout_error(raw), wants_json);
        }
        let resolved = Pim::open_global(global.clone(), &here, false)
            .map_err(Unresolved::Store)
            .and_then(|mut p| {
                let spec = p.app_commands();
                session = Some(p);
                spec
            });
        match resolved {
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
            Err(u) => unresolved = Some(u),
        }
    }

    let matches = match tree.try_get_matches_from(&raw) {
        Ok(m) => m,
        Err(err) => {
            // An unknown verb: a refused store locator, a typed store
            // result (the store is not current, a command outcome is
            // unresolved), a retired generic verb naming the builtin an app
            // must enable, or why no app commands were available. Reported
            // as the `invalid_args` core error the bindings' `run` raises
            // for the same call, so the envelope message matches theirs.
            if err.kind() == ErrorKind::InvalidSubcommand
                && let Some(name) = &sub
            {
                return match front::unknown_command(&global, &here, name, unresolved) {
                    Some(answer) => emit(failure(answer), wants_json),
                    None => clap_failure(err, wants_json),
                };
            }
            return clap_failure(err, wants_json);
        }
    };

    if let Some((name, sub_m)) = matches.subcommand()
        && let Some(cmd) = app_cmds.iter().find(|c| c.name == name)
    {
        let (args, by) = appcli::flatten(cmd, sub_m);
        let result = match session.take() {
            Some(mut p) => Outcome::of(p.run(&cmd.name, &args, by.as_deref())),
            None => handle(&global)
                .and_then(|mut p| Outcome::of(p.run(&cmd.name, &args, by.as_deref()))),
        };
        return emit(outcome_of(result), wants_json);
    }

    let mut cli = match Cli::from_arg_matches(&matches) {
        Ok(cli) => cli,
        Err(err) => return clap_failure(err, wants_json),
    };
    cli.global.actor = front::env_actor();
    cli.global.owner = owner_command();
    cli.global.gate_commands = pim_embed::GateCommandPolicy::Shell;
    if let Command::Owner(cmd) = &cli.command {
        return owner(cmd, cli.json);
    }
    emit(outcome_of(run(&cli.command, &cli.global)), cli.json)
}

/// The owner executable `ladybug:PATH` stores auto-start: this very
/// executable (`pim owner serve`), never a PATH lookup. `None` when the
/// running executable cannot be located (a missing owner is then
/// `owner_unavailable`, never a fallback).
fn owner_command() -> Option<OwnerCommand> {
    let exe = std::env::current_exe().ok()?;
    OwnerCommand::new(exe, &["owner", "serve"]).ok()
}

/// `pim owner ...`: the per-store owner entrypoints. Auto-start launches
/// this very executable (`pim owner serve`), never a PATH lookup.
fn owner(cmd: &OwnerCmd, json: bool) -> ExitCode {
    let exe = std::env::current_exe()
        .map_err(|e| pim_core::Error::Internal(format!("cannot locate the pim executable: {e}")))
        .and_then(|exe| OwnerCommand::new(exe, &["owner", "serve"]).map_err(pim_core::Error::from));
    let owner_cmd = match exe {
        Ok(o) => o,
        Err(err) => return emit(failure(err), json),
    };
    let out = pim_embed::owner::owner(cmd, &owner_cmd);
    emit(
        Outcome {
            envelope: out.envelope,
            human: out.human,
            note: None,
        },
        json || out.always_json,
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

    /// The global `--lock-timeout-ms` and the flag of the `pim doc` write
    /// subcommands share the id `lock_timeout_ms` and the type `u64`: clap
    /// accepts the tree, does not propagate the global into those
    /// subcommands, and copies a value given at either level to both.
    #[test]
    fn one_lock_timeout_flag_serves_the_globals_and_pim_doc() {
        use clap::{CommandFactory, FromArgMatches};
        super::Cli::command().debug_assert();
        let parse = |line: &str| {
            let m = super::Cli::command()
                .try_get_matches_from(line.split_whitespace())
                .unwrap();
            let doc = m.subcommand_matches("doc").unwrap();
            let set = doc.subcommand_matches("set").unwrap();
            let cli = super::Cli::from_arg_matches(&m).unwrap();
            (
                cli.global.lock_timeout_ms,
                set.get_one::<u64>("lock_timeout_ms").copied(),
            )
        };
        assert_eq!(
            parse("pim --lock-timeout-ms 7 doc set f.edn a"),
            (Some(7), Some(7))
        );
        assert_eq!(
            parse("pim doc set f.edn a --lock-timeout-ms 7"),
            (Some(7), Some(7))
        );
        assert_eq!(parse("pim doc set f.edn a"), (None, None));
    }

    /// The generic-verb list app specs are validated against must equal
    /// the list derived from this clap tree.
    #[test]
    fn generic_verbs_match_clap() {
        let clap: BTreeSet<String> = super::generic_verb_names().into_iter().collect();
        let constant: BTreeSet<String> = pim_embed::args::GENERIC_VERBS
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(clap, constant);
        assert_eq!(
            super::generic_verb_names().len(),
            pim_embed::args::GENERIC_VERBS.len()
        );
    }
}
