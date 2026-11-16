//! The crate-local fixtures are byte-identical copies of the plan fixtures.

use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::Path;

fn hashes(root: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for sub in ["valid", "invalid", "sketch"] {
        for e in std::fs::read_dir(root.join(sub)).unwrap() {
            let p = e.unwrap().path();
            let rel = format!("{sub}/{}", p.file_name().unwrap().to_str().unwrap());
            out.insert(rel, hex::encode(Sha256::digest(std::fs::read(&p).unwrap())));
        }
    }
    out
}

#[test]
fn fixtures_match_plan_copies() {
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let local = hashes(&crate_dir.join("tests/fixtures"));
    let plan = hashes(&crate_dir.join("../../docs/plans/edn-native-pim/fixtures"));
    assert_eq!(local, plan);
    assert_eq!(local.len(), 46);
}
