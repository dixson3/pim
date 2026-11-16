//! Shared test helpers. Fixtures are byte-identical copies of
//! docs/plans/edn-native-pim/fixtures (checked in `fixtures_integrity.rs`).
#![allow(dead_code)]

use pim_document::{AppCatalog, Compiled, Diagnostic, compile_definition};

/// The exact bytes of apps/issue.toml (catalog used by P1 tests).
pub const ISSUE_TOML: &str = include_str!("../../../../apps/issue.toml");
/// ADR 0012 hash of apps/issue.toml.
pub const ISSUE_HASH: &str = "6756aa8d567d2049980ecea6f36a0fbf49f063c389c4d65b9be31804c86664c5";
/// Proposed S-03 process AppSpec sketch (test-only; never shipped).
pub const PROCESS_SKETCH_TOML: &str = include_str!("../fixtures/sketch/process-app.sketch.toml");

pub fn issue_catalog() -> AppCatalog {
    AppCatalog::new().with(ISSUE_TOML.as_bytes()).unwrap()
}

pub fn fixture(rel: &str) -> Vec<u8> {
    let p = format!("{}/tests/fixtures/{rel}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&p).unwrap_or_else(|e| panic!("{p}: {e}"))
}

pub fn fixture_str(rel: &str) -> String {
    String::from_utf8(fixture(rel)).unwrap()
}

pub fn compile(rel: &str) -> Compiled {
    compile_definition(&fixture(rel), &issue_catalog())
        .unwrap_or_else(|d| panic!("{rel}: {:#?}", d))
}

pub fn errors(rel: &str) -> Vec<Diagnostic> {
    compile_definition(&fixture(rel), &issue_catalog())
        .err()
        .unwrap_or_else(|| panic!("{rel}: expected diagnostics"))
}

/// Exactly one diagnostic; returns it.
pub fn one_error(rel: &str) -> Diagnostic {
    let d = errors(rel);
    assert_eq!(d.len(), 1, "{rel}: {d:#?}");
    d.into_iter().next().unwrap()
}

/// Deterministic xorshift64* PRNG (no new dependency).
pub struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545F4914F6CDD1D)
    }
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}
