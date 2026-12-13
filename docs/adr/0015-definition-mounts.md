# 0015 — Definition mounts

`pim graph mount FILE --as NAME` loads a `:definition` document into its declared namespace of an existing store. `doc instantiate` always creates a separate instance, and `graph import` restores a whole journal. A mount adds one definition to a store that already holds other work, including runs of earlier revisions. The bindings expose it as `Pim.graph_mount` in Python and `Pim.graphMount` in Node ([issue #55](https://github.com/dixson3/pim/issues/55)). `pim graph mounts` lists every mount; the bindings call it `graph_mounts` and `graphMounts`. [Mount implementation](../../crates/pim-app/src/mount.rs) · [Mount lowering](../../crates/pim-document/src/lower.rs)

**Digest.** A mount is identified by `sha256`, written as lowercase hex, of the canonical JSON of the definition's semantic form, described below, with `app.hash` always present and equal to the resolved app hash. Canonical JSON sorts object keys by byte order and has no whitespace. Strings and numbers use `serde_json` encoding. The semantic form holds the format, version, role, namespace, app, nodes sorted by qualified alias (kind, authored props, declared labels), edges sorted by alias (type, endpoints, props) and refs. It excludes the header `:id` and `:doc`, comments, layout, declaration order and loader stamps. For a document that pins `:app_hash`, the digest equals its `semantic_sha256`. The mount name and source bytes do not affect it.

**Aliases.** Each node and edge alias `A` is stored as `NAME#A`. `NAME` must be a declaration alias of at most 63 characters (`^[A-Za-z][A-Za-z0-9_.-]{0,62}$`). A declaration alias inside a document may be one character longer. Declaration aliases never contain `#`, so mounted aliases of different names cannot collide with each other or with any document alias. Process keys follow the stored alias, so `run start NAME#process` starts a run and occurrences are `RUN:NAME#process/element`.

**Record.** Every mounted node carries the label `pim-mount:NAME@DIGEST`. Like aliases, the record is ordinary journal data. Replay, graph export and import preserve it unchanged. No `_config` schema changes.

**Binding rules.** In one namespace, a name maps to one digest and a digest has at most one name. A request matching an existing (name, digest) returns the existing nodes and writes nothing. Omitting `--as` returns an already mounted digest under its name, or uses `<id>.<first 12 hex of the digest>`. When the header `:id` is absent, is not an alias or is longer than 51 characters, the default is `mount.<first 12 hex of the digest>`. These conflicts return `mount_conflict` (envelope `conflict`) before any write:

- The name is already bound to another digest.
- The digest is mounted under another explicitly requested name.
- A live entity already uses the `NAME#` prefix, or an existing mount lacks any of its planned aliases or labels.
- The namespace is bound to an app other than the one the definition resolves to, or is unbound and holds nodes stamped by another app.
- The namespace has more than one active binding.
- `--as` is omitted and the digest is already recorded under several names.

A mount is one command. Binding an unbound namespace to the definition's app and creating every node, label, edge and ref commit together or not at all. Raw mode is refused. A mount creates only new nodes and the edges between them through the guarded apply used by generic verbs. Earlier revisions and runs remain unchanged, so a run started from one revision keeps its pinned `definition_sha256` after another revision is mounted.

Validated writes reserve `pim-mount:` labels and mounted aliases (`pim-alias:NAME#A`) for `graph mount`. Generic verbs and app commands refuse attempts to add or remove them with `invalid_args` and a `reserved_label:` message prefix. Raw writes bypass this check. If a raw edit removes some of a mount's records, remounting reports damage when the remaining records identify the mount. Removing all mount labels can make the mount undiscoverable. A remount checks the expected aliases and labels, so an `existing` result does not certify the current node properties.
