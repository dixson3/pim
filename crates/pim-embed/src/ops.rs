//! One typed entry per operation. Each operation has one pim-embed
//! function that takes the argument struct the CLI parses and returns an
//! [`Outcome`]; the JSON entries the bindings use ([`Pim::verb`],
//! [`Pim::init`], [`Pim::batch`], [`Pim::compress`], [`crate::doc`],
//! [`crate::capabilities`]) decode into that struct and call it. Below the
//! typed functions, each operation has one internal function holding its
//! only `pim-app` call site; the read-session queries go through the same
//! internal functions.
//!
//! Copyright (c) 2026 James Dixson (dixson3). MIT License.

use std::collections::BTreeMap;
use std::path::Path;

use pim_app::Context;
use pim_core::{Error, Result};
use serde_json::Value;

use crate::args::*;
use crate::verbs::{Outcome, Pim, VERBS};

// ---- the pim-app call sites (one per operation) ---------------------------

pub(crate) type Run = Result<(Value, String)>;

pub(crate) fn node_in(cmd: &NodeCommand, cx: &mut Context) -> Run {
    pim_app::node::run_in(cmd, cx)
}
pub(crate) fn edge_in(cmd: &EdgeCommand, cx: &mut Context) -> Run {
    pim_app::dag::run_edge_in(cmd, cx)
}
pub(crate) fn label_in(cmd: &LabelCommand, cx: &mut Context) -> Run {
    pim_app::dag::run_label_in(cmd, cx)
}
pub(crate) fn comment_in(args: &CommentArgs, cx: &mut Context) -> Run {
    pim_app::dag::run_comment_in(args, cx)
}
pub(crate) fn ref_in(cmd: &RefCommand, cx: &mut Context) -> Run {
    pim_app::ref_cmd::run_in(cmd, cx)
}
pub(crate) fn ref_show_in(args: &RefShowArgs, cx: &mut Context) -> Run {
    pim_app::ref_cmd::show_in(args, cx)
}
pub(crate) fn app_in(cmd: &AppCommand, cx: &mut Context) -> Run {
    pim_app::app::run_in(cmd, cx)
}
pub(crate) fn namespace_in(cmd: &NamespaceCommand, cx: &mut Context) -> Run {
    pim_app::app::run_namespace_in(cmd, cx)
}
pub(crate) fn mount_in(args: &MountArgs, cx: &mut Context) -> Run {
    pim_app::mount::run_in(args, cx)
}
pub(crate) fn mounts_in(args: &MountsArgs, cx: &mut Context) -> Run {
    pim_app::mount::run_list_in(args, cx)
}
fn init_in(
    cx: &mut Context,
    dir: &Path,
    spec: Option<pim_app::init::InitSpec>,
    args: &InitArgs,
    commit: InitCommit,
) -> Run {
    pim_app::init::run_on(cx, dir, spec, args, commit == InitCommit::OneCommand)
}
fn batch_in(ops: &[BatchOp], cx: &mut Context) -> Run {
    pim_app::batch::run_in(ops, cx)
}
pub(crate) fn app_command_in(
    cx: &mut Context,
    name: &str,
    args: &BTreeMap<String, String>,
    by: Option<&str>,
) -> Run {
    pim_app::appcmd::run_command(cx, name, args, by)
}
pub(crate) fn builtin_in(cx: &mut Context, id: &str, args: &BTreeMap<String, String>) -> Run {
    pim_app::builtins::run_builtin(cx, id, args)
}

// ---- open modes: the mode each `pim_app::*::run` opens with ----------------

fn node_mode(cmd: &NodeCommand) -> OpenMode {
    match cmd {
        NodeCommand::List(_) | NodeCommand::Show(_) => OpenMode::ReadOnly,
        NodeCommand::Guard(g) if matches!(g.command, GuardCommand::Show(_)) => OpenMode::ReadOnly,
        _ => OpenMode::Existing,
    }
}
fn edge_mode(cmd: &EdgeCommand) -> OpenMode {
    match cmd {
        EdgeCommand::List(_) => OpenMode::ReadOnly,
        _ => OpenMode::Existing,
    }
}
fn ref_mode(cmd: &RefCommand) -> OpenMode {
    match cmd {
        RefCommand::List(_) => OpenMode::ReadOnly,
        _ => OpenMode::Existing,
    }
}
/// The mode `pim app ...` opens its store with: `Create` for `import`
/// (the store is created when missing), read-only for `export`, `list`
/// and `show`, else existing. A front end opens the handle for `cmd` with
/// `create` when this is `Create` ([`Pim::open_global`]).
pub fn app_open_mode(cmd: &AppCommand) -> OpenMode {
    app_mode(cmd)
}

/// The mode `pim namespace ...` opens its store with: read-only for
/// `list`, `Create` for `create` and `default` (the store is created when
/// missing). See [`app_open_mode`].
pub fn namespace_open_mode(cmd: &NamespaceCommand) -> OpenMode {
    namespace_mode(cmd)
}

fn app_mode(cmd: &AppCommand) -> OpenMode {
    match cmd {
        AppCommand::Import(_) => OpenMode::Create,
        AppCommand::Export(_) | AppCommand::List | AppCommand::Show(_) => OpenMode::ReadOnly,
        _ => OpenMode::Existing,
    }
}
fn namespace_mode(cmd: &NamespaceCommand) -> OpenMode {
    match cmd {
        NamespaceCommand::List => OpenMode::ReadOnly,
        _ => OpenMode::Create,
    }
}

// ---- JSON decoding of the generic verbs -----------------------------------

/// A generic verb decoded into the argument struct the CLI parses.
pub(crate) enum Verb {
    Node(NodeCommand),
    Edge(EdgeCommand),
    Label(LabelCommand),
    Comment(CommentArgs),
    Ref(RefCommand),
    App(AppCommand),
    Namespace(NamespaceCommand),
    Mount(MountArgs),
    Mounts(MountsArgs),
}

fn guard(command: GuardCommand) -> NodeCommand {
    NodeCommand::Guard(GuardArgs { command })
}

/// Decode generic verb `name` (one of [`VERBS`]) from its JSON arguments.
pub(crate) fn decode_verb(name: &str, args: Value) -> Result<Verb> {
    use pim_app::from_value as v;
    Ok(match name {
        "node_create" => Verb::Node(NodeCommand::Create(v(args)?)),
        "node_show" => Verb::Node(NodeCommand::Show(v(args)?)),
        "node_update" => Verb::Node(NodeCommand::Update(v(args)?)),
        "node_close" => Verb::Node(NodeCommand::Close(v(args)?)),
        "node_reopen" => Verb::Node(NodeCommand::Reopen(v(args)?)),
        "node_rm" => Verb::Node(NodeCommand::Rm(v(args)?)),
        "node_list" => Verb::Node(NodeCommand::List(v(args)?)),
        "edge_add" => Verb::Edge(EdgeCommand::Add(v(args)?)),
        "edge_rm" => Verb::Edge(EdgeCommand::Rm(v(args)?)),
        "edge_list" => Verb::Edge(EdgeCommand::List(v(args)?)),
        "label_add" => Verb::Label(LabelCommand::Add(v(args)?)),
        "label_rm" => Verb::Label(LabelCommand::Rm(v(args)?)),
        "comment" => Verb::Comment(v(args)?),
        "ref_add" => Verb::Ref(RefCommand::Add(v(args)?)),
        "ref_list" => Verb::Ref(RefCommand::List(v(args)?)),
        "app_bind" => Verb::App(AppCommand::Bind(v::<BindArgs>(args)?)),
        "app_show" => Verb::App(AppCommand::Show(v::<AppShowArgs>(args)?)),
        "namespace_list" => {
            crate::verbs::no_args(args)?;
            Verb::Namespace(NamespaceCommand::List)
        }
        "graph_mount" => Verb::Mount(v(args)?),
        "graph_mounts" => Verb::Mounts(v(args)?),
        "guard_enable" => Verb::Node(guard(GuardCommand::Enable(v(args)?))),
        "guard_seal" => Verb::Node(guard(GuardCommand::Seal(v(args)?))),
        "guard_show" => Verb::Node(guard(GuardCommand::Show(v(args)?))),
        other => {
            return Err(Error::InvalidArgs(format!(
                "unknown verb {other:?} (verbs: {})",
                VERBS.join(", ")
            )));
        }
    })
}

impl Verb {
    /// Run on an open context (the read-session path).
    pub(crate) fn run_in(&self, cx: &mut Context) -> Run {
        match self {
            Verb::Node(c) => node_in(c, cx),
            Verb::Edge(c) => edge_in(c, cx),
            Verb::Label(c) => label_in(c, cx),
            Verb::Comment(a) => comment_in(a, cx),
            Verb::Ref(c) => ref_in(c, cx),
            Verb::App(c) => app_in(c, cx),
            Verb::Namespace(c) => namespace_in(c, cx),
            Verb::Mount(a) => mount_in(a, cx),
            Verb::Mounts(a) => mounts_in(a, cx),
        }
    }
}

// ---- typed entries ---------------------------------------------------------

/// How [`Pim::init_with`] commits.
///
/// Known divergence between the CLI and the bindings, kept as it is: `pim
/// init` runs without a transaction ([`InitCommit::Steps`]: each write is
/// its own command and no receipt is reported), while the bindings' `init`
/// runs as one command ([`InitCommit::OneCommand`]: one transaction, one
/// receipt on a journal-authority store).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InitCommit {
    /// One transaction and one receipt (the bindings' `init`).
    OneCommand,
    /// No transaction: each write commits as its own command and no
    /// receipt is reported (`pim init`).
    Steps,
}

impl Pim {
    fn exec(&mut self, mode: OpenMode, f: impl FnOnce(&mut Context) -> Run) -> Result<Outcome> {
        self.call_with(mode, |_| false, f)
            .map(|(out, receipt)| Outcome::new(out, receipt))
    }

    /// `pim node ...`, including `pim node guard ...` (`node_*` and
    /// `guard_*` verbs).
    pub fn node(&mut self, cmd: &NodeCommand) -> Result<Outcome> {
        self.exec(node_mode(cmd), |cx| node_in(cmd, cx))
    }

    /// `pim edge ...` (`edge_*` verbs).
    pub fn edge(&mut self, cmd: &EdgeCommand) -> Result<Outcome> {
        self.exec(edge_mode(cmd), |cx| edge_in(cmd, cx))
    }

    /// `pim label ...` (`label_*` verbs).
    pub fn label(&mut self, cmd: &LabelCommand) -> Result<Outcome> {
        self.exec(OpenMode::Existing, |cx| label_in(cmd, cx))
    }

    /// `pim comment` (`comment`).
    pub fn comment(&mut self, args: &CommentArgs) -> Result<Outcome> {
        self.exec(OpenMode::Existing, |cx| comment_in(args, cx))
    }

    /// `pim ref ...` (`ref_*` verbs).
    pub fn refs(&mut self, cmd: &RefCommand) -> Result<Outcome> {
        self.exec(ref_mode(cmd), |cx| ref_in(cmd, cx))
    }

    /// `pim app ...` (`app_bind`, `app_show`).
    pub fn app(&mut self, cmd: &AppCommand) -> Result<Outcome> {
        self.exec(app_mode(cmd), |cx| app_in(cmd, cx))
    }

    /// `pim namespace ...` (`namespace_list`).
    pub fn namespaces(&mut self, cmd: &NamespaceCommand) -> Result<Outcome> {
        self.exec(namespace_mode(cmd), |cx| namespace_in(cmd, cx))
    }

    /// `pim graph mount` (`graph_mount`).
    pub fn mount(&mut self, args: &MountArgs) -> Result<Outcome> {
        self.exec(OpenMode::Existing, |cx| mount_in(args, cx))
    }

    /// `pim graph mounts` (`graph_mounts`).
    pub fn mounts(&mut self, args: &MountsArgs) -> Result<Outcome> {
        self.exec(OpenMode::ReadOnly, |cx| mounts_in(args, cx))
    }

    /// Run a decoded generic verb.
    pub(crate) fn run_verb(&mut self, verb: &Verb) -> Result<Outcome> {
        match verb {
            Verb::Node(c) => self.node(c),
            Verb::Edge(c) => self.edge(c),
            Verb::Label(c) => self.label(c),
            Verb::Comment(a) => self.comment(a),
            Verb::Ref(c) => self.refs(c),
            Verb::App(c) => self.app(c),
            Verb::Namespace(c) => self.namespaces(c),
            Verb::Mount(a) => self.mount(a),
            Verb::Mounts(a) => self.mounts(a),
        }
    }

    /// `pim init`: import `app` (a shipped name or a spec file relative to
    /// `dir`; read before the store is opened), create and bind the
    /// handle's namespace and make it the default, in create mode. `dir`
    /// is relative to the handle's `cwd`. The handle's `--app` is not a
    /// binding check here, as for `pim init`. `commit` selects the CLI's
    /// or the bindings' commit behavior ([`InitCommit`]).
    ///
    /// Typed input: the CLI reads the spec named by `--app` before its
    /// create-mode open, so the spec is passed by name (`app`) with the
    /// directory it is relative to, beside the parsed [`InitArgs`].
    pub fn init_with(
        &mut self,
        dir: &Path,
        app: Option<&str>,
        args: &InitArgs,
        commit: InitCommit,
    ) -> Result<Outcome> {
        self.clear_last_command();
        let dir = self.absolute(dir);
        let spec = app.map(|a| pim_app::init::read_spec(a, &dir)).transpose()?;
        self.without_app_check(|p| {
            p.exec(OpenMode::Create, |cx| init_in(cx, &dir, spec, args, commit))
        })
    }

    /// `pim batch`: the operations run as one command, all or none.
    ///
    /// Typed input: the parsed operations. The CLI reads them from `--file`
    /// or standard input and parses them with [`parse_ops`]; the JSON entry
    /// decodes a JSON array ([`Pim::batch`]).
    pub fn batch_ops(&mut self, ops: &[BatchOp]) -> Result<Outcome> {
        self.exec(OpenMode::Existing, |cx| batch_in(ops, cx))
    }

    /// `pim compress` on `args.path`, else the handle's `edn:` file, through
    /// [`crate::compress_run`]. It rewrites the file and commits no command,
    /// so the receipt is `None`.
    pub fn compress_with(&mut self, mut args: CompressArgs) -> Result<Outcome> {
        self.clear_last_command();
        if args.path.is_none() {
            pim_app::store::check_edn_only("pim compress", self.uri())?;
            args.path = Some(self.uri().path().to_path_buf());
        }
        let out = compress_run(&args, self.locator(), self.cwd())?;
        self.compress_after_success();
        Ok(out)
    }

    /// Run the bound app's `[[commands]]` row `command` (a template or a
    /// builtin row) with plain-data arguments; `by` is the acting actor.
    ///
    /// Typed input: the command name, the argument map and the actor. The
    /// CLI resolves the row before parsing its arguments; the handle
    /// resolves the row by name inside the command's transaction, so the
    /// name is the input. A binding's JSON object becomes the map through
    /// [`crate::coerce_args`].
    pub fn run(
        &mut self,
        command: &str,
        args: &BTreeMap<String, String>,
        by: Option<&str>,
    ) -> Result<Outcome> {
        self.app_call(command, false, args, |cx| {
            app_command_in(cx, command, args, by)
        })
    }

    /// Run registry builtin `id` (`readiness`, `gate.resolve`, `gate.show`)
    /// as the bound app enables it: the spec row's `defaults` apply, and a
    /// builtin the bound app does not enable is the CLI's `invalid_args`.
    /// The CLI reaches a builtin only through an app command row
    /// ([`Pim::run`]).
    pub fn builtin(&mut self, id: &str, args: &BTreeMap<String, String>) -> Result<Outcome> {
        self.app_call(id, true, args, |cx| builtin_in(cx, id, args))
    }
}

/// `pim doc ...` with the CLI's global options and working directory. A
/// document operation on files commits no store command; a frozen
/// operation on an admitted LadybugDB store returns the receipt of the
/// command it committed, as the CLI attaches it. The error is the CLI's
/// document error ([`crate::front::doc_error_envelope`] builds its
/// envelope).
pub fn doc_run(
    args: &DocArgs,
    global: &GlobalArgs,
    cwd: &Path,
) -> std::result::Result<Outcome, DocumentError> {
    pim_app::clear_last_receipt();
    let out = pim_app::doccmd::run(args, global, cwd);
    let receipt = pim_app::take_last_receipt();
    out.map(|out| Outcome::new(out, receipt.as_ref().map(pim_app::envelope::receipt_json)))
}

/// `pim compress`: rewrite the `edn:` store file `args.path` (relative to
/// `cwd`) as its current state, else the `edn:` store the CLI's global
/// options select from `cwd`. A free function: it opens no handle, and with
/// `args.path` it does not resolve the store, so `--store` need not name a
/// store that resolves. It commits no command, so the receipt is `None`.
pub fn compress_run(args: &CompressArgs, global: &GlobalArgs, cwd: &Path) -> Result<Outcome> {
    pim_app::compress::run(args, global, cwd).map(|out| Outcome::new(out, None))
}

/// `pim status`: the front end's package `version` and the schema version.
/// Reads no store; there is no argument struct. The receipt is always
/// `None`.
pub fn status(version: &str) -> Outcome {
    let schema = pim_core::SCHEMA_VERSION;
    Outcome::new(
        (
            serde_json::json!({"version": version, "schema_version": schema}),
            format!("pim {version} (schema_version {schema})"),
        ),
        None,
    )
}

/// `pim prime`: the agent primer for the store the CLI's global options
/// select from `cwd` (contract, global options, resolution order, verbs,
/// the bound app's commands, a store summary), with the front end's package
/// `version`. It opens the store read-only itself and works before any
/// store exists, so it takes the global options rather than a handle. The
/// receipt is always `None`.
pub fn prime(
    args: &PrimeArgs,
    global: &GlobalArgs,
    cwd: &Path,
    version: &'static str,
) -> Result<Outcome> {
    pim_app::prime::run(args, global, cwd, version).map(|out| Outcome::new(out, None))
}

/// `pim capabilities`: the capability manifest (ADR 0020); a requirement
/// this build does not meet is `unsupported`. Store-free: the receipt is
/// always `None`.
pub fn capabilities_run(args: &CapabilitiesArgs) -> Result<Outcome> {
    pim_app::capabilities::run(args).map(|out| Outcome::new(out, None))
}

// ---- graph export and import ------------------------------------------------

/// The store file a `file:` DSN names, relative to `cwd` (the CLI's
/// parsing: `invalid_args` for anything else).
fn graph_file(file_dsn: &str, cwd: &Path) -> Result<std::path::PathBuf> {
    let path =
        pim_document::parse_file_dsn(file_dsn).map_err(|e| Error::InvalidArgs(e.to_string()))?;
    Ok(cwd.join(path))
}

/// Run `f`, a command that opens its own store, and return its result with
/// the receipt of the command it committed (what the CLI attaches to the
/// envelope from pim-app's thread-local).
fn own_store(f: impl FnOnce() -> Run) -> Result<Outcome> {
    let _budget = pim_app::edn::LockBudget::enter(None);
    pim_app::clear_last_receipt();
    let out = f();
    let receipt = pim_app::take_last_receipt();
    let out = out?;
    Ok(Outcome::new(
        out,
        receipt.as_ref().map(pim_app::envelope::receipt_json),
    ))
}

/// `pim graph export FILE_DSN`: write the store the CLI's global options
/// select from `cwd` to a new EDN file (an existing file is refused). A
/// free function: it opens the store itself (no handle).
pub fn graph_export(global: &GlobalArgs, cwd: &Path, file_dsn: &str) -> Result<Outcome> {
    let file = graph_file(file_dsn, cwd)?;
    own_store(|| pim_app::graph::export(global, cwd, &file))
}

/// `pim graph import FILE_DSN`: restore an EDN archive to the selected
/// store, preserving its identity and command chain. A free function.
pub fn graph_import(global: &GlobalArgs, cwd: &Path, file_dsn: &str) -> Result<Outcome> {
    let file = graph_file(file_dsn, cwd)?;
    own_store(|| pim_app::graph::import(global, cwd, &file))
}

/// `pim graph import --fork FILE_DSN`: the same graph state under a fresh
/// store identity. A free function.
pub fn graph_fork(global: &GlobalArgs, cwd: &Path, file_dsn: &str) -> Result<Outcome> {
    let file = graph_file(file_dsn, cwd)?;
    own_store(|| pim_app::graph::fork(global, cwd, &file))
}
