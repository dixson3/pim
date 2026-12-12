#!/usr/bin/env bash
set -euo pipefail

examples=$(cd "$(dirname "$0")" && pwd -P)
root=$(cd "$examples/../.." && pwd -P)
if [[ -n ${PIM_BIN:-} ]]; then
  pim_bin=$(command -v "$PIM_BIN")
  pim_bin=$(cd "$(dirname "$pim_bin")" && pwd -P)/$(basename "$pim_bin")
else
  cd "$root"
  cargo build --locked -p pim-cli --bin pim
  target_dir=$(cargo metadata --format-version 1 --no-deps | jq -er '.target_directory')
  pim_bin="$target_dir/debug/pim"
fi
work=$(mktemp -d)
printf 'Temporary stores: %s\n' "$work"
cd "$work"
p() { "$pim_bin" --json --store "edn:$store" --namespace reviews "$@"; }
doc() { "$pim_bin" --json doc "$@"; }

# Minimum handoffs for these examples, independent of the declarations under test.
# The left side is the fixture's required input set, the right side its outputs.
fixture_ports() {
  case "$1/$2" in
    plan-review/draft)       ports='review_brief candidate_plan|revision' ;;
    plan-review/review)      ports='review_brief revision|review_findings' ;;
    plan-review/conformance) ports='review_brief revision review_findings|route conformance_report' ;;
    plan-review/correct)     ports='review_brief revision review_findings conformance_report|replacement_revision disposition' ;;
    plan-review/red-team)    ports='review_brief revision|challenge_report' ;;
    plan-review/decision)    ports='review_brief revision review_findings conformance_report challenge_report|route decision_record' ;;
    plan-review/rework)      ports='review_brief revision review_findings conformance_report challenge_report decision_record|replacement_revision disposition' ;;
    code-review/draft)       ports='candidate request|revision base diff intent checks' ;;
    code-review/conformance) ports='revision diff checks|route evidence' ;;
    code-review/correct)     ports='revision checks evidence|replacement_revision disposition evidence' ;;
    code-review/review)      ports='revision diff intent evidence|findings' ;;
    code-review/red-team)    ports='revision diff intent evidence|independent_findings' ;;
    code-review/decision)    ports='revision diff intent evidence findings independent_findings|route decision_record' ;;
    code-review/rework)      ports='revision decision_record findings independent_findings|replacement_revision disposition evidence' ;;
    prosevoice/preflight)    ports='request project|brief voice audience persona' ;;
    prosevoice/draft)        ports='brief voice audience|revision draft_report' ;;
    prosevoice/conformance)  ports='brief revision draft_report|route conformance_report' ;;
    prosevoice/correct)      ports='revision brief conformance_report|replacement_revision disposition' ;;
    prosevoice/review)       ports='revision brief draft_report|review_report' ;;
    prosevoice/red-team)     ports='revision persona|argument_report cold_read' ;;
    prosevoice/premise-pair) ports='revision brief|pair_report' ;;
    prosevoice/ready)        ports='revision brief review_report argument_report cold_read pair_report|ready_report' ;;
    prosevoice/decision)     ports='revision brief ready_report|route decision_record' ;;
    prosevoice/rework)       ports='revision decision_record brief ready_report|replacement_revision disposition' ;;
    *) printf 'Missing fixture for %s/%s\n' "$1" "$2" >&2; return 1 ;;
  esac
}

# Resolve the actual claim back to its start-time snapshot and compare every
# definition property to the mounted node and an independent document instance.
check_packet() {
  local occurrence=$1 ready=$2 run=$3 step=$4 ports=$5 packet mounted
  packet=$(p node show "$occurrence" | jq -cef "$examples/task-packet.jq")
  mounted=$(p node show "$(jq -er '.element_id' <<<"$ready")" | jq -ec '.data.node')
  jq -ecn --argjson packet "$packet" --argjson mounted "$mounted" --argjson ready "$ready" \
    --arg run "$run" --arg occ "$occurrence" --arg ports "$ports" --slurpfile source "$refs/$step.json" '
    def text: type == "string" and test("\\S");
    def authored: del(.app, .app_hash, .status);
    def references: (.refs // []) | map(del(.id)) | sort;
    def contract($keys):
      type == "object" and
      ([to_entries[] | select(.value.required == true) | .key] | sort) == ($keys | sort) and
      all(to_entries[]; (.key | text) and (.value.description | text) and
          (.value.type | text) and (.value.required | type == "boolean"));
    ($ports | split("|") | map(split(" "))) as [$inputs, $outputs] |
    $packet.definition as $d |
    if ($packet.run == $run and $packet.occurrence == $occ and $packet.status == "running" and
        $packet.element == $ready.element and $packet.element_id == $ready.element_id and
        $mounted.id == $packet.element_id and $mounted.kind == "task" and
        $d == ($source[0].props | authored) and $d == ($mounted.props | authored) and
        ($source[0] | references) == ($mounted | references) and
        $d.executor == $ready.executor and ($d.executor.role | text) and
        ($d.instructions | text) and $d.instructions != $d.title and
        ($d.inputs | contract($inputs)) and ($d.outputs | contract($outputs)))
    then $d else error("task packet or required fields differ for \($ready.element)") end'
}

walk() {
  local name=$1 path=$2 process="$1#$1" run step row occurrence actor attempt definition
  local available inputs outputs result ports end=approved outcome=succeeded check=pass decision=approve
  local -a steps=()
  # Only the host can supply the initial inputs. Subsequent handoffs come
  # from successfully completed tasks in this run. Optional inputs are omitted.
  case $name in
    plan-review) available='{"review_brief":"Fixture request to review a sample plan","candidate_plan":"Fixture candidate plan v1"}' ;;
    code-review) available='{"request":"Fixture request to review a sample change","candidate":"Fixture candidate v1 against fixture base v0"}' ;;
    prosevoice)  available='{"request":"Fixture request to review a sample essay","project":"Fixture editorial project"}'; steps+=(preflight) ;;
  esac
  steps+=(draft)
  if [[ $name == plan-review ]]; then steps+=(review); fi
  steps+=(conformance conformance-gate)
  if [[ $path == incomplete ]]; then
    check=revise; end=incomplete; outcome=exception
    steps+=(correct)
  else
    if [[ $name != plan-review ]]; then steps+=(review); fi
    steps+=(red-team)
    if [[ $name == prosevoice ]]; then steps+=(premise-pair ready); fi
    steps+=(decision decision-gate)
    if [[ $path == revise ]]; then
      decision=revise; end=revision-required; outcome=exception
      steps+=(rework)
    fi
  fi

  run=$(p run start "$process" | jq -er '.data.run')
  for step in "${steps[@]}"; do
    row=$(p run ready "$run" | jq -ec --arg key "$process/$step" '
      .data.actionable | if length == 1 and .[0].element == $key then .[0]
      else error("expected only \($key) to be actionable") end')
    occurrence=$(jq -er '.occurrence' <<<"$row")
    actor=fixture-$(jq -er '.executor.role // "router"' <<<"$row")
    attempt=$(p run claim "$occurrence" --by "$actor" | jq -er --arg occ "$occurrence" '
      .data | select(.occurrence == $occ and .status == "running") | .attempt')
    if [[ $step == *-gate ]]; then
      p run complete "$occurrence" --attempt "$attempt" --by "$actor" | jq -e '.ok' >/dev/null
      continue
    fi
    fixture_ports "$name" "$step"
    definition=$(check_packet "$occurrence" "$row" "$run" "$step" "$ports")
    inputs=$(jq -nce --argjson schema "$definition" --argjson available "$available" '
      reduce ($schema.inputs | to_entries[] | select(.value.required)) as $port ({};
        $available[$port.key] as $v | if ($v | type) == $port.value.type and ($v | length) > 0
        then .[$port.key] = $v else error("missing or mistyped fixture input \($port.key)") end)')
    # Route tokens exercise the real gateways. Evidence, reviews and human
    # decisions are explicitly synthetic text, never links to invented records.
    outputs=$(jq -nce --argjson schema "$definition" --arg scenario "$name/$path" --arg step "$step" \
      --arg check "$check" --arg decision "$decision" '
      reduce ($schema.outputs | to_entries[] | select(.value.required)) as $port ({};
        (if $port.key == "route" then (if $step == "conformance" then $check else $decision end)
         elif $port.key == "revision" then "fixture-v1"
         elif $port.key == "replacement_revision" then "fixture-v2"
         elif $port.key == "decision_record" then "Fixture decision: \($decision) for fixture-v1 (simulated)"
         else "Fixture only: \($scenario)/\($step) sample \($port.key)" end) as $v |
        if ($v | type) == $port.value.type then .[$port.key] = $v
        else error("mistyped fixture output \($port.key)") end)')
    result=$(jq -cn --argjson inputs "$inputs" '{fixture:true, inputs:$inputs}')
    p run complete "$occurrence" --attempt "$attempt" --by "$actor" --outputs "$outputs" --result "$result" |
      jq -e '.ok and .data.status == "succeeded"' >/dev/null
    # Read the accepted attempt before making its outputs available downstream.
    available=$(p node show "$attempt" | jq -ec --argjson prior "$available" --argjson outputs "$outputs" --argjson result "$result" '
      .data.node.props | if .outputs == $outputs and .result == $result then $prior + .outputs
      else error("attempt handoff did not round-trip") end')
    printf '%s/%s\n' "$name" "$step" >> "$refs/visited"
  done
  p run show "$run" | jq -er --arg end "$process/$end" --arg outcome "$outcome" --argjson values "$available" '
    .data | select(.status == "completed" and .outcome.recorded and .outcome.terminal
      and .outcome.end == $end and .outcome.outcome == $outcome)
    | select($outcome != "succeeded" or
        (.outcome.outputs.revision.value == $values.revision and .outcome.outputs.decision_record.value == $values.decision_record))
    | [.process_key, .outcome.end, .outcome.outcome, .run] | @tsv'
}

for name in plan-review code-review prosevoice; do
  store="$work/$name.edn"
  refs="$work/$name-source"
  mkdir "$refs"
  # Keep the raw assignments readable. A URL literal must stay intact.
  awk 'length($0) > 75 && $0 !~ /^[[:space:]]*"https?:\/\/[^"[:space:]]+"$/ {
    printf "%s:%d: %d characters (maximum 75)\n", FILENAME, FNR, length($0)
    failed = 1
  } END { exit failed }' "$examples/$name.edn" >&2
  doc validate "$examples/$name.edn" | jq -e '.ok' >/dev/null
  doc instantiate "$examples/$name.edn" "$refs/instance.edn" | jq -e '.ok' >/dev/null
  doc show "$refs/instance.edn" | jq -er '.data.nodes[] | select(.kind == "task") | .alias' | sort > "$refs/tasks"
  while IFS= read -r alias; do
    doc show "$refs/instance.edn" "$alias" | jq -ec '.data.node' > "$refs/${alias##*/}.json"
  done < "$refs/tasks"
  p init --app process | jq -e '.ok' >/dev/null
  p graph mount "$examples/$name.edn" --as "$name" | jq -e '.data.status == "mounted"' >/dev/null
  for path in approve revise incomplete; do walk "$name" "$path"; done
  sort -u "$refs/visited" > "$refs/tested"
  diff -u "$refs/tasks" "$refs/tested"
done

# Change a mounted task in a copy of a completed store. A later lookup of the
# occurrence must still return the original packet. Keep the nine runs intact.
store="$work/historical.edn"
cp "$work/plan-review.edn" "$store"
occurrence=$(p node list --kind occurrence --prop-str 'element=plan-review#plan-review/draft' --limit 1 |
  jq -er '.data.nodes[0].id')
p node show "$occurrence" | jq -cef "$examples/task-packet.jq" > "$work/original-packet.json"
element=$(jq -er '.element_id' "$work/original-packet.json")
p node update "$element" --set-str 'instructions=Historical lookup test' |
  jq -e '.data.node.props.instructions == "Historical lookup test"' >/dev/null
p node show "$occurrence" | jq -cef "$examples/task-packet.jq" | cmp - "$work/original-packet.json"
