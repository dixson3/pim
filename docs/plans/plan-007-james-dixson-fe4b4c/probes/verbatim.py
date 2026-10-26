"""Verbatim evidence wrapper for captured tool output (plan-007 portability repair).

A captured output file `X.txt` is represented as `X.md`:

    ---                                  (OKF frontmatter)
    ...
    ---
    <header prose: command, capture method, original sha256>

    ```text
    <the ORIGINAL CAPTURED BYTES, unmodified>
    ```

Rule: the body is every byte after the first line that is exactly "```text" up to, not including,
the final line that is exactly "```". Captured outputs all end in a newline and contain no
backtick, so the body is unambiguous. `read_verbatim` re-derives the original bytes and checks
them against the `sha256` recorded in the header; a mismatch raises, so the wrapper can be
verified, not trusted.

Why a wrapper at all: the yf-plan portability audit treats a parent traversal or an absolute
path anywhere in a bundle `.md`/`.txt` as a dangling reference, but exempts fenced code. Two
captured help pages contain bd's own documentation examples (`/home/user/...`, `../other-repo`).
They are recorded output, not references this bundle makes, and they must not be edited.
"""
from __future__ import annotations

import hashlib
import re
from pathlib import Path

OPEN = "```text\n"
CLOSE = "```\n"
SHA_RX = re.compile(r"^Original sha256: `([0-9a-f]{64})`$", re.M)


def wrap(original: bytes, *, title: str, command: str, method: str, original_name: str) -> str:
    text = original.decode("utf-8")
    if "`" in text or not text.endswith("\n"):
        raise ValueError("verbatim body must end with a newline and contain no backtick")
    digest = hashlib.sha256(original).hexdigest()
    return (
        "---\n"
        "type: Evidence\n"
        "okf_spec: OKF-PLAN\n"
        f"description: Verbatim captured output of `{command}` (bd 1.3.1), wrapped for portability.\n"
        "---\n"
        f"# Captured output: `{command}`\n\n"
        "Verbatim evidence. The fenced block is the exact captured output, byte for byte; nothing in\n"
        "it was edited or normalized. Any path inside it is bd's own documentation text, not a path\n"
        "on the capturing host and not a reference made by this bundle. Representation and\n"
        "verification: `probes/verbatim.py` (bundle-root path).\n\n"
        f"Command: `{command}`\n\n"
        f"Capture method: {method}\n\n"
        f"Originally retained as: `{original_name}`\n\n"
        f"Original sha256: `{digest}`\n\n"
        + OPEN + text + CLOSE
    )


def read_verbatim(path: Path) -> bytes:
    doc = path.read_text(encoding="utf-8")
    start = doc.index(OPEN) + len(OPEN)
    if not doc.endswith(CLOSE):
        raise ValueError(f"{path}: wrapper does not end with the closing fence")
    body = doc[start:len(doc) - len(CLOSE)].encode("utf-8")
    m = SHA_RX.search(doc[:start])
    if not m:
        raise ValueError(f"{path}: no 'Original sha256' header")
    if hashlib.sha256(body).hexdigest() != m.group(1):
        raise ValueError(f"{path}: verbatim body does not match its recorded sha256")
    return body
