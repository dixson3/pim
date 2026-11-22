//! Pin the names and bytes of the document regression fixtures.

use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::Path;

fn hashes(root: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for sub in ["valid", "invalid", "sketch"] {
        for e in std::fs::read_dir(root.join(sub)).unwrap() {
            let p = e.unwrap().path();
            if !p.is_file() {
                continue;
            }
            let rel = format!("{sub}/{}", p.file_name().unwrap().to_str().unwrap());
            out.insert(rel, hex::encode(Sha256::digest(std::fs::read(&p).unwrap())));
        }
    }
    out
}

#[test]
fn fixtures_match_pinned_digest() {
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let local = hashes(&crate_dir.join("tests/fixtures"));
    let mut manifest = Sha256::new();
    for (name, hash) in &local {
        manifest.update(format!("{hash}  {name}\n"));
    }
    assert_eq!(
        hex::encode(manifest.finalize()),
        "fd8dc05eac6ea8d757b7ae6240ef735688ad4b87e863fe826911e118a0f2e357"
    );
    assert_eq!(local.len(), 46);
}
