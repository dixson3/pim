"""Regenerate owner-runtime.patch: the isolated diff of plan step
owner-runtime against the working tree it started from.

New files diff against /dev/null. For files that earlier steps had already
modified, the pre-step text is reconstructed by removing exactly the blocks
this step inserted (each removal must match exactly once). Verify with:
  patch -p1 -R --dry-run < owner-runtime.patch   (from the repo root)
Usage: uv run --no-project python make_patch.py <repo> <out.patch>
"""
import difflib, re, sys
from pathlib import Path

repo, out = Path(sys.argv[1]), Path(sys.argv[2])

NEW = sorted(
    [str(p.relative_to(repo)) for p in (repo / "crates/pim-owner").rglob("*") if p.is_file()]
    + ["crates/pim-ladybug/tests/recovery_contract.rs", "crates/pim-cli/tests/owner_cli.rs"]
)

def cut(text, start, end_incl, path):
    """Remove from the line starting `start` through the first following
    line equal to `end_incl` (inclusive)."""
    lines = text.splitlines(keepends=True)
    idx = [i for i, l in enumerate(lines) if l.startswith(start)]
    assert len(idx) == 1, (path, start, idx)
    i = idx[0]
    j = next(k for k in range(i, len(lines)) if lines[k].rstrip("\n") == end_incl)
    return "".join(lines[:i] + lines[j + 1:])

def drop(text, block, path):
    assert text.count(block) == 1, (path, block[:60])
    return text.replace(block, "")

def before(path, text):
    if path == "Cargo.toml":
        return drop(text, '    "crates/pim-owner",\n', path)
    if path == "Cargo.lock":
        m = re.search(r'\[\[package\]\]\nname = "pim-owner"\n.*?\n\n', text, re.S)
        assert m, "pim-owner lock block"
        text = text[: m.start()] + text[m.end():]
        m = re.search(r'(\[\[package\]\]\nname = "pim-cli"\n.*?\n\n)', text, re.S)
        blk = m.group(1)
        assert blk.count(' "pim-owner",\n') == 1
        return text.replace(blk, blk.replace(' "pim-owner",\n', ""))
    if path == "crates/pim-app/src/builtins/mod.rs":
        return drop(text, '    "owner",\n', path)
    if path == "crates/pim-app/src/args.rs":
        new = ('            // it has no JSON-args binding surface yet (P8 gap). `owner`\n'
               '            // (per-store owner lifecycle, plan ladybugdb-option-b) is\n'
               '            // CLI-only administration with no binding surface.\n'
               '            .filter(|v| !matches!(*v, "status" | "help" | "doc" | "owner"))\n')
        old = ('            // it has no JSON-args binding surface yet (P8 gap).\n'
               '            .filter(|v| !matches!(*v, "status" | "help" | "doc"))\n')
        assert text.count(new) == 1
        return text.replace(new, old)
    if path == "crates/pim-cli/Cargo.toml":
        return drop(text, 'pim-owner = { path = "../pim-owner" }\n', path)
    if path == "crates/pim-cli/src/main.rs":
        text = cut(text, "    /// Per-store LadybugDB owner lifecycle", "    Owner(pim_owner::cli::OwnerCmd),", path)
        text = cut(text, "        Command::Owner(_) => Err(", "        )),", path)
        text = cut(text, "    if let Command::Owner(cmd) = &cli.command {", "    }", path)
        text = cut(text, "/// `pim owner ...`: the per-store owner entrypoints.", "}", path)
        assert text.count("\n\n\nfn cwd()") == 1
        return text.replace("\n\n\nfn cwd()", "\n\nfn cwd()")
    if path == "crates/pim-ladybug/src/store.rs":
        text = cut(text, "    /// Inside the commit's native write transaction, after every row was", "    HangAfterCommit,", path)
        text = cut(text, "/// Test-only: announce a hang point and block forever.", "}", path)
        text = cut(text, "    /// Checkpoint the WAL into the database file (orderly shutdown).", "    }", path)
        lines = text.splitlines(keepends=True)
        res, i = [], 0
        while i < len(lines):
            if (lines[i].strip() == '#[cfg(feature = "fault-injection")]' and i + 3 < len(lines)
                    and "Fault::Hang" in lines[i + 1]):
                i += 4
                continue
            res.append(lines[i]); i += 1
        return "".join(res).replace("\n\n\n", "\n\n")
    raise SystemExit(f"no reversal for {path}")

MODIFIED = ["Cargo.toml", "Cargo.lock", "crates/pim-app/src/builtins/mod.rs",
            "crates/pim-app/src/args.rs", "crates/pim-cli/Cargo.toml",
            "crates/pim-cli/src/main.rs", "crates/pim-ladybug/src/store.rs"]

chunks = []
for path in MODIFIED:
    cur = (repo / path).read_text()
    old = before(path, cur)
    chunks += difflib.unified_diff(old.splitlines(True), cur.splitlines(True), f"a/{path}", f"b/{path}")
for path in NEW:
    cur = (repo / path).read_text()
    chunks += difflib.unified_diff([], cur.splitlines(True), "/dev/null", f"b/{path}")
out.write_text("".join(chunks))
print(f"{len(MODIFIED)} modified + {len(NEW)} new files -> {out}")
