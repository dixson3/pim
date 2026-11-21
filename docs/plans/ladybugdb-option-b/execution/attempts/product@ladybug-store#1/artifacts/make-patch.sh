#!/usr/bin/env bash
# Reconstruct this task's isolated diff: pre-task state = baseline-native
# pim-ladybug scaffold + current pim-core files with this task's three small
# pim-core edits inverted + Cargo.lock without the two added dependencies.
set -euo pipefail
REPO=${REPO:-/Users/james/workspace/dixson3/pim-ladybugdb-option-b}
ATT=/Users/james/workspace/dixson3/pim/docs/plans/ladybugdb-option-b/execution/attempts
BN="$ATT/product@baseline-native#1/artifacts/pim-ladybug-scaffold.patch"
OUT="$ATT/product@ladybug-store#1/artifacts/ladybug-store.patch"
T=$(mktemp -d); mkdir -p "$T/before" "$T/after"
(cd "$T/before" && git init -q . && git apply --include='crates/pim-ladybug/*' "$BN" && rm -rf .git)
FILES="Cargo.lock crates/pim-core/src/store.rs crates/pim-core/src/txn.rs crates/pim-core/src/lib.rs"
for f in $FILES; do mkdir -p "$T/before/$(dirname $f)" "$T/after/$(dirname $f)"; cp "$REPO/$f" "$T/before/$f"; cp "$REPO/$f" "$T/after/$f"; done
mkdir -p "$T/after/crates"; cp -R "$REPO/crates/pim-ladybug" "$T/after/crates/"
python3 - "$T/before" <<'EOF'
import sys
b=sys.argv[1]
def edit(rel, f):
    p=b+'/'+rel; s=open(p).read(); s2=f(s); assert s2!=s, rel; open(p,'w').write(s2)
edit('Cargo.lock', lambda s: s.replace(' "lbug",\n "libc",\n "pim-core",\n "pim-ladybug",\n "serde",',' "lbug",\n "serde",',1))
edit('crates/pim-core/src/lib.rs', lambda s: s.replace("admit, build_iota};","admit};"))
def txn(s):
    i=s.index("\nimpl SavepointId {"); j=s.index("}\n}\n",i)+4; return s[:i]+s[j:]
edit('crates/pim-core/src/txn.rs', txn)
def store(s):
    i=s.index("/// Turn one [`Mutation`] into a stamped iota"); j=s.index("/// New-mutation admission:")
    fn=s[i:j]; s=s[:i]+s[j:]
    body=fn[fn.index("pub fn build_iota"):].rstrip()+"\n"
    body=body.replace("pub fn build_iota(ns: &Namespace, clock: &mut Clock, m: Mutation, at: i64) -> Result<Iota> {","fn build_iota(&self, ns: &Namespace, clock: &mut Clock, m: Mutation) -> Result<Iota> {").replace("        at,\n","        at: now_ms(),\n")
    body="\n".join(("    "+l if l else l) for l in body.split("\n"))
    old="    fn build_iota(&self, ns: &Namespace, clock: &mut Clock, m: Mutation) -> Result<Iota> {\n        build_iota(ns, clock, m, now_ms())\n    }\n"
    k=s.index(old); return s[:k]+body.rstrip(" ")+s[k+len(old):]
edit('crates/pim-core/src/store.rs', store)
EOF
(cd "$T" && git diff --no-index before after || true) | sed 's#a/before/#a/#; s#a/after/#a/#; s#b/after/#b/#' > "$OUT"
(cd "$REPO" && git apply --check -R "$OUT" && echo "reverse-applies cleanly to $REPO")
(cd "$(dirname "$OUT")" && shasum -a 256 ladybug-store.patch > ladybug-store.patch.sha256 && cat ladybug-store.patch.sha256)
grep '^diff --git' "$OUT"
