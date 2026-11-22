# 0006 — Store selection and ownership

A `ladybug:` locator selects a persistent PIM store directory. For example, `--store ladybug:/tmp/team-pim` selects the store at `/tmp/team-pim`. Clients can share that directory and select their namespaces independently. A `file:` DSN locates an EDN document for app or graph interchange. [File DSN syntax](../pim-edn/README.md#file-dsns-and-graph-interchange)

The CLI searches upward for `.pim/pim.json`. Its `store`, `default_namespace` and `replica` fields control store selection, the default namespace and the writer identity. A project can keep the store alongside its files or point multiple projects at a shared directory. [Configuration and CLI examples](../../README.md)

One owner serves a persistent Ladybug store. Concurrent local clients connect to that owner, which coordinates commands and reads. Independent stores have independent owners. The directory contains the store envelope, command journal and native materialization. Preserve the journal when backing up or rebuilding a store. [Owner implementation](../../crates/pim-owner/src/owner.rs) · [Journal contract](0001-journal-is-truth.md)
