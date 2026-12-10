//! The bundled app definitions: `apps/*.app.edn`, the single authoritative
//! source of the five built-in AppSpecs (the four public apps `issue`,
//! `guidance`, `provenance`, `process` and the internal `_config` app).
//!
//! Each file is an EDN `:app-definition` embedded here byte-exact and
//! compiled **once** (cached in a [`OnceLock`]) by the unchanged P5 compiler
//! ([`compile_app_definition`], Option A) to canonical AppSpec TOML. That
//! TOML is what every loader uses: it is what `pim init` imports, what the
//! embedded [`AppCatalog`](crate::AppCatalog) holds and what is hashed (ADR
//! 0012: blake2b-256 of the exact TOML bytes). Nothing about AppSpec
//! semantics, storage or hashing changes; only the authoring source does.
//!
//! The bundled data is trusted build input: a definition that does not
//! compile, or whose `(app NAME ...)` differs from its file name, is a build
//! inconsistency and panics with the file name and the diagnostics (covered
//! by tests).
//!
//! `apps/compat/*.toml` are the pre-EDN TOML inputs kept only as
//! compatibility and regression fixtures; they are never loaded from here.

use std::sync::OnceLock;

use pim_core::AppSpec;

use crate::appdef::compile_app_definition;

/// `(name, EDN source)` of every bundled app, in a fixed order: the four
/// public apps, then `_config`.
pub const BUNDLED_APP_DEFINITIONS: &[(&str, &str)] = &[
    ("issue", include_str!("../../../apps/issue.app.edn")),
    ("guidance", include_str!("../../../apps/guidance.app.edn")),
    (
        "provenance",
        include_str!("../../../apps/provenance.app.edn"),
    ),
    ("process", include_str!("../../../apps/process.app.edn")),
    ("_config", include_str!("../../../apps/_config.app.edn")),
];

/// `(name, EDN source)` of historical revisions of bundled apps (ADR 0020),
/// kept so documents pinned to their hashes keep resolving. They are in
/// the embedded catalog as pin-only entries; `pim init` never imports them.
pub const HISTORICAL_APP_DEFINITIONS: &[(&str, &str, &str)] = &[
    (
        "process",
        "apps/compat/process.v1.app.edn",
        include_str!("../../../apps/compat/process.v1.app.edn"),
    ),
    (
        "issue",
        "apps/compat/issue.v1.app.edn",
        include_str!("../../../apps/compat/issue.v1.app.edn"),
    ),
];

/// The public shipped apps (`pim init --app NAME`, the embedded catalog).
/// `_config` is internal and not among them.
pub const PUBLIC_APPS: &[&str] = &["issue", "guidance", "provenance", "process"];

/// The internal app validating the reserved `_config` namespace.
pub const CONFIG_APP: &str = "_config";

/// One compiled bundled app.
#[derive(Clone, Debug)]
pub struct BundledApp {
    /// App name (equal to the file stem and to `[app] name`).
    pub name: &'static str,
    /// Repository path of the authoritative source, for messages.
    pub path: String,
    /// The embedded EDN source, byte-exact.
    pub edn: &'static str,
    /// The canonical AppSpec TOML compiled from [`BundledApp::edn`]: the
    /// document that is imported and hashed.
    pub toml: String,
    /// ADR 0003 app hash: blake2b-256 hex of [`BundledApp::toml`].
    pub hash: String,
    /// The compiled spec.
    pub spec: AppSpec,
    /// sha256 hex of [`BundledApp::edn`] (the optional `edn_source_sha256`
    /// prop recorded on import).
    pub source_sha256: String,
}

/// Compile one bundled definition. Panics (a build-time inconsistency) if
/// the source does not compile or names another app.
fn compile_bundled(name: &'static str, edn: &'static str) -> BundledApp {
    compile_at(name, format!("apps/{name}.app.edn"), edn)
}

fn compile_at(name: &'static str, path: String, edn: &'static str) -> BundledApp {
    let c = compile_app_definition(edn.as_bytes()).unwrap_or_else(|d| {
        let msgs: Vec<String> = d
            .iter()
            .map(|x| format!("[{}] {}", x.code, x.message))
            .collect();
        panic!(
            "invariant: bundled app definition {path} does not compile: {}",
            msgs.join("; ")
        )
    });
    assert_eq!(
        c.spec.app.name, name,
        "invariant: bundled app definition {path} declares app `{}`",
        c.spec.app.name
    );
    BundledApp {
        name,
        path,
        edn,
        toml: c.toml,
        hash: c.app_hash,
        spec: c.spec,
        source_sha256: c.source_sha256,
    }
}

/// Every bundled app, compiled once, in [`BUNDLED_APP_DEFINITIONS`] order.
pub fn bundled_apps() -> &'static [BundledApp] {
    static APPS: OnceLock<Vec<BundledApp>> = OnceLock::new();
    APPS.get_or_init(|| {
        BUNDLED_APP_DEFINITIONS
            .iter()
            .map(|(n, e)| compile_bundled(n, e))
            .collect()
    })
}

/// Every historical revision ([`HISTORICAL_APP_DEFINITIONS`]), compiled once.
pub fn historical_apps() -> &'static [BundledApp] {
    static APPS: OnceLock<Vec<BundledApp>> = OnceLock::new();
    APPS.get_or_init(|| {
        HISTORICAL_APP_DEFINITIONS
            .iter()
            .map(|(n, p, e)| compile_at(n, (*p).to_string(), e))
            .collect()
    })
}

/// A bundled app by name (public or `_config`).
pub fn bundled_app(name: &str) -> Option<&'static BundledApp> {
    bundled_apps().iter().find(|a| a.name == name)
}

/// A **public** shipped app by name (`_config` is not one).
pub fn shipped_app(name: &str) -> Option<&'static BundledApp> {
    PUBLIC_APPS
        .contains(&name)
        .then(|| bundled_app(name))
        .flatten()
}

/// The internal `_config` app.
pub fn config_app() -> &'static BundledApp {
    bundled_app(CONFIG_APP).expect("invariant: apps/_config.app.edn is bundled")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_apps_compile_and_are_named_by_file() {
        let names: Vec<&str> = bundled_apps().iter().map(|a| a.name).collect();
        assert_eq!(
            names,
            ["issue", "guidance", "provenance", "process", "_config"]
        );
        for a in bundled_apps() {
            assert_eq!(a.spec.app.name, a.name);
            assert_eq!(a.hash, crate::app_hash(a.toml.as_bytes()));
            assert_eq!(AppSpec::from_toml(&a.toml).unwrap(), a.spec);
        }
        assert!(shipped_app("_config").is_none());
        assert!(shipped_app("nope").is_none());
        assert_eq!(config_app().name, "_config");
    }

    #[test]
    fn bundled_cache_is_shared() {
        assert!(std::ptr::eq(bundled_apps(), bundled_apps()));
    }

    #[test]
    #[should_panic(
        expected = "invariant: bundled app definition apps/bad.app.edn does not compile"
    )]
    fn invalid_bundled_definition_panics_with_path() {
        compile_bundled(
            "bad",
            "(pim {:format :pim/document :version 1 :role :app-definition})\n",
        );
    }

    #[test]
    #[should_panic(expected = "declares app `issue`")]
    fn misnamed_bundled_definition_panics() {
        compile_bundled("guidance", BUNDLED_APP_DEFINITIONS[0].1);
    }
}
