"""Disposable P0 helper: print line:col (1-based, Unicode scalars) of each
negative-fixture diagnostic anchor used in fixture-matrix.md.
Run from docs/plans/edn-native-pim/fixtures:  uv run --no-project python -I ../probes/anchors/anchors.py
"""
# (file, anchor substring, occurrence index (0-based), min line)
A = [
("unknown-form.edn","story",1,1),("bad-arity.edn","(depends-on",0,1),
("duplicate-alias.edn","research",1,1),("duplicate-alias.edn","research",0,1),("unresolved-reference.edn","reserach",1,1),
("missing-format.edn","{:version",0,1),("unknown-format.edn",":momotron/plan",0,1),
("unsupported-version.edn","2 :role",0,2),("unknown-role.edn",":template",0,2),
("missing-role.edn","{:format",0,1),("unknown-header-key.edn",":schema",0,2),
("set-in-props.edn","#{",0,1),("tag-in-props.edn","#inst",0,2),("char-in-props.edn","\\a",0,2),
("symbol-in-value.edn","alice",0,2),("list-in-value.edn","(\"test\"",0,1),
("duplicate-map-key.edn",":title",1,2),("duplicate-property-key.edn","\"title\"",0,2),
("integer-out-of-range.edn","9223372036854775808",0,2),("bigdec.edn","1.5M",0,2),
("reader-macro.edn","'Research",0,2),("not-pim-document.edn","{:format",0,2),
("extra-top-level-form.edn","(pim",1,2),("unbalanced.edn","(namespace",0,2),
("yaml-content.edn","schema_version:",0,1),("reserved-property.edn",":app_hash",0,2),
("blocking-cycle.edn","(depends-on b-needs-a",0,1),("unknown-status.edn","(issue research",0,1),
("missing-required-prop.edn","(issue research",0,1),("multi-namespace.edn","(namespace q",0,1),
("app-unresolved.edn","nosuch",0,2),("app-hash-mismatch.edn","\"0000",0,2),
("app-locator.edn","\"https",0,2),("invalid-alias.edn","plan/research",0,2),
("missing-app.edn","{}",0,2),("process-cycle.edn","(sequence-flow f3",0,1),
("process-parallel.edn","parallel-gateway",0,3),("process-undeclared-outcome.edn",":middle",0,2),
("instance-role-to-instantiate.edn",":instance",0,3),
("../valid/research-process.edn","process}",0,7),
]
for f,tok,occ,minline in A:
    lines=open("invalid/"+f,encoding="utf-8").read().split("\n")
    hits=[]
    for i,l in enumerate(lines,1):
        if i<minline: continue
        start=0
        while True:
            j=l.find(tok,start)
            if j<0: break
            hits.append((i,j+1)); start=j+1
    if occ>=len(hits): print(f, tok, "NOT FOUND", hits); continue
    print(f"{f}\t{tok}\t{hits[occ][0]}:{hits[occ][1]}")
