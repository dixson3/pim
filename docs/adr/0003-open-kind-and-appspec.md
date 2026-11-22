# 0003 — Apps and graph operations

A namespace binds to an AppSpec. The reserved `_config` namespace records the stored spec and binding so clients reopening the store can recover its interpretation. App-governed node creation stamps the app name and spec hash. Shipped app sources are EDN. Their compiled AppSpec bytes determine the stored hash. [App definitions](../../apps/)

Nodes carry a kind, properties and labels. Edges have identity, endpoints, a kind and properties. App rules constrain valid graph writes and transitions. Generic graph commands operate on that shared model. The bound app adds named command templates and can enable built-in operations such as readiness, gate inspection and gate resolution. This lets issue tracking use dependency and gate rules while provenance uses evidence relationships. [Issue app](../../apps/issue.app.edn) · [Provenance app](../../apps/provenance.app.edn)

A formula describes a reusable graph of work. Pouring it with parameters creates concrete nodes and links. A process definition can also describe a review with bounded rework. Its run records each attempt so consumers can recover the current state. [Formula implementation](../../crates/pim-formula/) · [EDN reference](../pim-edn/README.md)
