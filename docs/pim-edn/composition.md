# Mount a subgraph and link it across namespaces

A release team already has a task in its `work` namespace. Add a two-task test plan, attach it to the existing release task, and link one test task to a provenance claim in `facts`. By the end you can trace the claim back to the task and see exactly which dependency holds the release.

## Create the existing work and evidence

Start from the checkout root in Bash. The tutorial helper creates a temporary workspace, selects one Ladybug store for every command, and stops its owner at exit.

```bash
source docs/tutorial/setup.sh
w() { p --namespace work "$@"; }
f() { p --namespace facts "$@"; }
w init --app issue >/dev/null
release=$(w create 'Publish the calculator' | id)
f init --app provenance >/dev/null
claim=$(f claim-fact 'Division by zero must produce an error' | id)
```

## Describe the subgraph with local aliases

The definition selects the destination namespace and its app. `depends-on suite-run suite tests` creates an edge named `suite-run` from `suite` to `tests`. Both endpoints belong to this definition. Bind edges to pre-existing store nodes after mounting, once the new nodes have journal IDs.

```bash
cat > checks.edn <<'EDN'
(pim {:format :pim/document :version 1 :role :definition :id "checks"}
  (namespace work {:app issue}
    (issue tests {:title "Write division tests"})
    (issue suite {:title "Run the test suite"})
    (depends-on suite-run suite tests)))
EDN
p graph mount file:checks.edn --as calc-tests > mounted.json
jq -e '.data.status == "mounted" and .data.namespace == "work" and .data.edge_count == 1' mounted.json
tests=$(jq -er '.data.nodes[] | select(.mounted_alias == "calc-tests#tests") | .id' mounted.json)
suite=$(jq -er '.data.nodes[] | select(.mounted_alias == "calc-tests#suite") | .id' mounted.json)
w node show "$release" | jq -e '.data.node.props.title == "Publish the calculator"'
p graph mount file:checks.edn --as calc-tests | jq -e '.data.status == "existing"'
```

The first mount adds the nodes and their internal edge atomically. The response maps local aliases to mounted aliases and full IDs. Repeating the same definition under the same name returns the existing mount. A change to the definition's semantic content requires a fresh mount name. The two revisions can coexist, so existing links still reach their original targets. Use `p graph mounts` to inspect names and digests. [Definition mount rules](../adr/0015-definition-mounts.md)

## Connect the existing work to the mounted tasks

The source app declares each edge type and its behavior. The issue app defines `blocks` as a dependency, directed from the task waiting to the task it needs. It defines `related` as a descriptive link. Use the source namespace to add the edge. `--to-namespace` tells PIM where to resolve the target. Both namespaces must be reachable in this store. [Issue AppSpec](../../apps/issue.app.edn)

```bash
w edge add "$release" "$suite" --type blocks | jq -e '.ok'
link=$(w edge add "$tests" "$claim" --type related --to-namespace facts \
  --prop 'reason="regression evidence"' | jq -er '.data.edge.id')
w edge list "$tests" | jq -e --arg link "$link" --arg claim "$claim" \
  'any(.data.edges[]; .id == $link and .to == $claim and .type == "related")'
f edge list "$claim" --incoming | jq -e --arg link "$link" --arg task "$tests" \
  'any(.data.edges[]; .id == $link and .from == $task)'
```

An incoming lookup in `facts` finds the same edge ID as the outgoing lookup in `work`. To remove just this association, run `w edge rm "$tests" "$link"` from the source side. Both nodes survive.

## Observe the dependency chain

The evidence link lets a reviewer follow the rationale. The two `blocks` edges determine readiness. Closing the first task releases the suite. Closing the suite releases publication, even though the evidence claim is still open.

```bash
w ready | jq -e --arg t "$tests" --arg r "$release" \
  'any(.data.ready[]; .id == $t) and all(.data.ready[]; .id != $r)'
w close "$tests" >/dev/null
w ready | jq -e --arg s "$suite" 'any(.data.ready[]; .id == $s)'
w close "$suite" >/dev/null
w ready | jq -e --arg r "$release" 'any(.data.ready[]; .id == $r)'
```

## Choose a composition operation

| Starting point | Operation | Result |
| --- | --- | --- |
| A populated store and a self-contained definition | `graph mount file:checks.edn --as NAME` | Adds one named subgraph. Connect its boundary nodes to existing IDs with `edge add`. |
| A definition for a separate editable instance file | `doc instantiate DEF OUT` | Creates an instance with its own journal. |
| An instance file whose original definition has grown | `doc update INST REVISED_DEF` | Applies an additive revision keyed by aliases. |
| A complete exported Ladybug store | `graph import file:backup.edn` | Restores a complete history into a new store or verifies an exact retry. Import into a different populated store is refused. |

For runtime links between an owner task and a specific process run, see the [invocation binding decision](../adr/0016-invocation-bindings.md). For document syntax and mutation semantics, see [forms](forms.md) and [mutations](mutations.md).
