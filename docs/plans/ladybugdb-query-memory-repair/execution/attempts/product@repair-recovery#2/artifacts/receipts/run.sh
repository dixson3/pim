#!/bin/bash
# usage: run.sh <log-name> <cmd...>  -- writes timestamped receipt with exit code
ART="$(cd "$(dirname "$0")" && pwd)"; name="$1"; shift
cd /Users/james/workspace/dixson3/pim-ladybugdb-option-b || exit 99
log="$ART/$name.log"
{ date -u +%Y-%m-%dT%H:%M:%SZ; echo "\$ $*"; } > "$log"
/usr/bin/time -l "$@" >> "$log" 2>&1; rc=$?
echo "exit=$rc" >> "$log"; date -u +%Y-%m-%dT%H:%M:%SZ >> "$log"
echo "$name exit=$rc"
