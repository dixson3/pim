# Guidance: trace a rule to its evidence

Before dispatching a release check, an orchestrator agent can give the worker the current testing rule and the evidence behind it. Start at the checkout root and use two namespaces in one store. The provenance app records why manual arithmetic checks missed a regression. The guidance app records which release rule now applies to the repository.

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

Use `recall` to find the rule to give the worker. Check the replaced rule's status and follow the `rationale` reference into the facts namespace to read the supporting claim. The reference stores the full claim ID.

```bash
g recall --scope repo
g node show "$old" | jq -e '.data.node.props.status == "superseded"'
target=$(g ref list "$rule" | jq -er '.data.refs[] | select(.role == "rationale") | .target')
f node show "$target" | jq -e '.data.node.props.statement == "The division regression escaped manual checking"'
g retire "$rule" --reason 'Release policy replaced'
g node show "$rule" | jq -e '.data.node.props.status == "retired"'
```
