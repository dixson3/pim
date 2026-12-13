//! Front-end support: what the CLI does around a command, as pim-embed
//! functions, so a front end (the CLI, or a Rust embedder that behaves
//! like it) does not call `pim-app` for them.
//!
//! Copyright (c) 2026 James Dixson (dixson3). MIT License.
//!
//! The types are re-exported from `pim-app` and `pim-owner` unchanged.
//! Every function here that resolves or opens a store or runs a command
//! is a pim-embed function; each one is the code path the CLI takes today.
//!
//! | CLI step | pim-embed |
//! |---|---|
//! | global options (`--store`, `--namespace`, `--app`, `--replica`, `--raw`, `--sidecar-log`, `--compress-on-close`) | [`GlobalArgs`], passed to [`crate::Pim::open_global`] |
//! | `.pim/pim.json` discovery | [`find_local_config`] |
//! | store URI resolution | [`resolve_uri`] |
//! | a refused store locator before an unknown verb | [`refused_store`] |
//! | the owner `ladybug:` stores auto-start | [`GlobalArgs::owner`] / [`crate::OpenOpts::owner`] ([`OwnerCommand`]) |
//! | the actor default from `$PIM_ACTOR` / `$USER` / `$USERNAME` | [`env_actor`] (opt-in) |
//! | the bound app's commands, before argument parsing | [`app_commands`] |
//! | the retired-verb and no-such-verb answers | [`unknown_command`] |
//! | the `--json` envelope | [`Envelope`], [`crate::Outcome::envelope`], [`error_envelope`] |
//! | `pim doc` and its error envelope | [`doc_command`] |
//! | `--compress-on-close` | [`compress_on_close`] |
//!
//! The actor default is opt-in: no binding reads the environment for its
//! actor, and [`crate::Pim::open`] never does. A front end that wants the
//! CLI's default passes [`env_actor`] as the actor itself.

use std::path::Path;

use pim_core::{Error, Result};

pub use pim_app::appcmd::Unresolved;
pub use pim_app::doccmd::{DocArgs, DocCommand};
pub use pim_app::document::DocumentError;
pub use pim_app::edn::Compressed;
pub use pim_app::envelope::{Envelope, ErrorBody};
pub use pim_app::store::{FoundConfig, GlobalArgs, OpenMode, StoreLocator, StoreSource, StoreUri};
pub use pim_core::appspec::AppSpec;
pub use pim_owner::client::OwnerCommand;

/// The CLI's default actor: the first non-empty of `$PIM_ACTOR`, `$USER`,
/// `$USERNAME`. Opt-in: nothing in pim-embed calls it.
pub fn env_actor() -> Option<String> {
    ["PIM_ACTOR", "USER", "USERNAME"]
        .iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
}

/// The project configuration (`.pim/pim.json`) that applies in `cwd`, if
/// any.
pub fn find_local_config(cwd: &Path) -> Result<Option<FoundConfig>> {
    pim_app::store::find_local_config(cwd)
}

/// The store `global` selects from `cwd` (with the configuration `local`
/// found there): `--store`, else `.pim/pim.json`, else discovery. Nothing is
/// opened or created.
pub fn resolve_uri(
    global: &GlobalArgs,
    cwd: &Path,
    local: Option<&FoundConfig>,
) -> Result<(StoreUri, StoreSource)> {
    pim_app::store::resolve_uri(global, cwd, local)
}

/// The `unsupported` refusal of the store `global` resolves to from `cwd`,
/// when resolution itself refuses it (for example the retired `git:`
/// scheme). Nothing is opened or created. The CLI reports it before an
/// unknown verb.
pub fn refused_store(global: &GlobalArgs, cwd: &Path) -> Option<Error> {
    let refused = find_local_config(cwd)
        .and_then(|local| resolve_uri(global, cwd, local.as_ref()).map(|_| ()))
        .err()?;
    (refused.code() == "unsupported").then_some(refused)
}

/// The bound app's spec, whose `commands` a front end adds to its command
/// tree before parsing arguments. Opens the store read-only. `Err` says
/// why there are none: [`Unresolved::reason`] is the text for
/// [`unknown_command`], [`Unresolved::typed`] a typed store result to
/// report instead of an unknown verb.
pub fn app_commands(global: &GlobalArgs, cwd: &Path) -> std::result::Result<AppSpec, Unresolved> {
    crate::Pim::open_global(global.clone(), cwd, false)
        .map_err(Unresolved::Store)?
        .app_commands()
}

/// The CLI's answer for a command name that is neither a generic verb nor
/// one of the bound app's commands, given what [`app_commands`] returned
/// (`unresolved` = its `Err`, `None` when it resolved). In order: a refused
/// store locator ([`refused_store`]); a typed store result
/// ([`Unresolved::typed`]); `invalid_args` naming the builtin an app must
/// enable for a retired verb, or saying why no app commands were
/// available. `None` means the name has no specific answer, and the front
/// end reports its own parse error. The bindings' `run` raises the same
/// `invalid_args` for the same name.
pub fn unknown_command(
    global: &GlobalArgs,
    cwd: &Path,
    name: &str,
    unresolved: Option<Unresolved>,
) -> Option<Error> {
    if let Some(refusal) = refused_store(global, cwd) {
        return Some(refusal);
    }
    let reason = unresolved.as_ref().map(Unresolved::reason);
    if let Some(typed) = unresolved.and_then(Unresolved::typed) {
        return Some(typed);
    }
    let retired = pim_app::builtins::retired_verb(name);
    pim_app::builtins::no_such_verb(name, retired, reason.as_deref()).map(Error::InvalidArgs)
}

/// The error envelope the CLI prints for `err`.
pub fn error_envelope(err: &Error) -> Envelope {
    Envelope::from_error(err)
}

/// `pim doc` as the CLI runs it: the envelope it prints with `--json`
/// (success, or the document error envelope) and the text it prints
/// without (the human rendering, or the error message).
pub fn doc_command(args: &DocArgs, global: &GlobalArgs, cwd: &Path) -> (Envelope, String) {
    match crate::ops::doc_run(args, global, cwd) {
        Ok(out) => (Envelope::success(out.data), out.human),
        Err(err) => (
            doc_error_envelope(&err),
            err.to_string(),
        ),
    }
}

/// `--compress-on-close`: compress the `edn:` store `global` resolves to
/// from `cwd`, once the command's store handles are closed. `None` when
/// the store is not an existing `edn:` file. The CLI calls it after a
/// successful command and reports an error as a warning.
///
/// A [`crate::Pim`] opened with `compress_on_close` already compresses
/// after each successful call; a front end that uses such a handle must
/// not call this as well.
pub fn compress_on_close(global: &GlobalArgs, cwd: &Path) -> Result<Option<Compressed>> {
    pim_app::compress::on_close(global, cwd)
}

/// The document error envelope the CLI prints for a failed `pim doc`
/// ([`crate::doc_run`]'s error): a pure conversion.
pub fn doc_error_envelope(err: &DocumentError) -> Envelope {
    pim_app::document::surface::error_envelope(err)
}
