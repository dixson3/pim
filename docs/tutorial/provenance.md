# Provenance: review a claim against its evidence

Start at the checkout root. Record where an observation came from, then attach it to a claim. `id` extracts the created node's full ID from the CLI JSON envelope.

```bash
source docs/tutorial/setup.sh
f() { p --namespace facts "$@"; }
f init --app "$(app_file provenance)"
source_id=$(f node create --kind source --prop-str 'title=Calculator acceptance run' --label source:code | id)
claim=$(f claim-fact 'Addition returns nine for six plus three' --source "$source_id" | id)
evidence=$(f support "$claim" 'Observed 6 + 3 = 9' --confidence 0.95 --evidence observation | id)
f edge list "$claim"
f edge list "$claim" --incoming
f pending | jq -e --arg c "$claim" 'all(.data.ready[]; .id != $c)'
```

The outgoing `cites` edge identifies the source. The incoming `supports` edge carries the confidence and holds the claim while the evidence is open. After checking the observation, close the evidence and accept the claim.

```bash
f node close "$evidence"
f pending | jq -e --arg c "$claim" 'any(.data.ready[]; .id == $c)'
f node update "$claim" --status accepted
f node show "$claim" | jq -e '.data.node.props.status == "accepted"'
```

The [calculator review](../../examples/calculator/README.md) records a real test worker's results as evidence and attaches a reference to the exact successful process attempt.
