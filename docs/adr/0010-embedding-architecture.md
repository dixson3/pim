# 0010 — Client interfaces

The CLI, Node addon and Python extension call the Rust application runtime for store selection, namespace binding, graph operations and app commands. App-specific command names come from the selected spec. `pim --json prime` reports the active selection and command surface. The CLI returns structured command results with `--json`. [Runtime](../../crates/pim-app/) · [CLI](../../crates/pim-cli/)

Native clients can pass the same persistent store locator and namespace as the CLI. App rules and durable command handling are shared across entry points. An external executor claims work, performs its side effect and reports the outcome through the app. [Node binding](../../crates/pim-node/README.md) · [Python binding](../../crates/pim-py/README.md)
