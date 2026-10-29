//! `pim-regression`: bootstrap / certify entry point.
//!
//! Exit codes: 0 success; 1 measured mismatch / nonconformance; 2
//! infrastructure, inconclusive or unusable evidence (including bad usage).
//! There is deliberately no option naming a store: every store lives in a
//! scratch root this process creates and removes.

use std::path::PathBuf;
use std::process::ExitCode;

use pim_regression::loader::Corpus;
use pim_regression::result::{Report, certify};
use pim_regression::{RunOptions, bootstrap};

const USAGE: &str = "usage:
  pim-regression bootstrap --corpus DIR --report FILE --code-revision SHA [--pim-bin PATH] [--facade-receipt FILE]
  pim-regression certify --corpus DIR --report FILE --profile NAME --code-revision SHA";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(code) => ExitCode::from(code),
        Err(msg) => {
            eprintln!("pim-regression: {msg}\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn parse(args: &[String], allowed: &[&str]) -> Result<std::collections::BTreeMap<String, String>, String> {
    let mut out = std::collections::BTreeMap::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let key = a.strip_prefix("--").ok_or_else(|| format!("unexpected argument {a:?}"))?;
        if !allowed.contains(&key) {
            return Err(format!("unknown option --{key}"));
        }
        let v = it.next().ok_or_else(|| format!("--{key} needs a value"))?;
        if out.insert(key.to_string(), v.clone()).is_some() {
            return Err(format!("--{key} given twice"));
        }
    }
    Ok(out)
}

fn need<'a>(m: &'a std::collections::BTreeMap<String, String>, k: &str) -> Result<&'a String, String> {
    m.get(k).ok_or_else(|| format!("--{k} is required"))
}

fn run(args: &[String]) -> Result<u8, String> {
    let (cmd, rest) = args.split_first().ok_or("no command")?;
    match cmd.as_str() {
        "bootstrap" => {
            let m = parse(rest, &["corpus", "report", "code-revision", "pim-bin", "facade-receipt"])?;
            let report_path = PathBuf::from(need(&m, "report")?);
            if report_path.is_dir() {
                return Err("--report must be a file path, not a directory".into());
            }
            let opts = RunOptions {
                code_revision: need(&m, "code-revision")?.clone(),
                scratch_parent: None,
                pim_bin: m.get("pim-bin").map(PathBuf::from),
                facade_receipt: m.get("facade-receipt").map(PathBuf::from),
            };
            let report = match bootstrap(&PathBuf::from(need(&m, "corpus")?), &opts) {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("pim-regression: corpus refused or run failed: {e}");
                    return Ok(2);
                }
            };
            let text = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
            std::fs::write(&report_path, text + "\n").map_err(|e| format!("{}: {e}", report_path.display()))?;
            let t = &report.totals;
            println!(
                "bootstrap exit={} cells={} mandatory={}/{} mismatches={} semantic={:?} execution={:?}",
                report.bootstrap.exit, t.cells, t.mandatory_evaluated, t.mandatory, t.expectation_mismatches, t.semantic, t.execution
            );
            for r in &report.bootstrap.reasons {
                println!("  - {r}");
            }
            Ok(report.bootstrap.exit as u8)
        }
        "certify" => {
            let m = parse(rest, &["corpus", "report", "profile", "code-revision"])?;
            let corpus = match Corpus::load(&PathBuf::from(need(&m, "corpus")?)) {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("pim-regression: corpus refused: {e}");
                    return Ok(2);
                }
            };
            let text = match std::fs::read_to_string(need(&m, "report")?) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("pim-regression: report unreadable: {e}");
                    return Ok(2);
                }
            };
            let report: Report = match serde_json::from_str(&text) {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("pim-regression: report malformed: {e}");
                    return Ok(2);
                }
            };
            let v = certify(&corpus, &report, need(&m, "profile")?, need(&m, "code-revision")?, false);
            println!("certify exit={}", v.exit);
            for r in &v.reasons {
                println!("  - {r}");
            }
            Ok(v.exit as u8)
        }
        "capture-stream" => {
            // Authoring aid: capture the valid P1/P2/X1 stream from real
            // writers. The output is then pinned in the manifest.
            let m = parse(rest, &["corpus", "out-dir"])?;
            let corpus = Corpus::load(&PathBuf::from(need(&m, "corpus")?)).map_err(|e| e.to_string())?;
            let scratch = pim_regression::scratch::Scratch::new(None).map_err(|e| e.to_string())?;
            pim_regression::replay::capture(&corpus, &scratch, &PathBuf::from(need(&m, "out-dir")?)).map_err(|e| e.0)?;
            scratch.close().map_err(|e| e.to_string())?;
            println!("captured");
            Ok(0)
        }
        other => Err(format!("unknown command {other:?}")),
    }
}
