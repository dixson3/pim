//! Disposable P0 probe: compare candidate Rust EDN readers on a fixed corpus.
//! Not production code. Output is a TSV-ish report on stdout.
//!
//! Usage: `pim-edn-crate-probe`            run the corpus + deep-nesting matrix
//!        `pim-edn-crate-probe deep C N`    (internal) parse N nested vectors with crate C

use std::panic;
use std::process::Command;

type R = Result<String, String>;

fn ednformat(s: &str) -> R {
    edn_format::parse_str(s)
        .map(|v| format!("{v:?}").chars().take(90).collect())
        .map_err(|e| format!("{e}"))
}
fn cljreader(s: &str) -> R {
    clojure_reader::edn::read_string(s)
        .map(|v| format!("{v:?}").chars().take(90).collect())
        .map_err(|e| format!("{e:?}"))
}
fn cljreader_cst(s: &str) -> R {
    use clojure_reader::parse::{parse, SourceReader};
    let mut r = SourceReader::new(s);
    match parse(&mut r) {
        Ok(n) => Ok(format!(
            "span={:?} leading_discards={} remaining={:?}",
            n.span,
            n.leading_discards.len(),
            r.remaining()
        )
        .chars()
        .take(140)
        .collect()),
        Err(e) => Err(format!("{e:?}")),
    }
}
fn umol(s: &str) -> R {
    umol_edn::read_string(s)
        .map(|v| format!("{v:?}").chars().take(90).collect())
        .map_err(|e| format!("{e}"))
}
fn mentat(s: &str) -> R {
    edn::parse::value(s)
        .map(|v| format!("{:?}", v.without_spans()).chars().take(90).collect())
        .map_err(|e| format!("{e}"))
}

const CRATES: &[(&str, fn(&str) -> R)] = &[
    ("edn-format", ednformat),
    ("clojure-reader", cljreader),
    ("clojure-reader/cst", cljreader_cst),
    ("umol-edn", umol),
    ("mentat_edn", mentat),
];

/// (case id, expectation per EDN spec, input)
const CASES: &[(&str, &str, &str)] = &[
    ("envelope", "accept", "(pim {:format :pim/document :version 1 :role :definition} (namespace p {:app issue} (issue research {:title \"R\"})))"),
    ("comment", "accept", "(a ; comment\n b)"),
    ("discard", "accept", "(a #_ b c)"),
    ("dup-map-key", "reject(spec: duplicate keys are an error)", "{:a 1 :a 2}"),
    ("dup-set-elem", "reject(spec)", "#{1 1}"),
    ("nil", "accept", "nil"),
    ("bool", "accept", "[true false]"),
    ("i64-max", "accept", "9223372036854775807"),
    ("i64-overflow", "accept as bigint or reject; never wrap", "9223372036854775808"),
    ("bigint-N", "accept", "1N"),
    ("bigdec-M", "accept", "1.5M"),
    ("float", "accept", "1.5e3"),
    ("ratio", "non-EDN (Clojure only)", "1/2"),
    ("inf", "non-EDN (Clojure ##Inf)", "##Inf"),
    ("nan", "non-EDN (Clojure ##NaN)", "##NaN"),
    ("char", "accept", "\\a"),
    ("char-newline", "accept", "\\newline"),
    ("char-unicode", "accept", "\\u00e9"),
    ("str-escapes", "accept", "\"a\\nb\\t\\\"c\\\\\""),
    ("str-unicode-escape", "accept (common ext.)", "\"\\u00e9\""),
    ("str-bad-escape", "reject", "\"\\q\""),
    ("str-multiline-raw", "accept", "\"line1\nline2\""),
    ("kw-ns", "accept", ":pim/document"),
    ("kw-bare-colon", "reject", ":"),
    ("kw-double-colon", "reject (auto-resolved is Clojure-only)", "::a"),
    ("sym-two-slashes", "reject", "a/b/c"),
    ("sym-slash", "accept", "/"),
    ("tag-inst", "accept (builtin)", "#inst \"2026-11-15T00:00:00Z\""),
    ("tag-uuid", "accept (builtin)", "#uuid \"f81d4fae-7dec-11d0-a765-00a0c91e6bf6\""),
    ("tag-custom", "accept syntactically (handler optional)", "#pim/document {:version 1}"),
    ("tag-no-ns", "reject (user tags need a prefix)", "#foo 1"),
    ("ns-map", "non-EDN (Clojure 1.9 #:ns{})", "#:a{:b 1}"),
    ("quote", "non-EDN reader macro", "'a"),
    ("deref", "non-EDN reader macro", "@a"),
    ("syntax-quote", "non-EDN reader macro", "`a"),
    ("regex", "non-EDN", "#\"a+\""),
    ("anon-fn", "non-EDN", "#(inc %)"),
    ("unmatched", "reject", "(a b"),
    ("extra-close", "reject", "(a))"),
    ("trailing-form", "reader-dependent (read one vs all)", "(a) (b)"),
    ("map-odd", "reject", "{:a}"),
    ("commas", "accept (whitespace)", "[1,2,,3]"),
    ("empty", "reject or nil", ""),
    ("nil-key", "accept", "{nil 1}"),
    ("bad-number", "reject", "1.2.3"),
    ("leading-plus", "accept", "+1"),
    ("octal-like", "reject? (EDN: no leading zeros)", "007"),
    ("hex", "non-EDN (Clojure 0x)", "0x10"),
];

fn deep_child(krate: &str, n: usize) {
    let s = "[".repeat(n) + &"]".repeat(n);
    let f = CRATES.iter().find(|(k, _)| *k == krate).unwrap().1;
    match f(&s) {
        Ok(_) => println!("ok"),
        Err(e) => println!("err {}", e.chars().take(80).collect::<String>()),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 3 && args[1] == "check" {
        // Read every top-level form (edn-format reads one value; loop on remainder
        // is not exposed, so use umol read_all for form counting) and report.
        for path in &args[2..] {
            let text = std::fs::read_to_string(path).unwrap();
            let forms = umol_edn::read_all(&text).map(|v| v.len()).map_err(|e| e.to_string());
            let ef = edn_format::parse_str(&text).map(|_| "ok".to_string()).map_err(|e| e.to_string());
            let cr = clojure_reader::edn::read_string(&text).map(|_| "ok".to_string()).map_err(|e| format!("{e:?}"));
            println!("{path}\tumol.read_all={forms:?}\tedn-format={ef:?}\tclojure-reader={cr:?}");
        }
        return;
    }
    if args.len() == 4 && args[1] == "deep" {
        deep_child(&args[2], args[3].parse().unwrap());
        return;
    }
    panic::set_hook(Box::new(|_| {}));
    println!("case\texpect\tcrate\tresult");
    for (id, expect, input) in CASES {
        for (k, f) in CRATES {
            let out = panic::catch_unwind(|| f(input));
            let cell = match out {
                Ok(Ok(v)) => format!("OK {v}"),
                Ok(Err(e)) => format!("ERR {e}"),
                Err(_) => "PANIC".to_string(),
            };
            println!("{id}\t{expect}\t{k}\t{}", cell.replace('\n', "\\n"));
        }
    }
    let me = std::env::current_exe().unwrap();
    for n in [100usize, 1_000, 10_000, 100_000] {
        for (k, _) in CRATES {
            let o = Command::new(&me).args(["deep", k, &n.to_string()]).output().unwrap();
            let status = o.status.code().map(|c| c.to_string()).unwrap_or_else(|| "signal(abort/stack-overflow)".into());
            println!(
                "deep-{n}\tno crash\t{k}\texit={status} {}",
                String::from_utf8_lossy(&o.stdout).trim()
            );
        }
    }
}
