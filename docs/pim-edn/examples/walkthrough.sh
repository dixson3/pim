#!/usr/bin/env bash
# Re-runs every CLI example in docs/pim-edn/operations.md and prints each
# command, its output and its exit status. MIT, James Dixson.
#
# Usage (from the repository root):
#   cargo build -p pim-cli
#   docs/pim-edn/examples/walkthrough.sh [path/to/pim]
#
# Works in a fresh temporary directory; never touches a real store.
# Timestamps, frontiers and digests differ between runs; ids are stable
# because the replica is pinned with --replica.
set -uo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(cd "$here/../../.." && pwd)"
PIM="${1:-$root/target/debug/pim}"
work="$(mktemp -d)"
# `--store ladybug:DIR` steps are served by a per-store owner that `pim`
# starts from itself: give owners private, short-path runtime/state
# directories and stop them at exit.
ort="$(mktemp -d /tmp/pimwt.XXXXXX)"
export PIM_OWNER_RUNTIME_DIR="$ort/rt" PIM_OWNER_STATE_DIR="$ort/st" PIM_OWNER_IDLE_TIMEOUT_MS=5000
cleanup() {
  for st in generic.db old.db; do
    [ -d "$work/$st" ] && "$PIM" --json owner stop --store-dir "$work/$st" >/dev/null 2>&1
  done
  rm -rf "$work" "$ort"
}
trap cleanup EXIT
cp "$here/storage-plan.edn" "$here/review-process.edn" "$work/"
cp "$root/crates/pim-document/tests/appdef/issue.app.edn" "$work/issue.app.edn"
# The pre-EDN issue TOML (a compatibility fixture; the bundled default is apps/issue.app.edn).
cp "$root/apps/compat/issue.toml" "$work/issue.toml"
cp "$root/apps/issue.app.edn" "$work/bundled-issue.app.edn"
cd "$work"
wreal="$(pwd -P)"
export PIM_ACTOR=alice

# Each step runs `pim --replica r-docs ARGS...` with PIM_ACTOR=alice and prints
# `$ pim ARGS...` (shell-quoted; the run id is shown as $RUN once captured).
step() {
  local shown
  shown=""
  for a in "$@"; do
    case "$a" in
      *[!A-Za-z0-9_./:=@%+,-]*) shown+=" '${a//\'/\'\\\'\'}'" ;;
      *) shown+=" $a" ;;
    esac
  done
  if [ -n "${run:-}" ]; then shown="${shown//$run/\$RUN}"; fi
  printf '$ pim%s\n' "$shown"
  # The scratch directory's absolute path (only `init` prints it) is shown as $WORK.
  "$PIM" --replica r-docs "$@" 2>&1 | sed -e "s#$wreal#\$WORK#g" -e "s#$work#\$WORK#g"
  printf '[exit %d]\n\n' "${PIPESTATUS[0]}"
}

echo "## Issue plan (document mode)"
step doc validate storage-plan.edn
step doc instantiate storage-plan.edn plan.edn --instance-id plan-1
step doc ready plan.edn
step doc claim plan.edn research
step doc claim plan.edn research --by bob
step doc close plan.edn research --reason "report written"
step doc ready plan.edn
step --json doc show plan.edn decide
step doc set plan.edn decide --set-str owner=carol --add-label area:storage
step doc show plan.edn
step doc export plan.edn --definition

echo "## Errors"
printf '(pim {:format :pim/document :version 1 :role :definition}\n  (namespace x {:app issue}\n    (issue a {:title "A"})\n    (depends-on d a missing)))\n' > bad.edn
step doc validate bad.edn
step --json doc validate bad.edn

cp storage-plan.edn plan.txt
step doc validate plan.txt
step --store ladybug:x.db doc validate storage-plan.edn
step doc validate storage-plan.edn --app-file issue.toml
printf '(pim {:format :pim/document :version 1 :role :definition}\n  (namespace x {:app issue}\n    (issue a {:title "A" :n 99999999999999999999 :tags #{1 2}})))\n' > values.edn
step doc validate values.edn
step doc instantiate plan.edn copy.edn

echo "## Update and source edit"
cp storage-plan.edn plan-v2.edn
step doc edit plan-v2.edn decide --set-str title="Write and circulate the decision record"
diff storage-plan.edn plan-v2.edn
printf '[diff exit %d]\n\n' "$?"
step doc update plan.edn plan-v2.edn
step --json doc show plan.edn decide

echo "## Freeze, continue frozen, restore"
step doc freeze plan.edn plan.db
step doc --frozen claim plan.db decide
step doc --frozen ready plan.db
step doc --frozen export plan.db --out plan-after.edn
step doc restore plan-after.edn restored.db
step doc restore plan-after.edn restored.db
step doc restore plan.edn restored.db

echo "## App definitions"
step doc app-compile issue.app.edn
step doc app-export issue.toml --out issue-exported.app.edn
head -n 12 issue-exported.app.edn
echo

echo "## Process run (document mode)"
step doc validate review-process.edn
step doc instantiate review-process.edn review.edn --instance-id review-1
step doc ready review.edn
step doc run-start review.edn review
run="$("$PIM" --json doc show review.edn | jq -r '[.data.nodes[] | select(.kind == "process-run") | .id][0]')"
echo "(captured: RUN=$run)"
echo
step doc run-ready review.edn "$run"
step doc run-claim review.edn "$run:review/draft"
step doc run-fail review.edn "$run:review/draft" --reason "too short"
step doc run-claim review.edn "$run:review/draft"
step doc run-complete review.edn "$run:review/draft" --result '"draft v2"'
step doc run-claim review.edn "$run:review/critique"
step doc run-complete review.edn "$run:review/critique" --outputs '{"route":"accept"}'
step doc run-complete review.edn "$run:review/critique"
step doc run-ready review.edn "$run"

echo "## Process run continued in a frozen LadybugDB store"
step doc freeze review.edn review.db
step doc --frozen run-claim review.db "$run:review/publish"
step doc --frozen run-claim review.db "$run:review/ok"
step doc --frozen run-complete review.db "$run:review/ok"
step doc --frozen run-ready review.db "$run"
step doc --frozen run-claim review.db "$run:review/publish"
step doc --frozen run-complete review.db "$run:review/publish" --result '{"url":"https://example.invalid/r"}'
step doc --frozen run-show review.db "$run"

echo "## pim run on a generic LadybugDB store (a second, separate run)"
step doc freeze review.edn generic.db
step --store ladybug:generic.db --namespace review-process run start review
step --store ladybug:generic.db --namespace review-process run show "$run"
step --store ladybug:generic.db --namespace review-process run start review --by bob --reason x

echo "## Unsupported BPMN"
printf '(pim {:format :pim/document :version 1 :role :definition}\n  (namespace p {:app process}\n    (process q {:title "Q"}\n      (start s)\n      (parallel-gateway split)\n      (end e))))\n' > par.edn
step doc validate par.edn

echo "## Canonical format (C8.6)"
step doc format storage-plan.edn
step doc format storage-plan.edn --out storage-plan.canonical.edn
step doc format storage-plan.edn --out storage-plan.canonical.edn
cmp <("$PIM" doc format storage-plan.edn) storage-plan.canonical.edn
printf '[cmp stdout vs --out: exit %d]\n' "$?"
tail -c 1 storage-plan.canonical.edn | od -An -c

echo "## Bundled apps and historical hashes"
step doc app-compile bundled-issue.app.edn
old="6756aa8d567d2049980ecea6f36a0fbf49f063c389c4d65b9be31804c86664c5"
sed "s/{:app issue}/{:app issue :app_hash \"$old\"}/" storage-plan.edn > pinned-old.edn
step doc validate pinned-old.edn
step doc validate pinned-old.edn --app-file issue.toml
step --json --store ladybug:old.db init --app issue.toml
step --json --store ladybug:old.db init --app issue
step --store ladybug:old.db app list
