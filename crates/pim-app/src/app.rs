//! `pim app import|export|list|show|bind|unbind` and
//! `pim namespace list|create|default`: move AppSpec documents in and out
//! of the journal-resident `_config` namespace and bind them to namespaces.

use std::path::{Path, PathBuf};

use clap::{Args, Subcommand};
use pim_core::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::config::{self, SpecEntry};
use crate::context::Context;
use crate::store::{GlobalArgs, OpenMode, with_store};

/// `pim app` arguments.
#[derive(Debug, Args)]
pub struct AppArgs {
    #[command(subcommand)]
    pub command: AppCommand,
}

/// `pim app` subcommands.
#[derive(Debug, Subcommand)]
pub enum AppCommand {
    /// Import an AppSpec TOML, or an EDN app-definition (`.edn`/`.pim`,
    /// compiled to its canonical TOML), into the store (content-hash dedup).
    Import(ImportArgs),
    /// Export a stored AppSpec byte-exact.
    Export(ExportArgs),
    /// List imported apps and namespace bindings.
    List,
    /// Show one imported app.
    Show(AppShowArgs),
    /// Bind a namespace to an imported app (closes any active binding).
    Bind(BindArgs),
    /// Remove a namespace's binding (it returns to generic mode).
    Unbind(UnbindArgs),
}

/// `pim app import` arguments.
#[derive(Debug, Args, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImportArgs {
    /// AppSpec TOML path or EDN app-definition file DSN.
    pub file: PathBuf,
    /// Store under this app name instead of the document's `[app].name`.
    #[arg(long)]
    #[serde(default)]
    pub name: Option<String>,
    /// Acting actor.
    #[arg(long)]
    #[serde(default)]
    pub by: Option<String>,
}

/// `pim app export` arguments.
#[derive(Debug, Args, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExportArgs {
    /// `name` or `name@hashprefix`.
    pub app: String,
    /// Write a new app file. EDN file DSNs and EDN paths receive canonical EDN.
    #[arg(short = 'o', long)]
    #[serde(default)]
    pub output: Option<PathBuf>,
}

/// `pim app show` arguments.
#[derive(Debug, Args, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppShowArgs {
    /// `name` or `name@hashprefix`.
    pub app: String,
}

/// `pim app bind` arguments.
#[derive(Debug, Args, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BindArgs {
    /// Namespace.
    pub ns: String,
    /// `name` or `name@hashprefix`.
    pub app: String,
    /// Rebind even if the namespace holds nodes stamped by another app.
    #[arg(long)]
    #[serde(default)]
    pub force: bool,
    /// Acting actor.
    #[arg(long)]
    #[serde(default)]
    pub by: Option<String>,
}

/// `pim app unbind` arguments.
#[derive(Debug, Args, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnbindArgs {
    /// Namespace.
    pub ns: String,
    /// Acting actor.
    #[arg(long)]
    #[serde(default)]
    pub by: Option<String>,
}

/// `pim namespace` arguments.
#[derive(Debug, Args)]
pub struct NamespaceArgs {
    #[command(subcommand)]
    pub command: NamespaceCommand,
}

/// `pim namespace` subcommands.
#[derive(Debug, Subcommand)]
pub enum NamespaceCommand {
    /// List namespaces with their bindings.
    List,
    /// Record a namespace in `_config`.
    Create(NamespaceCreateArgs),
    /// Show the store's default namespace, or set it to NS.
    Default(NamespaceDefaultArgs),
}

/// `pim namespace create` arguments.
#[derive(Debug, Args, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamespaceCreateArgs {
    /// Namespace.
    pub ns: String,
    /// Acting actor.
    #[arg(long)]
    #[serde(default)]
    pub by: Option<String>,
}

/// `pim namespace default` arguments.
#[derive(Debug, Args, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamespaceDefaultArgs {
    /// Namespace to make the default; omit to show the current default.
    #[serde(default)]
    pub ns: Option<String>,
    /// Acting actor.
    #[arg(long)]
    #[serde(default)]
    pub by: Option<String>,
}

#[derive(Debug, Serialize)]
struct SpecInfo {
    node: String,
    name: String,
    version: u64,
    hash: String,
    created_at: i64,
}

impl From<&SpecEntry> for SpecInfo {
    fn from(s: &SpecEntry) -> Self {
        SpecInfo {
            node: s.node.to_hex(),
            name: s.name.clone(),
            version: s.version,
            hash: s.hash.clone(),
            created_at: s.created_at,
        }
    }
}

#[derive(Debug, Serialize)]
struct NsInfo {
    namespace: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    app: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hash: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    binding: Option<String>,
    ambiguous: bool,
    default: bool,
}

fn ns_infos(ctx: &Context) -> Vec<NsInfo> {
    let default = ctx
        .view
        .settings
        .as_ref()
        .and_then(|s| s.default_namespace.clone());
    ctx.view
        .known_namespaces()
        .into_iter()
        .map(|ns| {
            let b = ctx.view.binding(&ns);
            let spec = b.and_then(|b| ctx.view.spec_by_node(&b.appspec));
            NsInfo {
                app: spec.map(|s| s.name.clone()),
                hash: spec.map(|s| s.hash.clone()),
                binding: b.map(|b| b.node.to_hex()),
                ambiguous: ctx.view.is_ambiguous(&ns),
                default: default.as_deref() == Some(ns.as_str()),
                namespace: ns,
            }
        })
        .collect()
}

fn render_ns(infos: &[NsInfo]) -> String {
    if infos.is_empty() {
        return "no namespaces".into();
    }
    infos
        .iter()
        .map(|n| {
            format!(
                "{}{} {}{}",
                if n.default { "* " } else { "  " },
                n.namespace,
                match (&n.app, &n.hash) {
                    (Some(a), Some(h)) => format!("-> {a}@{}", &h[..12]),
                    _ => "(generic)".into(),
                },
                if n.ambiguous { " [ambiguous]" } else { "" }
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn to_value(v: impl Serialize) -> Result<Value> {
    serde_json::to_value(v).map_err(|e| Error::Internal(e.to_string()))
}

fn write_app_export(output: &Path, cwd: &Path, toml: &str) -> Result<()> {
    let dest = crate::init::app_dsn_path(output, cwd)?.unwrap_or_else(|| cwd.join(output));
    let edn;
    let payload = if dest
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|s| pim_document::envelope::EXTENSIONS.contains(&s))
    {
        edn = crate::document::appdef::export_app(toml)
            .map_err(|e| Error::InvalidArgs(e.to_string()))?;
        &edn
    } else {
        toml
    };
    crate::document::file::write_new_atomic(&dest, payload.as_bytes()).map_err(|e| match e {
        crate::document::DocumentError::Core(e) => e,
        e => Error::InvalidArgs(e.to_string()),
    })
}

/// Run `pim app`.
pub fn run(args: &AppArgs, global: &GlobalArgs, cwd: &Path) -> Result<(Value, String)> {
    let mode = match args.command {
        AppCommand::Import(_) => OpenMode::Create,
        AppCommand::Export(_) | AppCommand::List | AppCommand::Show(_) => OpenMode::ReadOnly,
        _ => OpenMode::Existing,
    };
    let mut cx = Context::open(global, cwd, mode)?;
    run_in(&args.command, &mut cx)
}

/// Run one `pim app` subcommand against an open [`Context`]. `import`
/// reads and `export --output` writes a file (CLI conveniences).
pub fn run_in(command: &AppCommand, ctx: &mut Context) -> Result<(Value, String)> {
    ctx.transact(|ctx| run_in_command(command, ctx))
}

fn run_in_command(command: &AppCommand, ctx: &mut Context) -> Result<(Value, String)> {
    ctx.enter_config()?;
    let store_uri = ctx.store_uri.clone();
    match command {
        AppCommand::Import(ImportArgs { file, name, by }) => {
            let input = crate::init::read_spec_file(file, &ctx.cwd)?;
            let extra = crate::init::edn_extra(&input);
            let by = ctx.actor_of(by.as_deref());
            let imp = with_store!(&mut ctx.handle.opened, s => {
                config::import_spec_with(s, &input.text, name.as_deref(), extra, Some(&by))
            })?;
            let human = format!(
                "{} app {}@{} ({})",
                if imp.created {
                    "imported"
                } else {
                    "already imported"
                },
                imp.name,
                &imp.hash[..12],
                with_store!(&ctx.handle.opened, s => crate::store::NodeIds::new(s)?.display(&imp.node))
            );
            Ok((
                json!({"store": store_uri, "app": imp.name, "hash": imp.hash,
                       "node": imp.node.to_hex(), "created": imp.created}),
                human,
            ))
        }
        AppCommand::Export(ExportArgs { app, output }) => {
            let entry = ctx.view.find_spec(app)?;
            if let Some(path) = output {
                write_app_export(path, &ctx.cwd, &entry.toml)?;
            }
            let human = match output {
                Some(p) => format!(
                    "wrote {}@{} to {}",
                    entry.name,
                    entry.short_hash(),
                    p.display()
                ),
                None => entry
                    .toml
                    .strip_suffix('\n')
                    .unwrap_or(&entry.toml)
                    .to_string(),
            };
            Ok((
                json!({"store": store_uri, "app": entry.name, "hash": entry.hash,
                       "toml": entry.toml,
                       "output": output.as_ref().map(|p| p.display().to_string())}),
                human,
            ))
        }
        AppCommand::List => {
            let specs: Vec<SpecInfo> = ctx.view.specs.iter().map(SpecInfo::from).collect();
            let namespaces = ns_infos(ctx);
            let mut human = format!("{} app(s)", specs.len());
            for s in &specs {
                human.push_str(&format!("\n  {}@{} v{}", s.name, &s.hash[..12], s.version));
            }
            human.push_str("\nnamespaces:\n");
            human.push_str(&render_ns(&namespaces));
            Ok((
                json!({"store": store_uri, "apps": to_value(&specs)?,
                       "namespaces": to_value(&namespaces)?}),
                human,
            ))
        }
        AppCommand::Show(AppShowArgs { app }) => {
            let entry = ctx.view.find_spec(app)?;
            let spec = entry.spec()?;
            let bound: Vec<String> = ctx
                .view
                .known_namespaces()
                .into_iter()
                .filter(|ns| {
                    ctx.view
                        .binding(ns)
                        .is_some_and(|b| b.appspec == entry.node)
                })
                .collect();
            let kinds: Vec<&str> = spec.kinds.iter().map(|k| k.name.as_str()).collect();
            let edges: Vec<&str> = spec.edge_types.iter().map(|e| e.name.as_str()).collect();
            let human = format!(
                "{}@{} v{}\n  kinds: {}\n  edge types: {}\n  bound to: {}",
                entry.name,
                entry.short_hash(),
                entry.version,
                kinds.join(", "),
                edges.join(", "),
                if bound.is_empty() {
                    "-".into()
                } else {
                    bound.join(", ")
                }
            );
            Ok((
                json!({"store": store_uri, "app": to_value(SpecInfo::from(entry))?,
                       "kinds": kinds, "edge_types": edges, "bound": bound}),
                human,
            ))
        }
        AppCommand::Bind(BindArgs { ns, app, force, by }) => {
            config::validate_user_ns(ns)?;
            let entry = ctx.view.find_spec(app)?.clone();
            let foreign = with_store!(&ctx.handle.opened, s => {
                config::foreign_stamps(s, ns, &entry.name)
            })?;
            if foreign > 0 && !force {
                return Err(Error::Conflict(format!(
                    "namespace {ns:?} holds {foreign} node(s) created under another app; \
                     pass --force to rebind anyway"
                )));
            }
            let by = ctx.actor_of(by.as_deref());
            let binding = with_store!(&mut ctx.handle.opened, s => -> Result<_> {
                config::create_namespace(s, ns, Some(&by))?;
                config::bind(s, ns, entry.node, Some(&by))
            })?;
            Ok((
                json!({"store": store_uri, "namespace": ns, "app": entry.name,
                       "hash": entry.hash, "binding": binding.to_hex(), "foreign": foreign}),
                format!("bound {ns} -> {}@{}", entry.name, entry.short_hash()),
            ))
        }
        AppCommand::Unbind(UnbindArgs { ns, by }) => {
            config::validate_user_ns(ns)?;
            let by = ctx.actor_of(by.as_deref());
            let n = with_store!(&mut ctx.handle.opened, s => config::unbind(s, ns, Some(&by)))?;
            if n == 0 {
                return Err(Error::NotFound(format!("namespace {ns:?} is not bound")));
            }
            Ok((
                json!({"store": store_uri, "namespace": ns, "closed": n}),
                format!("unbound {ns} ({n} binding(s) closed)"),
            ))
        }
    }
}

/// Run `pim namespace`.
pub fn run_namespace(
    args: &NamespaceArgs,
    global: &GlobalArgs,
    cwd: &Path,
) -> Result<(Value, String)> {
    let mode = match args.command {
        NamespaceCommand::List => OpenMode::ReadOnly,
        _ => OpenMode::Create,
    };
    let mut cx = Context::open(global, cwd, mode)?;
    run_namespace_in(&args.command, &mut cx)
}

/// Run one `pim namespace` subcommand against an open [`Context`].
pub fn run_namespace_in(command: &NamespaceCommand, ctx: &mut Context) -> Result<(Value, String)> {
    ctx.transact(|ctx| run_namespace_in_command(command, ctx))
}

fn run_namespace_in_command(
    command: &NamespaceCommand,
    ctx: &mut Context,
) -> Result<(Value, String)> {
    ctx.enter_config()?;
    let store_uri = ctx.store_uri.clone();
    match command {
        NamespaceCommand::List => {
            let infos = ns_infos(ctx);
            let human = render_ns(&infos);
            Ok((
                json!({"store": store_uri, "namespaces": to_value(&infos)?}),
                human,
            ))
        }
        NamespaceCommand::Create(NamespaceCreateArgs { ns, by }) => {
            let by = ctx.actor_of(by.as_deref());
            let created = with_store!(&mut ctx.handle.opened, s => {
                config::create_namespace(s, ns, Some(&by))
            })?;
            Ok((
                json!({"store": store_uri, "namespace": ns, "created": created}),
                format!(
                    "{} namespace {ns}",
                    if created { "created" } else { "already have" }
                ),
            ))
        }
        NamespaceCommand::Default(NamespaceDefaultArgs { ns: None, .. }) => {
            let current = ctx
                .view
                .settings
                .as_ref()
                .and_then(|s| s.default_namespace.clone());
            let human = match &current {
                Some(ns) => format!("default namespace is {ns}"),
                None => "no default namespace is set".to_string(),
            };
            Ok((
                json!({"store": store_uri, "default_namespace": current}),
                human,
            ))
        }
        NamespaceCommand::Default(NamespaceDefaultArgs { ns: Some(ns), by }) => {
            let by = ctx.actor_of(by.as_deref());
            with_store!(&mut ctx.handle.opened, s => -> Result<_> {
                config::create_namespace(s, ns, Some(&by))?;
                config::set_default_namespace(s, ns, Some(&by))
            })?;
            Ok((
                json!({"store": store_uri, "default_namespace": ns}),
                format!("default namespace is now {ns}"),
            ))
        }
    }
}
