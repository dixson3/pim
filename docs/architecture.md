# PIM architecture

PIM records changes to a namespaced graph. The same graph can represent tasks and dependencies, guidance and the rules it supersedes, or claims and their sources. An application defines the node kinds, relationships and commands that make sense together. For example, the issue app interprets a dependency when deciding which tasks are ready. [Application rules](adr/0003-open-kind-and-appspec.md)

A project’s JSON configuration selects its store and default namespace. A `ladybug:` locator selects the persistent store directory. The namespace selects a graph within it. A `file:` DSN identifies an EDN file for app or graph interchange. EDN documents describe graphs and application definitions and can carry an instance’s event history. [Store selection](adr/0006-storage-backends.md) · [EDN reference](pim-edn/README.md)

The CLI and native bindings use a shared Rust application runtime. For a persistent store, clients communicate with the store owner. It serializes writes, commits the command to the journal and applies it to the Ladybug graph used by readers. A later reader can tell whether the graph includes the committed command. [Journal and recovery](adr/0001-journal-is-truth.md) · [Client interfaces](adr/0010-embedding-architecture.md)

[Application tutorials](tutorial.md) · [Architecture decisions](adr/README.md)
