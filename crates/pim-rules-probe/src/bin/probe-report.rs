//! Print the rule x engine matrix and rule-source LOC (non-blank,
//! non-comment lines). Build with `--all-features` for all three columns.

use std::collections::BTreeSet;

use pim_rules_probe::{
    PROVENANCE_TOML, RULES, base_facts, engines, expected_derived, probes, run_engine, run_toml,
};

fn loc(text: &str, comment: &str) -> usize {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with(comment))
        .count()
}

fn idx(r: &str) -> usize {
    RULES.iter().position(|(id, _)| *id == r).unwrap()
}

fn main() {
    let engines = engines();
    let mut cols = vec!["toml".to_string()];
    cols.extend(engines.iter().map(|e| e.name().to_string()));

    // rule -> engine -> (passed, total)
    let mut table: Vec<(String, Vec<(usize, usize)>)> = RULES
        .iter()
        .map(|(id, _)| (id.to_string(), vec![(0, 0); cols.len()]))
        .collect();
    for p in probes() {
        let Some(rule) = p.expect else { continue };
        let want: BTreeSet<String> = BTreeSet::from([rule.to_string()]);
        let i = idx(rule);
        let toml = run_toml(&p) == want;
        table[i].1[0].1 += 1;
        table[i].1[0].0 += usize::from(toml);
        for (j, e) in engines.iter().enumerate() {
            table[i].1[j + 1].1 += 1;
            table[i].1[j + 1].0 += usize::from(run_engine(e.as_ref(), &p) == want);
        }
    }
    let p9 = idx("P9");
    table[p9].1[0] = (0, 1);
    for (j, e) in engines.iter().enumerate() {
        table[p9].1[j + 1] = (
            usize::from(e.derive(&base_facts()) == expected_derived()),
            1,
        );
    }

    println!("| rule | {} |", cols.join(" | "));
    println!("| :-- |{}", " :-: |".repeat(cols.len()));
    for ((id, cells), (_, desc)) in table.iter().zip(RULES) {
        let cells: Vec<String> = cells
            .iter()
            .map(|(ok, n)| {
                if ok == n {
                    format!("yes {ok}/{n}")
                } else {
                    format!("NO {ok}/{n}")
                }
            })
            .collect();
        println!("| {id} {desc} | {} |", cells.join(" | "));
    }

    let ascent_src = include_str!("../ascent_engine.rs");
    let begin = ascent_src.find("\n// RULES BEGIN\n").unwrap();
    let end = ascent_src.find("\n// RULES END\n").unwrap();
    let rhai_src = include_str!("../../rules/provenance.rhai");
    println!();
    println!("rule-source LOC (non-blank, non-comment):");
    println!(
        "  toml   apps/provenance.toml              {}",
        loc(PROVENANCE_TOML, "#")
    );
    println!(
        "  ascent src/ascent_engine.rs (rules block) {}",
        loc(&ascent_src[begin..end], "//")
    );
    println!(
        "  rhai   rules/provenance.rhai             {}",
        loc(rhai_src, "//")
    );

    // Evaluation cost over the base graph (9 nodes, 7 edges).
    let facts = base_facts();
    println!();
    println!("eval cost (violations + derive on the base graph, mean of 200):");
    for e in &engines {
        let t = std::time::Instant::now();
        for _ in 0..200 {
            std::hint::black_box(e.violations(&facts));
            std::hint::black_box(e.derive(&facts));
        }
        println!(
            "  {:7}{:>8.1} us",
            e.name(),
            t.elapsed().as_secs_f64() * 1e6 / 200.0
        );
    }
}
