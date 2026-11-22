//! Records the source this build came from (the capability manifest's
//! `build.source_revision` and `build.source_dirty`, ADR 0020):
//! `PIM_SOURCE_REVISION` is the Git `HEAD` commit and `PIM_SOURCE_DIRTY`
//! whether the working tree differed from it. An explicit
//! `PIM_SOURCE_REVISION` (packaging) wins and is never dirty; without Git
//! the revision is `unknown`.
//!
//! Author: James Dixson (`dixson3`). License: MIT.

use std::path::Path;
use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn main() {
    println!("cargo:rerun-if-env-changed=PIM_SOURCE_REVISION");
    let explicit = std::env::var("PIM_SOURCE_REVISION")
        .ok()
        .filter(|s| !s.is_empty());
    let (rev, dirty) = match explicit {
        Some(r) => (r, false),
        None => {
            let here = Path::new(env!("CARGO_MANIFEST_DIR"));
            for p in ["HEAD", "packed-refs", "refs/heads", "index"] {
                if let Some(path) = git(&["rev-parse", "--git-path", p]).filter(|s| !s.is_empty()) {
                    println!("cargo:rerun-if-changed={}", here.join(path).display());
                }
            }
            // Re-check dirtiness when the sources change.
            if let Some(top) = git(&["rev-parse", "--show-toplevel"]).filter(|s| !s.is_empty()) {
                for d in ["crates", "apps", "Cargo.toml", "Cargo.lock"] {
                    let p = Path::new(&top).join(d);
                    if p.exists() {
                        println!("cargo:rerun-if-changed={}", p.display());
                    }
                }
            }
            let rev = git(&["rev-parse", "HEAD"])
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "unknown".into());
            let dirty = git(&["status", "--porcelain"]).is_some_and(|s| !s.is_empty());
            (rev, dirty)
        }
    };
    println!("cargo:rustc-env=PIM_SOURCE_REVISION={rev}");
    println!("cargo:rustc-env=PIM_SOURCE_DIRTY={dirty}");
}
