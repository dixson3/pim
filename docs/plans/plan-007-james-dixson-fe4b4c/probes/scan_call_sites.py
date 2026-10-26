#!/usr/bin/env -S uv run --no-project --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Enumerate bd consumer candidates inside the pinned source boundary (plan-007 Issue 1.2).

Reads committed blobs at the manifest's pinned rev (never the working tree). Every line in an
included file that carries a `bd` token, a bd-wrapper call, a BEADS_* routing variable, or a
declarative bd input (formula, permission pattern) becomes a candidate with a stable id and a
rule-derived disposition. Nothing is sampled: counts are totals.

Dispositions: current | historical | duplicate | excluded | unresolved. Each carries the rule
that produced it, so a reviewer can audit the rule rather than every row.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import re
import subprocess
import sys
from pathlib import Path, PurePosixPath

BD_TOKEN = re.compile(r"(?<![A-Za-z0-9_./-])bd(?![A-Za-z0-9_-])")
TWO_LEVEL = {"dep", "gate", "mol", "dolt", "config", "migrate", "formula", "label", "hooks", "setup",
             "vc", "comments", "comment", "epic", "swarm", "github", "gitlab", "linear", "jira",
             "admin", "repo", "worktree", "slot", "merge-slot", "agent", "audit", "wisp", "remote",
             "backup", "federation", "kv", "memory", "rules", "context"}
UPSTREAM_FAMILIES = {"github", "gitlab", "linear", "jira", "sync", "federation", "ado", "notion"}
sys.path.insert(0, str(Path(__file__).resolve().parent))
from verbatim import read_verbatim  # noqa: E402  (verbatim evidence wrappers; hash-checked)

HELP = Path(__file__).resolve().parent.parent / "evidence" / "bd-1.3.1-help" / "bd--help.md"
def _commands(help_text: str) -> set[str]:
    """Command names listed in a cobra help page: 2-space-indented words before `Flags:`."""
    body = help_text.split("\nFlags:", 1)[0]
    if "Usage:" in body:  # skip the usage block's indented lines
        body = re.sub(r"Usage:\n(?:  .*\n)+", "", body)
    return set(re.findall(r"^ {2}([a-z][a-z-]+) +\S", body, re.M))


SUBVOCAB = {f.name[3:-len("--help.md")]: _commands(read_verbatim(f).decode())
            for f in HELP.parent.glob("bd-*--help.md") if f.name != "bd--help.md"}
for _v in SUBVOCAB.values():
    _v.discard("bd")
SUBVOCAB["setup"] = {"cursor", "claude", "copilot", "gemini", "aider", "factory", "codex", "mux", "opencode", "junie",
                     "kiro", "windsurf", "cody", "kilocode"}
VOCAB = _commands(read_verbatim(HELP).decode()) | {"--version", "--help", "-h", "version"}
WRAPPERS = {  # wrapper function -> implied leading argv (None = first literal arg supplies it)
    "_bd": None, "_bd_ex": None, "run_bd": None, "_bd_list": ["list"], "_bd_show": ["show"],
    "_bd_show_ex": ["show"], "_bd_show_one": ["show"], "_bd_close": ["close"],
    "_bd_children": ["list", "--parent"], "_bd_external_ref": ["show"], "bd_config_value": ["config", "get"],
}
WRAPPER_CALL = re.compile(r"(?<![A-Za-z0-9_.])(" + "|".join(sorted(WRAPPERS, key=len, reverse=True)) + r")\(")
WRAPPER_DEF = re.compile(r"\b(def|fn)\s+(" + "|".join(WRAPPERS) + r")\s*\(")
ENV_VAR = re.compile(r"\b(BEADS_[A-Z][A-Z0-9_]*|BD_[A-Z][A-Z0-9_]*)\b")
STR_LIT = re.compile(r'''\s*,?\s*\[?\s*(?:"([^"\\]*)"|'([^'\\]*)')''')
NEG = re.compile(r"\b(never|do not|don't|must not|not use|rejected|unknown flag|unknown command|does not exist|is not|NOT|there is no|no such|no `bd)\b")
HIST = re.compile(r"\b(retired|deprecated|removed|used to|legacy|no longer|historical|pre-1\.|was replaced)\b", re.I)
STOP = {"and", "the", "is", "are", "was", "has", "had", "for", "not", "with", "can", "does", "did", "will", "would",
        "itself", "binary", "cli", "commands", "command", "calls", "call", "itself", "issue", "issues", "output",
        "version", "on", "or", "to", "as", "in", "it", "its", "be", "beads", "db", "database", "state", "rejects",
        "returns", "writes", "reads", "emits", "prints", "exits", "itself.", "may", "must", "should", "self"}
CODE_EXT = {".py": "python", ".rs": "rust", ".sh": "shell", ".bash": "shell", ".lua": "lua", ".js": "javascript"}


def git(root, *args, binary=False):
    out = subprocess.run(["git", "-C", str(root), *args], check=True, capture_output=True)
    return out.stdout if binary else out.stdout.decode()


def lang_of(path: str) -> str:
    p = PurePosixPath(path)
    if p.suffix in CODE_EXT:
        return CODE_EXT[p.suffix]
    if p.name.endswith(".formula.toml"):
        return "formula"
    return {".md": "markdown", ".toml": "toml", ".json": "json", ".jsonl": "jsonl", ".yml": "yaml",
            ".yaml": "yaml", ".txt": "text"}.get(p.suffix, "other")


def role_of(path: str, stratum: str, in_test_region: bool) -> str:
    name = PurePosixPath(path).name
    if (name.startswith("test_") or name.endswith("_test.py") or "/tests/" in f"/{path}" or "fixtures/" in path
            or path.startswith("tests/") or in_test_region or "/evals/" in path or "test-harness/" in path):
        return "test-or-fixture"
    if stratum in ("repo-check", "ci"):
        return "repo-tooling"
    if path.endswith("SKILL.md") or "/agents/" in path or "/protocols/" in path or "/spec/" in path or name == "SPEC.md":
        return "instruction"
    if lang_of(path) in ("markdown", "text"):
        return "documentation"
    if lang_of(path) == "formula":
        return "declarative"
    return "engine"


def argv_after(text: str, start: int) -> list[str]:
    """String literals following a `"bd"` literal: the statically visible argv."""
    out, pos = [], start
    while True:
        m = STR_LIT.match(text, pos)
        if not m:
            break
        out.append(m.group(1) if m.group(1) is not None else m.group(2))
        pos = m.end()
    rest = text[pos:pos + 12].lstrip(" ,[")
    if rest.startswith("*") or (rest[:1].isidentifier()):
        out.append("<dynamic>")
    return out


def words_after(text: str, end: int, in_span: bool = False) -> list[str]:
    if text[end:end + 1] == "`":  # `bd` alone in a code span names the tool; no command follows
        return []
    seg = text[end:end + 160]
    if in_span:  # inside an inline code span: the command ends at the closing backtick
        seg = seg.split("`", 1)[0]
    toks = re.findall(r"[^\s`'\"|;&)(]+", seg)
    return toks[:12]


def family(argv: list[str]):
    fam, sub, flags = _family(argv)
    unknown = None
    if fam in SUBVOCAB and len(argv) > 1 and re.fullmatch(r"[a-z][a-z-]*", argv[1]) and argv[1] not in SUBVOCAB[fam]:
        unknown, sub = argv[1], None
    return fam, sub, flags, unknown


def _family(argv: list[str]) -> tuple[str | None, str | None, list[str]]:
    if not argv:
        return None, None, []
    first = argv[0]
    if first == "<dynamic>" or not re.fullmatch(r"[a-z][a-z-]*|--version|--help|-h|version", first):
        if first.startswith("--"):
            return "<global-flag>", None, [a for a in argv if a.startswith("-")]
        return None, None, []
    if first not in VOCAB and not first.startswith("-"):
        return "<not-a-command:" + first + ">", None, []
    sub = None
    if first in TWO_LEVEL and len(argv) > 1 and re.fullmatch(r"[a-z][a-z-]*", argv[1]):
        sub = argv[1]
    flags = sorted({a.split("=")[0] for a in argv if re.fullmatch(r"--?[A-Za-z][A-Za-z0-9-]*(=.*)?", a)})
    return first, sub, flags


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--manifest", required=True)
    ap.add_argument("--source-root", required=True)
    ap.add_argument("--out", required=True)
    a = ap.parse_args()
    man = json.loads(Path(a.manifest).read_text())
    rev = man["source"]["rev"]
    src = Path(a.source_root).resolve()
    if git(src, "rev-parse", rev).strip() != rev:
        print("rev mismatch", file=sys.stderr)
        return 2
    files = {f["path"]: f for f in man["files"]}
    blobs = {p: git(src, "cat-file", "blob", f["git_blob"], binary=True) for p, f in files.items()}
    shared = {PurePosixPath(p).name: b for p, b in blobs.items() if p.startswith("_shared/")}

    cands = []
    for path, f in sorted(files.items()):
        data = blobs[path]
        if b"\0" in data[:4096]:
            continue
        text = data.decode(errors="replace")
        lang = lang_of(path)
        whole_dup = (path.startswith("skills/") and PurePosixPath(path).name in shared
                     and shared[PurePosixPath(path).name] == data)
        lines = text.splitlines()
        in_fence = False
        in_generated = False
        test_region = False
        per_file = []
        if lang == "formula":
            per_file.append((0, "<file>", {"kind": "declarative-formula", "argv": ["mol", "pour"], "via": "formula input"}))
        for i, line in enumerate(lines, 1):
            s = line.strip()
            if s.startswith("```") or s.startswith("~~~"):
                in_fence = not in_fence
            if ">>> BEGIN" in line and "generated by" in line:
                in_generated = True
            if lang == "rust" and s.startswith("#[cfg(test)]"):
                test_region = True
            hits = []
            for m in re.finditer(r'''["']bd["']''', line):
                before = line[:m.start()].rstrip()[-1:]
                after = line[m.end():].lstrip()[:1]
                if not (before in "[(" and before and after in (",", "") ) and "Command::new" not in line[:m.start()]:
                    hits.append({"kind": "name-reference", "argv": [], "col": m.start()})
                    continue
                argv = argv_after(line, m.end())
                if not argv and i < len(lines):  # multi-line argv list: look at next line
                    argv = argv_after(" " + lines[i].strip(), 0)
                hits.append({"kind": "invocation-argv", "argv": argv, "col": m.start()})
            wd = WRAPPER_DEF.search(line)
            if wd:
                hits.append({"kind": "wrapper-definition", "argv": ["<dynamic>"], "col": wd.start(), "via": wd.group(2)})
            for m in (WRAPPER_CALL.finditer(line) if lang in ("python", "rust") and not s.startswith(("#", "//")) else ()):
                if wd and m.start() >= wd.start() and m.start() <= wd.end():
                    continue
                implied = WRAPPERS[m.group(1)]
                lits = argv_after(line, m.end()) if implied is None else []
                argv = (implied or []) + lits
                hits.append({"kind": "wrapper-call", "argv": argv or ["<dynamic>"], "col": m.start(), "via": m.group(1)})
            if not hits:
                for m in BD_TOKEN.finditer(line):
                    prev = line[max(0, m.start() - 1):m.start()]
                    nxt = line[m.end():m.end() + 1]
                    if prev in ('"', "'") and nxt == prev:
                        continue  # a bare "bd" literal: handled (or deliberately not) by the argv rule
                    if prev in ('"', "'"):
                        prev = "`"  # string-built command line (f-string / bash -c): treat as a command span
                    w = words_after(line, m.end(), in_span=(prev == "`"))
                    kind = "documented-command" if (in_fence or prev == "`" or lang in ("shell", "formula", "toml", "yaml")) else "prose-mention"
                    if lang in ("python", "rust", "lua", "javascript"):
                        kind = "code-built-command" if prev == "`" and line[m.start() - 1] in "'\"" else "code-text"  # comment/docstring/string containing a bd command
                    if lang == "json" and "Bash(bd" in line:
                        kind = "permission-pattern"
                    hits.append({"kind": kind, "argv": w, "col": m.start()})
            for m in ENV_VAR.finditer(line):
                hits.append({"kind": "env-routing", "argv": [], "col": m.start(), "via": m.group(1)})
            for h in hits:
                per_file.append((i, line, h))
            if "<<< END" in line and in_generated:
                in_generated = False
            h_gen = in_generated
            # mark generated-region membership on hits from this line
            for idx in range(len(per_file) - len(hits), len(per_file)):
                per_file[idx][2]["generated_region"] = h_gen or (">>> BEGIN" in line and "generated by" in line)
                per_file[idx][2]["test_region"] = test_region
        wrapper_defs_in_file = any(h["kind"] == "wrapper-definition" for _, _, h in per_file)
        for occ, (ln, line, h) in enumerate(per_file):
            fam, sub, flags, unknown_sub = family(h["argv"]) if h["kind"] != "env-routing" else (None, None, [], None)
            role = role_of(path, f["stratum"], h.get("test_region", False))
            # ---- disposition rules (first match wins) ----
            if whole_dup:
                disp, rule = "duplicate", "R1-whole-file-vendored-copy-of-_shared"
            elif h.get("generated_region"):
                disp, rule = "duplicate", "R2-generated-region-from-_shared"
            elif path == "skills/yf-beads-init/scripts/beads_init.py":
                disp, rule = "historical", "R3-retired-shim (engine moved to yf/src/beads_init.rs)"
            elif h["kind"] == "name-reference":
                disp, rule = "current", "R10-tool-presence-or-name-reference (no argv)"
            elif fam and fam.startswith("<not-a-command:"):
                word = fam[len("<not-a-command:"):-1]
                if h["kind"] == "documented-command" and (NEG.search(line) or HIST.search(line)):
                    disp, rule = "historical", "R16-documented-non-command-with-negative-or-obsolete-wording"
                elif h["kind"] == "documented-command" and word not in STOP and len(word) > 2:
                    disp, rule = "unresolved", "R15-documented-word-not-in-bd-1.3.1-vocabulary"
                else:
                    disp, rule = "excluded", "R14b-prose-word-after-bd (not a bd command)"
                fam = None
            elif unknown_sub and h["kind"] in ("documented-command", "code-text") and (NEG.search(line) or HIST.search(line)):
                disp, rule = "historical", "R17-subcommand-not-in-bd-1.3.1-with-negative-or-obsolete-wording"
            elif unknown_sub and h["kind"] == "documented-command" and unknown_sub not in STOP and len(unknown_sub) > 2:
                disp, rule = "unresolved", "R17b-documented-subcommand-not-in-bd-1.3.1-vocabulary"
            elif h["kind"] == "env-routing":
                disp, rule = "current", "R4-routing-variable"
            elif fam in UPSTREAM_FAMILIES or (fam == "dolt" and sub in ("push", "pull", "remote", "clone")):
                disp, rule = "excluded", "R5-upstream-or-replication-integration (scope: excluded)"
            elif h["kind"] == "declarative-formula":
                disp, rule = "current", "R6-declarative-formula-input"
            elif h["kind"] == "code-built-command" and fam:
                disp, rule = "current", "R7c-string-built-command (f-string or shell string, e.g. bash -c)"
            elif h["kind"] in ("invocation-argv", "wrapper-call") and fam:
                disp, rule = "current", "R7-static-argv"
            elif h["kind"] == "wrapper-definition":
                disp, rule = "current", "R8-wrapper-definition (argv supplied by wrapper-call rows)"
            elif h["kind"] in ("invocation-argv", "wrapper-call"):
                if h["argv"] and h["argv"][0] == "<dynamic>" and wrapper_defs_in_file:
                    disp, rule = "current", "R8b-wrapper-body (argv supplied by wrapper-call rows)"
                elif h["argv"] and h["argv"][0] == "<dynamic>":
                    disp, rule = "unresolved", "R9-dynamic-argv (subcommand not statically visible)"
                elif not h["argv"]:
                    disp, rule = "current", "R10-tool-presence-or-name-reference (no argv)"
                else:
                    disp, rule = "unresolved", "R9b-unparsed-argv"
            elif fam and HIST.search(line):
                disp, rule = "historical", "R11-historical-wording"
            elif fam:
                disp, rule = "current", "R12-documented-or-textual-command"
            elif h["kind"] == "permission-pattern":
                disp, rule = "current", "R13-permission-pattern"
            else:
                disp, rule = "excluded", "R14-mention-without-command (names the tool, no invocation)"
            excerpt = line.strip()[:200]
            cid = "CS-" + hashlib.sha1(f"{rev}:{path}:{ln}:{h.get('col', 0)}:{h['kind']}".encode()).hexdigest()[:10]
            cands.append({
                "id": cid, "path": path, "line": ln, "rev": rev,
                "excerpt": excerpt, "excerpt_sha256": hashlib.sha256(line.encode()).hexdigest(),
                "stratum": f["stratum"], "language": lang, "role": role, "kind": h["kind"],
                "via": h.get("via"), "argv_static": h["argv"], "family": fam, "subcommand": sub,
                "command": (fam + (" " + sub if sub else "")) if fam else None, "flags": flags,
                "subcommand_not_in_vocabulary": unknown_sub,
                "json": "--json" in flags, "polarity": "negative" if NEG.search(line) else "positive",
                "disposition": disp, "rule": rule, "evidence": "source",
            })

    adj_path = Path(a.manifest).parent / "call-site-adjudications.json"
    adj = {(e["path"], e["line"]): e for e in json.loads(adj_path.read_text())["entries"]} if adj_path.exists() else {}
    used = set()
    for x in cands:
        e = adj.get((x["path"], x["line"]))
        if e and x["disposition"] == "unresolved":
            used.add((x["path"], x["line"]))
            x["auto_rule"], x["disposition"] = x["rule"], e["disposition"]
            x["rule"] = "A-manual-adjudication"
            x["adjudication"] = e["reason"]
    stale = sorted(set(adj) - used)
    if stale:
        print(f"adjudications matched no unresolved row: {stale}", file=sys.stderr)
        return 3

    def count(key):
        c: dict = {}
        for x in cands:
            k = x[key] if not isinstance(key, tuple) else tuple(x[k] for k in key)
            k = "|".join(map(str, k)) if isinstance(k, tuple) else str(k)
            c[k] = c.get(k, 0) + 1
        return dict(sorted(c.items(), key=lambda kv: -kv[1]))

    current_cmds: dict = {}
    for x in cands:
        if x["disposition"] == "current" and x["command"]:
            d = current_cmds.setdefault(x["command"], {"total": 0, "engine": 0, "instruction": 0, "test-or-fixture": 0,
                                                       "documentation": 0, "repo-tooling": 0, "declarative": 0, "json": 0})
            d["total"] += 1
            d[x["role"]] = d.get(x["role"], 0) + 1
            d["json"] += x["json"]
    out = {
        "schema": "plan-007/call-sites/v1",
        "source_rev": rev,
        "method": "probes/scan_call_sites.py over every included blob in capture/source-manifest.json; no sampling",
        "files_scanned": len(files),
        "files_with_candidates": len({x["path"] for x in cands}),
        "counts": {"total": len(cands), "by_disposition": count("disposition"), "by_rule": count("rule"),
                   "by_stratum": count("stratum"), "by_role": count("role"), "by_kind": count("kind"),
                   "by_stratum_disposition": count(("stratum", "disposition"))},
        "current_commands": dict(sorted(current_cmds.items(), key=lambda kv: -kv[1]["total"])),
        "known_gaps": [
            "Line-based: a multi-line argv list is read from the bd line plus one following line only; longer argv tails are truncated (flags may be missing on such rows).",
            "Mock dispatchers matching on argv slices (e.g. land_rehearsal.py `args[:1] == [\"list\"]`, test fakes) are not parsed as commands; they are consumer-shape evidence handled in Issue 1.3.",
            "Python docstrings are not distinguished from code: wrapper names quoted in a docstring can appear as wrapper-call rows (observed: test_cascade_root_resolution.py:17).",
            "Prose disposition (documented vs mention) is heuristic: bd followed by a 1.3.1 command word inside a fence or code span counts as a documented command even when the sentence describes, not prescribes, it. Polarity is a keyword heuristic.",
            "Commands assembled entirely from variables with no `bd` literal or known wrapper name nearby would be missed; a grep for $BD/BD_CMD/program=\"bd\" found none at the pinned rev.",
            "Sub-agent prompts and SKILL.md instructions are consumers only through an agent following them; their rows are instruction evidence, not executed calls.",
            "Vocabulary is bd 1.3.1 help; commands valid only in other bd versions are classified against 1.3.1.",
            "R11 (historical wording) is a keyword heuristic with known false positives: current text that merely contains 'legacy', 'removed' or similar is labelled historical (independent review F7 cites yf-beads-hygiene SKILL.md:210 and SPEC.md:54, yf-beads-upstream UPSTREAM_TRACKING.md:18, yf/src/preflight.rs:823). This affects disposition counts only; the behaviors are covered by contracts (CC-C-20/21, CC-C-07, CC-D-02)."
        ],
        "unresolved": [{"id": x["id"], "path": x["path"], "line": x["line"], "excerpt": x["excerpt"], "rule": x["rule"]}
                       for x in cands if x["disposition"] == "unresolved"],
        "candidates": cands,
    }
    rows = out.pop("candidates")
    head = json.dumps(out, indent=1)[:-2]  # one candidate per line keeps the file diffable
    body = ",\n".join("  " + json.dumps(r, ensure_ascii=False) for r in rows)
    Path(a.out).write_text(head + ',\n "candidates": [\n' + body + "\n ]\n}\n")
    json.loads(Path(a.out).read_text())
    print(json.dumps({"total": len(cands), "by_disposition": out["counts"]["by_disposition"],
                      "unresolved": len(out["unresolved"]), "commands": len(current_cmds)}))
    return 0


if __name__ == "__main__":
    sys.exit(main())
