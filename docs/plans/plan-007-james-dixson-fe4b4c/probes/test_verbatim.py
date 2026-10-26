"""Every verbatim help wrapper re-derives its original captured bytes (plan-007 portability repair)."""
from __future__ import annotations

import hashlib
import re
import sys
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from verbatim import read_verbatim, wrap  # noqa: E402

HELP = HERE.parent / "evidence" / "bd-1.3.1-help"


class Wrappers(unittest.TestCase):
    def test_all_captures_verify_against_manifest(self):
        manifest = dict(re.findall(r"^\| `([^`]+\.md)` \| `[^`]+` \| `([0-9a-f]{64})` \|$",
                                   (HELP / "captures.md").read_text(), re.M))
        wrappers = sorted(p for p in HELP.glob("*--help.md"))
        self.assertEqual(len(wrappers), 51)
        self.assertEqual(set(manifest), {p.name for p in wrappers})
        for p in wrappers:
            with self.subTest(p.name):
                self.assertEqual(hashlib.sha256(read_verbatim(p)).hexdigest(), manifest[p.name])
        self.assertFalse(list(HELP.glob("*.txt")), "no unwrapped captures may remain")

    def test_documented_examples_are_preserved_not_edited(self):
        self.assertIn(b"/home/user/.beads-dolt/myproject", read_verbatim(HELP / "bd-dolt--help.md"))
        self.assertIn(b"../other-repo", read_verbatim(HELP / "bd-repo--help.md"))

    def test_tampered_body_is_rejected(self):
        import tempfile
        d = Path(tempfile.mkdtemp())
        p = d / "x.md"
        p.write_text(wrap(b"original\n", title="t", command="bd x --help", method="m", original_name="x.txt"))
        self.assertEqual(read_verbatim(p), b"original\n")
        p.write_text(p.read_text().replace("original\n```", "edited\n```"))
        with self.assertRaises(ValueError):
            read_verbatim(p)


if __name__ == "__main__":
    unittest.main()
