# Consumer contract: verify, submit, replay and recover

A consumer checks the contract before it uses a store. Submit every result with its attempt. Recover an export without disturbing the original store. [ADR 0020](../adr/0020-consumer-contract.md) describes the contract version policy.

Start at the checkout root in a fresh shell. Require contract version 1 and the capabilities this tutorial uses, then mount the review round from [review-rounds.edn](review-rounds.edn) into a new store.

```bash
source docs/tutorial/setup.sh
"$PIM" --json capabilities --require-contract 1 --require attempt_identity --require offline_inspection --require invoke@2 | jq -e '.data.contract.version == 1'
p init --app issue > /dev/null
p graph mount "$ROOT/docs/tutorial/review-rounds.edn" --as rv | jq -e '.data.status == "mounted"'
r() { p --namespace reviews run "$@"; }
run=$(r start 'rv#round' | jq -er '.data.run')
occ="$run:rv#round/review"
attempt=$(r claim "$occ" --by alice | jq -er '.data.attempt')
```

Submit the review with its attempt. The response carries an acknowledgement with the result's digest. Resending the same result returns the same acknowledgement and writes nothing. A different result for the same attempt is refused.

```bash
digest=$(r complete "$occ" --attempt "$attempt" --by alice --outputs '{"verdict":"accept"}' | jq -er '.data.ack.result_sha256')
r complete "$occ" --attempt "$attempt" --by alice --outputs '{"verdict":"accept"}' --result-sha256 "$digest" | jq -e '.data.replayed and .data.ack.result_sha256 == $d' --arg d "$digest"
! r complete "$occ" --attempt "$attempt" --by alice --outputs '{"verdict":"revise"}' > conflict.json
jq -e '.error.message | contains("result_conflict")' conflict.json
```

Export the store and inspect the export offline. The offline store answers reads without an owner and refuses writes. Fork the export into a second store with a fresh identity, which can run next to the original.

```bash
p graph export file:contract.graph.edn | jq -e '.ok'
"$PIM" --json --store offline:contract.graph.edn --namespace reviews run show "$run" | jq -e '.data.outcome.outcome == "succeeded" and .data.outcome.outputs.verdict.value == "accept"'
! "$PIM" --json --store offline:contract.graph.edn --namespace reviews run start 'rv#round' > readonly.json
jq -e '.error.message | contains("read_only")' readonly.json
"$PIM" --json --store "ladybug:$WORK/fork" graph import file:contract.graph.edn --fork | jq -e '.data.forked'
"$PIM" --json --store "ladybug:$WORK/fork" --namespace reviews run show "$run" | jq -e '.data.outcome.outcome == "succeeded"'
"$PIM" --json owner stop --store-dir "$WORK/fork" --wait-ms 5000 > /dev/null
```
