# Bundled apps

The `*.app.edn` files in this directory are the **only authoritative
definitions** of PIM's built-in AppSpecs:

| file | app | role |
|------|-----|------|
| `issue.app.edn` | `issue` | public: `pim init --app issue` |
| `guidance.app.edn` | `guidance` | public |
| `provenance.app.edn` | `provenance` | public |
| `process.app.edn` | `process` | public |
| `_config.app.edn` | `_config` | internal: the metadata storage and binding rules of the reserved `_config` namespace (kinds `appspec`, `binding`, `settings`, `namespace` and their required props); not a schema for every AppSpec field |

They are embedded byte-exact by `pim-document` (`crates/pim-document/src/bundled.rs`),
the single embedding point; `pim-app` (`init::shipped`, `config::config_spec`), the
embedded document catalog (`AppCatalog::embedded`) and the bindings all read them
from there. Each is compiled once, with the existing EDN app-definition compiler, to
canonical AppSpec TOML. That TOML is what is imported, stored and hashed: an app's
identity is `blake2b-256` of the compiled TOML bytes (ADR 0012). Nothing else about
AppSpecs changes.

Each file is the canonical export of its spec (`export_app_definition`), so it has
no comments; it is regenerated, not hand-formatted. The bundled EDN files are MIT,
© James Dixson, under the repository `LICENSE`; their design notes are kept in the
original TOML files under `compat/`.

## `compat/`

`compat/*.toml` are the **pre-EDN TOML inputs**, kept byte-exact only as
compatibility and regression fixtures. They are never loaded as defaults. They hold:

- the historical shipped hashes (for example `issue` = `6756aa8d…`) that existing
  stores, instances and fixtures were pinned to;
- the design comments of the original TOML files;
- `_config.toml`, the former built-in `CONFIG_SPEC_TOML` text.

Explicit TOML input remains supported (`pim app import X.toml`, `pim init --app X.toml`,
`--app-file X.toml`, `AppSpec::from_toml`). `pim-rules-probe` and the `pim-core` spec
tests read `compat/provenance.toml` and the other TOML documents directly, because
they cannot depend on the EDN compiler.

## Historical hashes

The shipped hashes changed when the defaults moved to EDN. Existing stores and
instance files are unaffected: they carry their own stored AppSpec bytes and hashes,
which stay authoritative when reopened.

A definition document pinned to a historical raw-TOML hash, for example
`{:app issue :app_hash "6756aa8d…"}`, fails with `app_hash_mismatch` against the
defaults. To resolve it, supply the old document explicitly with
`--app-file apps/compat/issue.toml` (or the original TOML file). Likewise,
`--app issue@6756aa8d…` matches only a namespace bound to that document.

## Validate

```sh
cargo test -p pim-document --test appdef bundled_edn_defaults_equal_the_previous_toml
cargo test -p pim-document --lib bundled
target/debug/pim doc app-compile apps/issue.app.edn   # canonical TOML + app_hash
```

The `appdef` test checks that each file compiles to the same typed AppSpec as its
`compat/` TOML, that it is that spec's canonical export, and that its hash is the
hash of the compiled TOML.

## Change or regenerate

Edit the `.app.edn` file directly. To regenerate one from a TOML spec:

```sh
target/debug/pim doc app-export SPEC.toml --out apps/NAME.app.edn
```

`app-export --out` currently leaves an empty `NAME.app.edn.lock` file next to the
output. Delete it.

A change to a bundled file changes that app's shipped hash. Stores keep the bytes they
imported, so they are unaffected. Fresh `pim init` uses the new hash. Update every pin
of a shipped hash deliberately, including the H0 corpus (`tests/regression/gen-corpus.py`).
