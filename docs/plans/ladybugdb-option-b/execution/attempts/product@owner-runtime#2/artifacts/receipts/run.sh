#!/usr/bin/env bash
# Receipts for plan ladybugdb-option-b, step owner-runtime (attempt 2). Run from the repo root.
# Usage: run.sh <name> <cmd...>
set -u
R="$(cd "$(dirname "$0")" && pwd)"
name="$1"; shift
echo "\$ $*" > "$R/$name.log"; "$@" >> "$R/$name.log" 2>&1; rc=$?; echo "exit=$rc" >> "$R/$name.log"
echo "$name: exit=$rc" | tee -a "$R/summary.txt"
