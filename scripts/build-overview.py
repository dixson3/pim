#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = ["markdown-it-py==4.0.0"]
# ///
"""Build the standalone PIM reader or check it against its reviewed sources.

Author: James Dixson (dixson3). MIT.
"""

import argparse
import hashlib
import json
import re
import subprocess
from html import escape
from pathlib import Path
from string import Template
from urllib.parse import quote, urlsplit

from markdown_it import MarkdownIt  # pyright: ignore[reportMissingImports]

ROOT = Path(__file__).resolve().parents[1]
GUIDE = ROOT / "docs/overview"
DIAGRAMS = GUIDE / "diagrams"
REPO = "https://github.com/dixson3/pim"
ISSUE = re.compile(re.escape(REPO) + r"/issues/(\d+)\Z")
CHAPTERS = {
    GUIDE / "walkthrough.md": ("walkthrough", "Walkthrough"),
    ROOT / "docs/architecture.md": ("architecture", "Architecture"),
    ROOT / "docs/adr/README.md": ("decisions", "Decision guide"),
    GUIDE / "scope.md": ("scope", "Status & terms"),
}


def read_json(path):
    return json.loads(path.read_text(encoding="utf-8"))


def command(*args):
    return subprocess.check_output(args, cwd=ROOT)


def verify_sources(revision, paths, no_change):
    if not re.fullmatch(r"[0-9a-f]{40}", revision):
        raise ValueError("baseline.json needs a full commit SHA")
    # Compare both inventories to catch a newly accepted or withdrawn ADR before
    # anyone has added it to the guide's evidence lists.
    adr_dir = "docs/adr"
    pinned = set(command("git", "ls-tree", "-r", "--name-only", revision, adr_dir).decode().splitlines())
    current = {p.relative_to(ROOT).as_posix() for p in (ROOT / adr_dir).rglob("*.md")}
    if current != {p for p in pinned if p.endswith(".md")}:
        raise ValueError(f"ADR inventory changed. Review {sorted(current.symmetric_difference(pinned))}")
    numbered = {p for p in current if Path(p).name[:4].isdigit()}
    if not no_change.keys() <= numbered or not all(reason.strip() for reason in no_change.values()):
        raise ValueError("Each ADR no-change record needs a current path and a reason")
    missing = numbered - paths - no_change.keys()
    if missing:
        raise ValueError(f"ADRs without reader evidence: {sorted(missing)}")
    for path in sorted(paths | numbered):
        pinned_bytes = command("git", "show", f"{revision}:{path}")
        if (ROOT / path).read_bytes() != pinned_bytes:
            raise ValueError(f"Stale source pin: {path} differs from {revision[:12]}. Review its impact.")


def issue_snapshot(url):
    number = url.rsplit("/", 1)[1]
    issue = json.loads(command("gh", "api", f"repos/dixson3/pim/issues/{number}"))
    return {"title": issue["title"], "state": issue["state"],
            "body_sha256": hashlib.sha256((issue["body"] or "").encode()).hexdigest()}


def issue_evidence(urls, args):
    path = GUIDE / "issues.json"
    if args.record_issues or args.check_issues:
        live = {url: issue_snapshot(url) for url in sorted(urls)}
        if args.record_issues:
            path.write_text(json.dumps(live, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        elif read_json(path) != live:
            raise ValueError("Issue evidence changed. Review issue titles, states and descriptions.")
    snapshots = read_json(path)
    if snapshots.keys() != urls:
        raise ValueError("Issue inventory differs from issues.json. Review and record the cited issues.")
    return snapshots


def issue_notes(snapshots):
    links = []
    for source, evidence in snapshots.items():
        number = source.rsplit("/", 1)[1]
        label = f"#{number} · {evidence['title']} ({evidence['state']} at review)"
        links.append(f'<li><a href="{escape(source)}">{escape(label)}</a></li>')
    return '<details><summary>Issue status at review</summary><ul>' + ''.join(links) + '</ul></details>'


def diagram_viewers(diagrams):
    receipt = read_json(DIAGRAMS / "receipt.json")
    records = {r["file"]: r for r in receipt["diagrams"]}
    if receipt["archify_version"] != "3.3.5" or records.keys() != {d["file"] for d in diagrams}:
        raise ValueError("Diagram inventory or Archify version differs from the reviewed receipt")
    checks = dict.fromkeys(("validate", "deliver", "check", "browser-check", "offline_srcdoc", "portable_paths"), "pass")
    for diagram in diagrams:
        record = records[diagram["file"]]
        candidate = (DIAGRAMS / diagram["candidate"]).read_bytes()
        viewer = (DIAGRAMS / diagram["file"]).read_bytes()
        if (record["candidate"] != diagram["candidate"] or record["checks"] != checks
                or record["candidate_sha256"] != hashlib.sha256(candidate).hexdigest()
                or record["file_sha256"] != hashlib.sha256(viewer).hexdigest() or record["bytes"] != len(viewer)):
            raise ValueError(f"Diagram changed since verification: {diagram['file']}")
        yield diagram, viewer.decode()


def chapter_html(path, revision, viewers, paths, urls):
    md = MarkdownIt("commonmark", {"html": False})
    tokens = md.parse(path.read_text(encoding="utf-8"))
    for i, token in enumerate(tokens):
        if token.type in {"heading_open", "heading_close"}:
            token.tag = f"h{int(token.tag[1:]) + 1}"
        children = token.children or []
        for link in children:
            if link.type != "link_open":
                continue
            href = str(link.attrGet("href"))
            target = urlsplit(href)
            if target.scheme == "https":
                if ISSUE.fullmatch(href):
                    urls.add(href)
                continue
            if target.scheme or target.netloc or not target.path:
                raise ValueError(f"Unsupported link in {path.name}: {href}")
            local = (path.parent / target.path).resolve()
            if local in CHAPTERS:
                link.attrSet("href", f"#{CHAPTERS[local][0]}")
            elif local in viewers:
                if len(children) != 3 or tokens[i - 1].type != "paragraph_open":
                    raise ValueError(f"Diagram must be a standalone Markdown link: {href}")
                tokens[i - 1].hidden = tokens[i + 1].hidden = True
                token.type, token.content = "html_block", viewers.pop(local)
                token.children = None
            else:
                relative = local.relative_to(ROOT).as_posix()
                paths.add(relative)
                fragment = f"#{target.fragment}" if target.fragment else ""
                link.attrSet("href", f"{REPO}/blob/{revision}/{quote(relative)}{fragment}")
    return md.renderer.render(tokens, md.options, {})


def render(args):
    baseline = read_json(GUIDE / "baseline.json")
    revision = baseline["revision"]
    if not baseline["impact"].strip():
        raise ValueError("Record the overview impact or no-change rationale in baseline.json")
    diagrams = read_json(DIAGRAMS / "index.json")
    paths = {p for diagram in diagrams for p in diagram["sources"]}
    urls = set()
    viewers = {}
    for diagram, html in diagram_viewers(diagrams):
        title = escape(diagram["title"])
        viewer = re.sub(r"[ \t]+(?=\n)", lambda m: m[0].replace(" ", "&#32;").replace("\t", "&#9;"), escape(html))
        viewers[DIAGRAMS / diagram["file"]] = (
            f'<figure><figcaption><strong>{title}</strong><p>{escape(diagram["summary"])}</p></figcaption>'
            f'<iframe sandbox="allow-scripts" title="{title}" srcdoc="{viewer}"></iframe></figure>')
    tabs, panels = [], []
    for path, (key, label) in CHAPTERS.items():
        body = chapter_html(path, revision, viewers, paths, urls)
        tabs.append(f'<a id="tab-{key}" role="tab" aria-controls="{key}" href="#{key}">{escape(label)}</a>')
        panels.append(f'<section role="tabpanel" id="{key}" aria-labelledby="tab-{key}" tabindex="0">{body}</section>')
    if viewers:
        raise ValueError(f"Missing diagram embeds: {list(viewers)}")
    verify_sources(revision, paths, baseline.get("adr_no_change", {}))
    snapshots = issue_evidence(urls, args)
    template = Template((GUIDE / "reader.html.in").read_text(encoding="utf-8"))
    return template.substitute(tabs='\n'.join(tabs), panels='\n'.join(panels), issue_notes=issue_notes(snapshots),
                               revision_url=f"{REPO}/commit/{revision}", revision_short=revision[:12])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="compare to the published HTML without rewriting it")
    options = parser.add_mutually_exclusive_group()
    options.add_argument("--record-issues", action="store_true", help="record reviewed issue titles, states and body hashes using gh")
    options.add_argument("--check-issues", action="store_true", help="compare the saved issue pins with GitHub using gh")
    args = parser.parse_args()
    page = render(args).encode()
    output = GUIDE / "index.html"
    if args.check:
        if output.read_bytes() != page:
            raise ValueError("The published overview differs. Rebuild with uv run scripts/build-overview.py")
    else:
        output.write_bytes(page)
    print(f"Overview verified ({len(page):,} bytes, sha256 {hashlib.sha256(page).hexdigest()})")


if __name__ == "__main__":
    try:
        main()
    except (ValueError, KeyError, OSError, subprocess.CalledProcessError) as error:
        raise SystemExit(str(error)) from error
