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

use std::{env, fs, path::PathBuf};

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
    let target = env::var("TARGET").expect("cargo sets TARGET");
    let pinned_variant = lock["targets"]
        .get(&target)
        .and_then(|entry| entry["linux_variant"].as_str());
    let mut problems = Vec::new();
    match env::var("LBUG_VERSION") {
        Ok(v) if v.strip_prefix('v').unwrap_or(&v) == version => {}
        Ok(v) => problems.push(format!(
            "LBUG_VERSION={v:?} but the native lock pins {version}"
        )),
        Err(_) => {
            // What a consumer outside the pim workspace adds to the `[env]`
            // table of its own .cargo/config.toml (the workspace's file
            // applies only to builds started inside the pim checkout).
            let mut entries = format!("LBUG_VERSION = {{ value = \"{version}\", force = true }}");
            if let Some(variant) = pinned_variant {
                entries.push_str(&format!(
                    "\n      LBUG_LINUX_VARIANT = {{ value = \"{variant}\", force = true }}  # for {target}"
                ));
            }
            problems.push(format!(
                "LBUG_VERSION is unset. With it unset, lbug downloads the mutable `latest` \
                 engine; Cargo runs lbug's build script and this one in no fixed order, so \
                 lbug may already have done so. \
                 Pin the engine in an `[env]` table of your own project's .cargo/config.toml \
                 (the pim workspace's .cargo/config.toml does this for builds inside it):\n    \
                 [env]\n      {entries}"
            ));
        }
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

    if lock["targets"].get(&target).is_some() {
        if let Some(variant) = pinned_variant {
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
    if target == "x86_64-unknown-linux-gnu" {
        // Cargo searches this crate's native path before lbug's. Its build
        // script can still find Homebrew OpenSSL 4 through pkg-config, so map
        // the unversioned link names to the supported ABI here. The linker
        // locates the versioned libraries using the target's search paths.
        let lib_dir = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
        for library in ["libssl", "libcrypto"] {
            fs::write(
                lib_dir.join(format!("{library}.so")),
                format!("INPUT ( {library}.so.3 )\n"),
            )
            .expect("write OpenSSL linker script");
        }
        println!("cargo:rustc-link-search=native={}", lib_dir.display());
    }
    println!("cargo:rustc-env=PIM_LADYBUG_TARGET={target}");
}
