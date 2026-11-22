//! Mount lowering (ADR 0015): [`pim_document::mount_plan`] and
//! [`pim_document::mount_digest`].
//!
//! Author: James Dixson (`dixson3`). License: MIT.

use pim_document::profile::{ALIAS_LABEL_PREFIX, EDGE_ALIAS_PROP};
use pim_document::{AppCatalog, compile_definition, mount_digest, mount_plan};

const PUBLICATION: &str = include_str!("../../../docs/tutorial/publication.edn");

#[test]
fn mount_plan_prefixes_every_alias_and_labels_every_node() {
    let c = compile_definition(PUBLICATION.as_bytes(), &AppCatalog::embedded()).unwrap();
    let digest = mount_digest(&c.definition);
    let plain = c.plan("a");
    let p = mount_plan(&c.definition, "rev1", &digest, "a");
    assert_eq!(p.creates.len(), plain.creates.len());
    assert_eq!(p.edges.len(), plain.edges.len());
    assert_eq!(p.labels.len(), plain.labels.len() + p.creates.len());
    for (m, o) in p.creates.iter().zip(&plain.creates) {
        assert_eq!(m.alias, format!("rev1#{}", o.alias));
        assert_eq!(m.props, o.props);
    }
    for (i, c) in p.creates.iter().enumerate() {
        let labels: Vec<&str> = p
            .labels
            .iter()
            .filter(|l| l.node == i)
            .map(|l| l.label.as_str())
            .collect();
        assert!(labels.contains(&format!("{ALIAS_LABEL_PREFIX}{}", c.alias).as_str()));
        assert!(labels.contains(&format!("pim-mount:rev1@{digest}").as_str()));
    }
    for (m, o) in p.edges.iter().zip(&plain.edges) {
        assert_eq!(m.alias, format!("rev1#{}", o.alias));
        assert_eq!(m.props[EDGE_ALIAS_PROP], m.alias.as_str());
        assert_eq!((m.from, m.to), (o.from, o.to));
    }
    assert!(p.alias_index.contains_key("rev1#publish/inspect"));
    // Labels stay in canonical (node, label) order.
    assert!(
        p.labels
            .windows(2)
            .all(|w| (w[0].node, &w[0].label) <= (w[1].node, &w[1].label))
    );
}

#[test]
fn mount_digest_pins_the_resolved_app() {
    let c = compile_definition(PUBLICATION.as_bytes(), &AppCatalog::embedded()).unwrap();
    let digest = mount_digest(&c.definition);
    assert!(!c.definition.app.pinned);
    assert_ne!(
        digest, c.semantic_hash,
        "unpinned semantic hash omits the app hash"
    );
    let pinned = PUBLICATION.replace(
        "{:app process}",
        &format!("{{:app process :app_hash \"{}\"}}", c.definition.app.hash),
    );
    let p = compile_definition(pinned.as_bytes(), &AppCatalog::embedded()).unwrap();
    assert_eq!(mount_digest(&p.definition), digest);
    assert_eq!(p.semantic_hash, digest);
}
