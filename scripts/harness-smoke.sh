#!/usr/bin/env bash
# Harness smoke check: run `pim --json status` and assert the JSON envelope
#   {schema_version, ok, data|error}
# Also checks `pim --json prime` (success) and an invalid call (error envelope, exit 2).
#
# Binary resolution: $PIM if set, else `pim` on PATH, else build crates/pim-cli
# with cargo and use target/debug/pim. Run from anywhere; exits 0 on success.
# Envelope checks use jq when available (SMOKE_NO_JQ=1 forces the shell fallback).
#
# MIT, James Dixson.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

if [ -n "${PIM:-}" ]; then
  pim="$PIM"
elif command -v pim >/dev/null 2>&1; then
  pim="$(command -v pim)"
else
  echo "smoke: pim not on PATH; building with cargo" >&2
  (cd "$root" && cargo build -q -p pim-cli)
  pim="$root/target/debug/pim"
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
trap 'rm -rf "$tmp"' EXIT
prime_json="$(cd "$tmp" && "$pim" --json prime)" || fail "pim --json prime exited $?"
check_envelope "$prime_json" true
echo "smoke: prime ok"

set +e
err_json="$("$pim" --json definitely-not-a-command 2>/dev/null)"
code=$?
set -e
[ "$code" -eq 2 ] || fail "invalid call exited $code, want 2"
check_envelope "$err_json" false
echo "smoke: error envelope ok (exit 2)"
echo "smoke: PASS ($pim)"
