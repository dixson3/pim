//! Disposable P0 probe: what serde_json 1.0.154 (default features, as unified in
//! this workspace) and pim_core::model::canonical_json emit for numbers, and
//! whether text -> f64 round-trips via serde_json and via std `str::parse`.

use pim_core::model::canonical_json;
use serde_json::{Value, json};

fn canon(v: &Value) -> String {
    let mut s = String::new();
    canonical_json(v, &mut s);
    s
}

fn main() {
    let floats = [1.0f64, -0.0, 0.0, 0.1, 1e300, 5e-324, 1e16, 1e15, 123456.0, 1.5e-7, -2.5, f64::MAX, f64::MIN_POSITIVE];
    println!("value\tcanonical_json\tserde_json::from_str bit-equal\tstd parse bit-equal\tre-read is f64");
    for f in floats {
        let v = json!(f);
        let t = canon(&v);
        let back: Value = serde_json::from_str(&t).unwrap();
        let sj = back.as_f64().map(|b| b.to_bits() == f.to_bits()).unwrap_or(false);
        let sp = t.parse::<f64>().map(|b| b.to_bits() == f.to_bits()).unwrap_or(false);
        println!("{f:e}\t{t}\t{sj}\t{sp}\t{}", back.is_f64());
    }
    for (name, v) in [("i64::MIN", json!(i64::MIN)), ("i64::MAX", json!(i64::MAX)), ("u64::MAX", json!(u64::MAX)), ("3i64", json!(3i64))] {
        let t = canon(&v);
        let back: Value = serde_json::from_str(&t).unwrap();
        println!("{name}\t{t}\tvalue-equal={}\tis_i64={} is_u64={}", back == v, back.is_i64(), back.is_u64());
    }
    println!("Value::from(3i64) == from_str(\"3\"): {}", json!(3i64) == serde_json::from_str::<Value>("3").unwrap());
    println!("Value -0.0 == 0.0 (Number eq): {}  canonical texts: {} vs {}", json!(-0.0f64) == json!(0.0f64), canon(&json!(-0.0f64)), canon(&json!(0.0f64)));
    // Rare-inaccuracy check of serde_json's default float parser vs std over random bit patterns.
    let (mut x, mut n, mut sj_bad, mut std_bad) = (0x9E3779B97F4A7C15u64, 0u64, 0u64, 0u64);
    let mut first_bad = None;
    while n < 2_000_000 {
        x ^= x << 13; x ^= x >> 7; x ^= x << 17;
        let f = f64::from_bits(x);
        if !f.is_finite() { continue; }
        n += 1;
        let t = canon(&json!(f));
        if serde_json::from_str::<f64>(&t).unwrap().to_bits() != f.to_bits() { sj_bad += 1; first_bad.get_or_insert(t.clone()); }
        if t.parse::<f64>().unwrap().to_bits() != f.to_bits() { std_bad += 1; }
    }
    println!("random finite f64 n={n}: serde_json(default) re-parse mismatches={sj_bad} first={first_bad:?}; std parse mismatches={std_bad}");
}
