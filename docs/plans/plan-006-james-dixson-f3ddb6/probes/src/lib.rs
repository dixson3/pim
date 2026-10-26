//! Shared harness for the plan-006 probe targets.
//!
//! * [`probe_tmp`]: the per-run scratch root exported by `run.sh` as
//!   `PIM_PROBE_TMP` (a fresh `mktemp -d`). Every store a probe opens lives
//!   below it. Running a target without `run.sh` falls back to a leaked
//!   `tempfile` directory so no store is ever opened in the checkout.
//! * [`Cases`]: a case runner. Each case has a scenario ID, runs under
//!   `catch_unwind`, prints `CASE <id> ok|FAIL | <measured summary>`, and
//!   the target prints `CASES <target>=<n>` and asserts `n > 0` and no
//!   failures.
//!
//! MIT, James Dixson.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::OnceLock;

/// Per-run scratch root (see module docs).
pub fn probe_tmp() -> PathBuf {
    static ROOT: OnceLock<PathBuf> = OnceLock::new();
    ROOT.get_or_init(|| match std::env::var_os("PIM_PROBE_TMP") {
        Some(p) if !p.is_empty() => PathBuf::from(p),
        _ => {
            let d = tempfile::Builder::new()
                .prefix("pim-probe-")
                .tempdir()
                .expect("tempdir");
            let p = d.path().to_path_buf();
            // Leaked on purpose: lives for the test process only.
            std::mem::forget(d);
            eprintln!("PIM_PROBE_TMP unset; using {}", p.display());
            p
        }
    })
    .clone()
}

/// A fresh, empty directory below [`probe_tmp`] named after `label`.
pub fn scratch(label: &str) -> PathBuf {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static N: AtomicUsize = AtomicUsize::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let safe: String = label
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let p = probe_tmp().join(format!("{n:03}-{safe}"));
    std::fs::create_dir_all(&p).expect("create scratch dir");
    p
}

/// True when the negative control is requested for this run.
pub fn negative_control() -> bool {
    std::env::var("PIM_PROBE_NEGATIVE_CONTROL").as_deref() == Ok("1")
}

/// Case runner (see module docs).
pub struct Cases {
    target: &'static str,
    passed: usize,
    failed: Vec<String>,
}

impl Cases {
    /// A runner for `target`.
    pub fn new(target: &'static str) -> Self {
        println!("PROBE target={target} tmp={}", probe_tmp().display());
        Cases {
            target,
            passed: 0,
            failed: Vec::new(),
        }
    }

    /// Run one case. `f` returns the measured summary printed for evidence.
    pub fn run(&mut self, id: &str, f: impl FnOnce() -> String) {
        match catch_unwind(AssertUnwindSafe(f)) {
            Ok(summary) => {
                self.passed += 1;
                println!("CASE {id} ok | {summary}");
            }
            Err(e) => {
                let msg = e
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_else(|| "panic".into());
                println!("CASE {id} FAIL | {msg}");
                self.failed.push(id.to_string());
            }
        }
    }

    /// Print the totals and assert a nonzero count and no failures.
    pub fn finish(self) {
        let total = self.passed + self.failed.len();
        println!("CASES {}={}", self.target, self.passed);
        println!(
            "CASES-SUMMARY target={} run={} passed={} failed={}",
            self.target,
            total,
            self.passed,
            self.failed.len()
        );
        assert!(self.passed > 0, "no cases passed");
        assert!(
            self.failed.is_empty(),
            "failed cases: {}",
            self.failed.join(", ")
        );
    }
}
