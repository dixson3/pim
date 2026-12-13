//! The crate documentation is README.md, whose Rust examples are doc tests.
//! An example that needs the LadybugDB engine carries the fence attribute
//! `ladybug` (```` ```rust,ladybug ````), which a Markdown fence cannot turn
//! into a `cfg`. This script writes the documentation the crate includes:
//! with the `ladybug` feature the attribute is removed, without it such a
//! fence becomes `rust,ignore`, so the feature-off doc tests compile every
//! other example (the quick start among them) and skip these.
//!
//! Copyright (c) 2026 James Dixson (dixson3). MIT License.

use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=README.md");
    let engine = std::env::var_os("CARGO_FEATURE_LADYBUG").is_some();
    let text = std::fs::read_to_string("README.md").expect("read README.md");
    let out: String = text
        .split_inclusive('\n')
        .map(|line| {
            let Some(info) = line.trim_end().strip_prefix("```") else {
                return line.to_string();
            };
            let words: Vec<&str> = info.split(',').collect();
            if !words.contains(&"ladybug") {
                return line.to_string();
            }
            assert_eq!(
                words.first(),
                Some(&"rust"),
                "a `ladybug` fence is Rust: {line}"
            );
            let kept: Vec<&str> = words.into_iter().filter(|w| *w != "ladybug").collect();
            if engine {
                format!("```{}\n", kept.join(","))
            } else {
                "```rust,ignore\n".to_string()
            }
        })
        .collect();
    let dir = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    std::fs::write(dir.join("README.md"), out).expect("write the crate documentation");
}
