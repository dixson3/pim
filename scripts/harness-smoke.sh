#!/usr/bin/env bash
# Harness smoke check: run `pim --json status` and assert the JSON envelope
#   {schema_version, ok, data|error}
# Also checks `pim --json prime` (success), an invalid call (error envelope,
# exit 2) and the issue loop in a tempfile store (plan-002, plan-004):
#   init --app issue -> node create -> ready -> claim -> node list -> close
# `ready` is the issue app's name for the `readiness` builtin, so it runs only
# after `init --app issue`; an unbound namespace has no such verb.
#
# Binary resolution: $PIM if set; else, when run from the pim repository, build
# crates/pim-cli with cargo and use target/debug/pim (so the check exercises the
# source, not a stale install); else `pim` on PATH. Exits 0 on success.
# Envelope checks use jq when available (SMOKE_NO_JQ=1 forces the shell fallback).
# PIM_BINDINGS=1 also runs scripts/binding-parity.sh (CLI / Node / Python parity).
#
# MIT, James Dixson.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

if [ -n "${PIM:-}" ]; then
  pim="$PIM"
elif [ -f "$root/crates/pim-cli/Cargo.toml" ] && command -v cargo >/dev/null 2>&1; then
  (cd "$root" && cargo build -q -p pim-cli)
  pim="$root/target/debug/pim"
elif command -v pim >/dev/null 2>&1; then
  pim="$(command -v pim)"
else
  echo "smoke: FAIL no pim binary (set \$PIM or install pim)" >&2
  exit 1
fi
[ -x "$pim" ] || { echo "smoke: FAIL no executable pim at $pim" >&2; exit 1; }

fail() { echo "smoke: FAIL $*" >&2; exit 1; }

# check_envelope JSON EXPECT_OK  -> asserts the envelope shape
check_envelope() {
  local json="$1" want="$2"
  if [ -z "${SMOKE_NO_JQ:-}" ] && command -v jq >/dev/null 2>&1; then
    printf '%s' "$json" | jq -e --argjson want "$want" '
      (type == "object")
      and (.schema_version | type == "number")
      and (.ok == $want)
      and (if $want then (has("data") and (has("error") | not))
           else ((.error.code | type == "string") and (.error.message | type == "string")
                 and (.error.details | type == "object") and (has("data") | not)) end)
    ' >/dev/null || fail "bad envelope (want ok=$want): $json"
  else
    case "$json" in
      \{\"schema_version\":*\"ok\":"$want",*) ;;
      *) fail "bad envelope (want ok=$want): $json" ;;
    esac
    if [ "$want" = true ]; then
      case "$json" in *\"data\":*) ;; *) fail "missing data: $json" ;; esac
    else
      case "$json" in *\"error\":*) ;; *) fail "missing error: $json" ;; esac
    fi
  fi
}

now_ms() { perl -MTime::HiRes=time -e 'printf "%d\n", time*1000'; }

t0="$(now_ms)"
status_json="$("$pim" --json status)" || fail "pim --json status exited $?"
t1="$(now_ms)"
check_envelope "$status_json" true
echo "smoke: status ok ($((t1 - t0)) ms): $status_json"

tmp="$(mktemp -d)"
# The issue loop's implicit LadybugDB store is served by an auto-started
# per-store owner: give it private (short-path) runtime/state directories,
# a short idle timeout, and stop it at exit.
ort="$(mktemp -d /tmp/pimsm.XXXXXX)"
export PIM_OWNER_RUNTIME_DIR="$ort/rt" PIM_OWNER_STATE_DIR="$ort/st" PIM_OWNER_IDLE_TIMEOUT_MS=5000
cleanup() {
  if [ -d "$tmp/loop/.pim/store" ]; then
    "$pim" --json owner stop --store-dir "$tmp/loop/.pim/store" >/dev/null 2>&1 || true
  fi
  rm -rf "$tmp" "$ort"
}
trap cleanup EXIT
prime_json="$(cd "$tmp" && "$pim" --json prime)" || fail "pim --json prime exited $?"
check_envelope "$prime_json" true
echo "smoke: prime ok"

set +e
err_json="$(cd "$tmp" && "$pim" --json definitely-not-a-command 2>/dev/null)"
code=$?
set -e
[ "$code" -eq 2 ] || fail "invalid call exited $code, want 2"
check_envelope "$err_json" false
echo "smoke: error envelope ok (exit 2)"

# field JSON JQ_PATH  -> prints a field (jq, or a narrow sed fallback for ids)
field() {
  if [ -z "${SMOKE_NO_JQ:-}" ] && command -v jq >/dev/null 2>&1; then
    printf '%s' "$1" | jq -r "$2"
  else
    printf '%s' "$1" | sed -n 's/.*"id":"\([0-9a-f]\{64\}\)".*/\1/p' | head -1
  fi
}

# The issue loop, in a store nothing else touches (no git repo: the implicit
# project-local LadybugDB store `.pim/store`).
store="$tmp/loop"
mkdir -p "$store"
run() { (cd "$store" && "$pim" --json "$@") || fail "pim $* exited $?"; }

j="$(run init --app issue)"; check_envelope "$j" true
j="$(run node create --kind task --prop "title=smoke task")"; check_envelope "$j" true
id="$(field "$j" .data.node.id)"
[ "${#id}" -eq 64 ] || fail "node create returned no id: $j"
j="$(run ready)"; check_envelope "$j" true
case "$j" in *"$id"*) ;; *) fail "pim ready does not list $id: $j" ;; esac
j="$(cd "$store" && "$pim" --json ready --namespace scratch 2>/dev/null)" && fail "pim ready on an unbound namespace succeeded: $j"
check_envelope "$j" false
j="$(run claim "${id:0:12}")"; check_envelope "$j" true
case "$j" in *'"status":"in_progress"'*) ;; *) fail "claim did not move to in_progress: $j" ;; esac
j="$(run node list --kind task)"; check_envelope "$j" true
case "$j" in *"$id"*) ;; *) fail "node list does not show $id: $j" ;; esac
j="$(run close "${id:0:12}" --reason smoke)"; check_envelope "$j" true
case "$j" in *'"close_reason":"smoke"'*) ;; *) fail "close did not record the reason: $j" ;; esac
echo "smoke: issue loop ok (init --app issue, node create, pim ready, claim, node list, close)"

# Binding parity (plan-005 4.1): CLI vs Node vs Python on one fixture. Opt-in
# (PIM_BINDINGS=1): it builds pim-node (npm) and pim-py (uv + maturin).
if [ "${PIM_BINDINGS:-}" = 1 ]; then
  bash "$root/scripts/binding-parity.sh" || fail "binding parity (scripts/binding-parity.sh)"
  echo "smoke: binding parity ok"
fi
echo "smoke: PASS ($pim)"
