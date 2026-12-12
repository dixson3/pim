# Consumer contract: verify, submit, replay and recover

An orchestrator agent can lose its connection after a reviewer finishes. To resume, it needs to know whether PIM recorded the verdict for that particular attempt. This exercise checks which operations the client supports, submits a verdict twice and inspects the recorded result in a recovered copy. [Consumer contract and version policy](../adr/0020-consumer-contract.md)

Start at the checkout root in a fresh shell. Require contract version 3 and the capabilities this tutorial uses, then mount the review round from [review-rounds.edn](review-rounds.edn) into a new store.

```bash
source docs/tutorial/setup.sh
"$PIM" --json capabilities --require-contract 3 --require attempt_identity@2 --require offline_inspection --require invoke@2 | jq -e '.data.contract | .version == 3 and .compatible == [3]'
p init --app issue > /dev/null
p graph mount "$ROOT/docs/tutorial/review-rounds.edn" --as rv | jq -e '.data.status == "mounted"'
r() { p --namespace reviews run "$@"; }
run=$(r start 'rv#round' | jq -er '.data.run')
occ="$run:rv#round/review"
attempt=$(r claim "$occ" --by alice | jq -er '.data.attempt')
```

Keep the attempt ID returned by the claim. In an integration the orchestrator gives the reviewer agent the revision and criteria, then collects its report. Here you supply a sample `accept` report with that attempt ID. The response carries an acknowledgement with the result's digest. Resending the same result returns the same acknowledgement and writes nothing. A different result for the same attempt is refused.

```bash
digest=$(r complete "$occ" --attempt "$attempt" --by alice --outputs '{"verdict":"accept"}' | jq -er '.data.ack.result_sha256')
r complete "$occ" --attempt "$attempt" --by alice --outputs '{"verdict":"accept"}' --result-sha256 "$digest" | jq -e '.data.replayed and .data.ack.result_sha256 == $d' --arg d "$digest"
! r complete "$occ" --attempt "$attempt" --by alice --outputs '{"verdict":"revise"}' > conflict.json
jq -e '.error.code == "conflict" and .error.details.contract_code == "result_conflict"' conflict.json
```

Export the store and inspect the export offline. The offline store answers reads without an owner and refuses writes. Fork the export into a second store with a fresh identity, which can run next to the original.

```bash
p graph export file:contract.graph.edn | jq -e '.ok'
"$PIM" --json --store offline:contract.graph.edn --namespace reviews run show "$run" | jq -e '.data.outcome.outcome == "succeeded" and .data.outcome.outputs.verdict.value == "accept"'
! "$PIM" --json --store offline:contract.graph.edn --namespace reviews run start 'rv#round' > readonly.json
jq -e '.error.message | contains("read_only")' readonly.json
"$PIM" --json --store "edn:$WORK/fork.edn" graph import file:contract.graph.edn --fork | jq -e '.data.forked'
"$PIM" --json --store "edn:$WORK/fork.edn" --namespace reviews run show "$run" | jq -e '.data.outcome.outcome == "succeeded"'
```
