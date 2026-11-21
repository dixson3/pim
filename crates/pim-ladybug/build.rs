//! Build-time guard for the immutable LadybugDB native pin.
//!
//! The `lbug` crate selects its native library from environment variables in
//! its own build script; with none set it downloads the mutable `latest`
//! release. This script cannot change that script's behaviour, but it runs
//! in the same cargo invocation with the same `[env]` configuration, so it
//! refuses to build pim-ladybug unless the environment pins exactly the
//! release recorded in `native/ladybug-native.lock.json` and no override
//! selects a different library. The runtime check in `src/native.rs` then
//! verifies what was actually linked (library source and storage version).

use std::env;

fn main() {
    let lock_path = "native/ladybug-native.lock.json";
    println!("cargo:rerun-if-changed={lock_path}");
    println!("cargo:rerun-if-changed=build.rs");
    let lock: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(lock_path).expect("read native/ladybug-native.lock.json"),
    )
    .expect("native/ladybug-native.lock.json is valid JSON");

    let version = lock["rust_crate"]["version"]
        .as_str()
        .expect("lock rust_crate.version");
    let tag = lock["release_tag"].as_str().expect("lock release_tag");
    assert_eq!(
        tag.strip_prefix('v'),
        Some(version),
        "native lock release_tag and rust_crate.version disagree"
    );

    println!("cargo:rerun-if-env-changed=LBUG_VERSION");
    println!("cargo:rerun-if-env-changed=LBUG_LINUX_VARIANT");
    let mut problems = Vec::new();
    match env::var("LBUG_VERSION") {
        Ok(v) if v.strip_prefix('v').unwrap_or(&v) == version => {}
        Ok(v) => problems.push(format!(
            "LBUG_VERSION={v:?} but the native lock pins {version}"
        )),
        Err(_) => problems.push(format!(
            "LBUG_VERSION is unset, so lbug would download the mutable `latest` engine; \
             build from the pim workspace (its .cargo/config.toml pins {version}) or export \
             LBUG_VERSION={version}"
        )),
    }
    for var in lock["forbidden_build_overrides"]
        .as_array()
        .expect("lock forbidden_build_overrides")
    {
        let var = var.as_str().expect("override name");
        println!("cargo:rerun-if-env-changed={var}");
        if env::var_os(var).is_some() {
            problems.push(format!(
                "{var} is set; it would select a native library other than the pinned release"
            ));
        }
    }

    let target = env::var("TARGET").expect("cargo sets TARGET");
    if let Some(entry) = lock["targets"].get(&target) {
        if let Some(variant) = entry["linux_variant"].as_str() {
            match env::var("LBUG_LINUX_VARIANT") {
                Ok(v) if v == variant => {}
                other => problems.push(format!(
                    "LBUG_LINUX_VARIANT={other:?} but the native lock pins {variant:?} for {target}"
                )),
            }
        }
    } else {
        // Not a build failure: the crate still compiles (docs, type checks),
        // but every engine constructor refuses at runtime with
        // UnsupportedPlatform. No untested fallback is selected.
        println!(
            "cargo:warning=pim-ladybug: target {target} is not in the native lock; \
             engine construction will refuse with UnsupportedPlatform"
        );
    }

    if !problems.is_empty() {
        panic!(
            "pim-ladybug refuses an unpinned LadybugDB native engine:\n  - {}",
            problems.join("\n  - ")
        );
    }
    println!("cargo:rustc-env=PIM_LADYBUG_TARGET={target}");
}
