"""Regenerate bindings-packages.patch from the repo checkout (read-only):
tracked files diff against HEAD (so a file's diff may include earlier
uncommitted steps' edits), new files against /dev/null.
    python3 make_patch.py REPO OUT"""
import subprocess, sys
from pathlib import Path
repo, out = Path(sys.argv[1]), Path(sys.argv[2])
files = [l.strip() for l in (Path(__file__).parent / "changed-files.txt").read_text().splitlines() if l.strip() and not l.startswith("#")]
parts = []
for f in files:
    tracked = subprocess.run(["git", "ls-files", "--error-unmatch", f], cwd=repo, capture_output=True).returncode == 0
    cmd = ["git", "diff", "HEAD", "--", f] if tracked else ["git", "diff", "--no-index", "--", "/dev/null", f]
    parts.append(subprocess.run(cmd, cwd=repo, capture_output=True, text=True).stdout)
out.write_text("".join(parts))
