#!/usr/bin/env bash
# plan-009 probe runner.
#
#   bash probes/run.sh                    full bounded suite: shipped baseline at the pinned commit
#                                         (disposable export + disposable stores) and every
#                                         candidate model stage; rewrites evidence/*.json + logs.
#   bash probes/run.sh --verify-recorded  bounded check: validates the RECORDED evidence against
#                                         the frozen oracle and reruns a small warmed smoke subset.
#                                         Never compiles cold; never rewrites evidence.
#   --require-shipped-smoke               (with --verify-recorded) treat a cold Rust cache as FAIL
#                                         instead of an explicit NOT-RUN.
#   --shipped-only                        development aid: full shipped stage only; exits after the
#                                         baseline aggregate (never a full-suite pass).
#
# Either mode exits non-zero when evidence is missing, stale or inconsistent. A timeout is
# INCONCLUSIVE and also exits non-zero. Paths are resolved from this script's location.
set -uo pipefail

HERE="$(cd -P "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
BUNDLE="$(cd -P "$HERE/.." && pwd -P)"
REPO="$(git -C "$BUNDLE" rev-parse --show-toplevel)"            # this checkout (worktree or primary)
PRIMARY="$(cd -P "$(git -C "$BUNDLE" rev-parse --path-format=absolute --git-common-dir)/.." && pwd -P)"  # primary checkout (.beads lives here)
[ -n "$PRIMARY" ] && [ -d "$PRIMARY" ] || { echo "FAIL: cannot resolve primary checkout" >&2; exit 1; }
BUNDLE_REL="${BUNDLE#"$REPO"/}"
BASE_COMMIT="${PLAN009_BASE:-30052b3}"
CACHE="${PLAN009_CACHE:-$HOME/.cache/pim-plan009}"
SRC="$CACHE/src-$BASE_COMMIT"
TARGET="$CACHE/target"
EVID="$BUNDLE/evidence"
STAGE="$CACHE/stage"          # full mode writes ONLY here; evidence/ is replaced at the end on success
LOGS="$STAGE/logs"
PY=(env -u VIRTUAL_ENV uv run --no-project --quiet)
MODE=full
REQUIRE_SHIPPED_SMOKE=0
SHIPPED_ONLY=0
for a in "$@"; do
  case "$a" in
    --verify-recorded) MODE=verify ;;
    --shipped-only) SHIPPED_ONLY=1 ;;
    --require-shipped-smoke) REQUIRE_SHIPPED_SMOKE=1 ;;
    -h|--help) sed -n '2,18p' "$0"; exit 0 ;;
    *) echo "run.sh: unknown argument $a" >&2; exit 2 ;;
  esac
done

TIMEOUT_BIN="$(command -v timeout || command -v gtimeout || true)"
with_timeout() { # seconds cmd...
  local s="$1"; shift
  if [ -n "$TIMEOUT_BIN" ]; then "$TIMEOUT_BIN" "$s" "$@"; else "$@"; fi
}

# Network-denied, repo-write-denied execution of probe processes (macOS sandbox-exec). The
# profile is the measured no-network / no-real-store-write invariant; its absence is recorded.
SANDBOX=()
if command -v sandbox-exec >/dev/null 2>&1; then
  PROFILE="(version 1)(allow default)(deny network*)(deny file-write* (subpath \"$REPO\") (subpath \"$PRIMARY\") (subpath \"$HOME/.pim\") (subpath \"$HOME/.config/pim\") (subpath \"$HOME/.beads\"))"
  SANDBOX=(sandbox-exec -p "$PROFILE")
fi

# Sandbox self-test: prove the profile actually denies a repository write and a network connect.
SB_WRITE=absent; SB_NET=absent
if [ ${#SANDBOX[@]} -gt 0 ]; then
  if "${SANDBOX[@]}" /usr/bin/touch "$REPO/.plan009-sandbox-selftest" 2>/dev/null; then
    SB_WRITE=allowed; rm -f "$REPO/.plan009-sandbox-selftest"
  else SB_WRITE=denied; fi
  if "${SANDBOX[@]}" /usr/bin/curl -sS -m 5 -o /dev/null https://github.com 2>/dev/null; then SB_NET=allowed; else SB_NET=denied; fi
fi

# Shim directory: any invocation of bd / pim / gh during probes is logged and fails (exit 97).
SHIM="$CACHE/shim"
mkdir -p "$SHIM"
: > "$CACHE/shim.log"
for t in bd pim gh; do
  printf '#!/bin/sh\necho "%s $*" >> "%s"\nexit 97\n' "$t" "$CACHE/shim.log" > "$SHIM/$t"
  chmod +x "$SHIM/$t"
done

if [ "$MODE" = verify ]; then
  PATH="$SHIM:$PATH" UV_OFFLINE=1 with_timeout 240 "${SANDBOX[@]}" "${PY[@]}" "$HERE/verify_recorded.py" --bundle "$BUNDLE" --cache "$CACHE" \
    --base "$BASE_COMMIT" --require-shipped-smoke "$REQUIRE_SHIPPED_SMOKE"
  rc=$?
  [ $rc -eq 124 ] && echo "INCONCLUSIVE: --verify-recorded exceeded 240 s" >&2
  exit $rc
fi

# ------------------------------------------------------------------ full mode
rm -rf "$STAGE"; mkdir -p "$LOGS"
STAMP="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
# Checkout status before/after. Nothing is written into the bundle until every stage has passed
# (outputs are staged under the cache), so no path needs excluding except the primary checkout's
# .worktrees/ subtree when this runs from an execution worktree.
repo_status() {
  git -C "$REPO" status --porcelain=v1 --untracked-files=all | sed 's/^/checkout /'
  if [ "$PRIMARY" != "$REPO" ]; then
    git -C "$PRIMARY" status --porcelain=v1 --untracked-files=all | grep -v '^.. \.worktrees/' | sed 's/^/primary /'
  fi
}
repo_status_sorted() { repo_status | LC_ALL=C sort; }
repo_status_sorted > "$CACHE/status-pre.txt"
PRE_STATUS="$(shasum -a 256 < "$CACHE/status-pre.txt" | cut -c1-64)"
MARK="$CACHE/run.marker"; : > "$MARK"; sleep 1

git -C "$REPO" rev-parse --verify --quiet "$BASE_COMMIT^{commit}" >/dev/null || { echo "FAIL: baseline $BASE_COMMIT not in repository" >&2; exit 1; }
BASE_FULL="$(git -C "$REPO" rev-parse "$BASE_COMMIT^{commit}")"
HEAD_FULL="$(git -C "$BUNDLE" rev-parse HEAD)"
DRIFT="$(git -C "$REPO" diff --stat "$BASE_FULL" "$HEAD_FULL" -- crates Cargo.toml Cargo.lock apps | tail -1)"

rm -rf "$SRC"; mkdir -p "$SRC"
git -C "$REPO" archive "$BASE_FULL" Cargo.toml Cargo.lock rust-toolchain.toml apps crates | tar -x -C "$SRC" || { echo "FAIL: export" >&2; exit 1; }
cp -f "$HERE/baseline/plan009_core.rs" "$SRC/crates/pim-core/tests/plan009_core.rs"
cp -f "$HERE/baseline/plan009_sqlite.rs" "$SRC/crates/pim-sqlite/tests/plan009_sqlite.rs"
cp -f "$HERE/baseline/plan009_git.rs" "$SRC/crates/pim-git/tests/plan009_git.rs"
cp -f "$BUNDLE/findings/exp-001-probe.rs" "$SRC/crates/pim-core/tests/exp001_scratch.rs"

export CARGO_TARGET_DIR="$TARGET"
FETCH_LOG="$LOGS/shipped-fetch.log"
( cd "$SRC" && with_timeout 900 cargo fetch --locked ) > "$FETCH_LOG" 2>&1
FETCH_RC=$?

CMDS=(
  "calib-readiness|cargo test --offline --locked -p pim-core --test readiness"
  "calib-store|cargo test --offline --locked -p pim-core --lib store::tests::"
  "calib-sqlite-journal|cargo test --offline --locked -p pim-sqlite --test journal"
  "calib-sqlite-namespace|cargo test --offline --locked -p pim-sqlite --test shapes namespace_isolation_"
  "exp001-scratch|cargo test --offline --locked -p pim-core --test exp001_scratch -- --nocapture"
  "plan009-core|cargo test --offline --locked -p pim-core --test plan009_core -- --nocapture --test-threads=1"
  "plan009-sqlite|cargo test --offline --locked -p pim-sqlite --test plan009_sqlite -- --nocapture"
  "plan009-git|cargo test --offline --locked -p pim-git --test plan009_git -- --nocapture"
)
RESULTS="$LOGS/shipped-commands.tsv"
printf 'label\texit\tseconds\tcommand\n' > "$RESULTS"
T0=$(date +%s)
for entry in "${CMDS[@]}"; do
  label="${entry%%|*}"; cmd="${entry#*|}"
  s=$(date +%s)
  remaining=$(( 2400 - (s - T0) )); [ $remaining -lt 1 ] && remaining=1
  ( cd "$SRC" && PATH="$SHIM:$PATH" with_timeout "$remaining" "${SANDBOX[@]}" bash -c "$cmd" ) > "$LOGS/shipped-$label.log" 2>&1
  rc=$?
  printf '%s\t%s\t%s\t%s\n' "$label" "$rc" "$(( $(date +%s) - s ))" "$cmd" >> "$RESULTS"
done

repo_status_sorted > "$CACHE/status-post.txt"
POST_STATUS="$(shasum -a 256 < "$CACHE/status-post.txt" | cut -c1-64)"
diff "$CACHE/status-pre.txt" "$CACHE/status-post.txt" > "$LOGS/repo-status-diff.txt" 2>&1 || true
cp -f "$RESULTS" "$LOGS/shipped-commands.tsv" 2>/dev/null || true
BEADS_TOUCHED="$(find "$PRIMARY/.beads" -newer "$MARK" -type f 2>/dev/null | wc -l | tr -d ' ')"
SHIM_CALLS="$(wc -l < "$CACHE/shim.log" | tr -d ' ')"

"${PY[@]}" "$HERE/aggregate_baseline.py" --bundle "$BUNDLE" --logs "$LOGS" --stamp "$STAMP" \
  --base "$BASE_FULL" --head "$HEAD_FULL" --drift "$DRIFT" --fetch-rc "$FETCH_RC" \
  --sandbox "${#SANDBOX[@]}" --pre-status "$PRE_STATUS" --post-status "$POST_STATUS" \
  --beads-touched "$BEADS_TOUCHED" --shim-calls "$SHIM_CALLS" --cache "$CACHE" \
  --sandbox-write "$SB_WRITE" --sandbox-net "$SB_NET" --out "$STAGE/baseline.json"
AGG=$?
if [ "$SHIPPED_ONLY" = 1 ]; then echo "shipped-only: aggregate rc=$AGG (not a full-suite result)"; exit $AGG; fi

MODEL_RC=0
if [ -f "$HERE/model/run_model.py" ]; then
  ( PATH="$SHIM:$PATH" UV_OFFLINE=1 with_timeout 300 "${SANDBOX[@]}" "${PY[@]}" "$HERE/model/run_model.py" \
      --bundle "$BUNDLE" --out "$STAGE" ) > "$LOGS/model-full.log" 2>&1
  MODEL_RC=$?
  if [ $MODEL_RC -eq 0 ]; then   # supplemental PR-1 regressions (never frozen coverage)
    ( PATH="$SHIM:$PATH" UV_OFFLINE=1 with_timeout 120 "${SANDBOX[@]}" "${PY[@]}" "$HERE/model/pr1_regressions.py" \
        --bundle "$BUNDLE" --out "$STAGE" ) > "$LOGS/pr1-regressions.log" 2>&1
    MODEL_RC=$?
  fi
  [ $MODEL_RC -eq 124 ] && echo "INCONCLUSIVE: model run exceeded 300 s" >&2
else
  echo "FAIL: probes/model/run_model.py missing" >&2; MODEL_RC=1
fi

CMP_RC=1
if [ $AGG -eq 0 ] && [ $MODEL_RC -eq 0 ]; then
  "${PY[@]}" "$HERE/build_comparison.py" --evidence "$STAGE" > "$LOGS/comparison.log" 2>&1; CMP_RC=$?
fi
echo "shipped aggregate rc=$AGG model rc=$MODEL_RC comparison rc=$CMP_RC (staged: $STAGE)"
if ! { [ $AGG -eq 0 ] && [ $MODEL_RC -eq 0 ] && [ $CMP_RC -eq 0 ]; }; then
  echo "FAIL: full run failed; recorded evidence in $EVID left untouched (staged outputs: $STAGE)" >&2
  exit 1
fi
# Publish: replace recorded evidence and logs only after every stage passed.
mkdir -p "$EVID/logs"
find "$EVID/logs" -maxdepth 1 -type f ! -name .gitignore -delete
cp -f "$LOGS"/* "$EVID/logs/"
cp -f "$STAGE"/*.json "$EVID/"
exec bash "$0" --verify-recorded
