# Guidance: trace a rule to its evidence

Start at the checkout root. Use two namespaces in the same store. The provenance app records the claim and the guidance app records which rule currently applies to this repository.

```bash
source docs/tutorial/setup.sh
g() { p --namespace rules "$@"; }
f() { p --namespace facts "$@"; }
g init --app "$(app_file guidance)"
f init --app "$(app_file provenance)"
claim=$(f claim-fact 'The division regression escaped manual checking' | id)
e=$(f support "$claim" 'An arithmetic test reproduced the regression' --evidence experiment | id)
f node close "$e"
f node update "$claim" --status accepted
old=$(g remember 'Check arithmetic manually' --scope repo --strength should | id)
rule=$(g remember 'Run arithmetic tests before release' --scope repo --strength must --supersedes "$old" | id)
g ref add "$rule" --kind node --target "$claim" --role rationale
```

Recall the active rules, check the replaced rule's status and follow the rationale reference to its source namespace. The reference stores the full claim ID.

```bash
g recall --scope repo
g node show "$old" | jq -e '.data.node.props.status == "superseded"'
target=$(g ref list "$rule" | jq -er '.data.refs[] | select(.role == "rationale") | .target')
f node show "$target" | jq -e '.data.node.props.statement == "The division regression escaped manual checking"'
g retire "$rule" --reason 'Release policy replaced'
g node show "$rule" | jq -e '.data.node.props.status == "retired"'
```
