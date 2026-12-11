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
from urllib.parse import quote, unquote, urlsplit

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
    GUIDE / "scope.md": ("scope", "Capabilities & gaps"),
}

# Keep all product and maintainer guides browsable without a server. Repository
# policy files and the planning archive are outside the product documentation.
LIBRARY = {
    "Getting started": ["README.md", "docs/tutorial.md", "docs/tutorial/**/*.md"],
    "App and document reference": ["apps/*.md", "docs/pim-edn/**/*.md"],
    "EDN definitions and example graphs": ["apps/**/*.edn", "docs/tutorial/**/*.edn", "examples/calculator/*.edn",
                                           "crates/pim-app/tests/fixtures/s02-instance-issue-plan.edn"],
    "Clients and examples": ["crates/*/README.md", "examples/*/README.md", "skills/pim/*.md"],
    "Architecture decisions": ["docs/adr/*.md"],
    "History and documentation maintenance": ["docs/**/*.md"],
}


def page_slug(text):
    return re.sub(r"[^\w -]", "", text.lower()).strip().replace(" ", "-")


def library_pages():
    groups = {}
    seen = set(CHAPTERS)
    for group, patterns in LIBRARY.items():
        pages = []
        for pattern in patterns:
            for path in sorted(ROOT.glob(pattern), key=lambda p: (p.name != "README.md", p)):
                if path not in seen:
                    pages.append(path)
                    seen.add(path)
        groups[group] = pages
    return groups


def doc_id(path):
    return 'doc-' + '-'.join(path.relative_to(ROOT).with_suffix('').parts).lower()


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
        if (ROOT / path).is_dir():
            command("git", "cat-file", "-e", f"{revision}:{path}")
            continue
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


def document_link(href, path, pages, revision, paths, urls):
    target = urlsplit(href)
    if target.scheme in {"https", "http", "mailto"}:
        if ISSUE.fullmatch(href) and path in CHAPTERS:
            urls.add(href)
        return href
    if target.scheme or target.netloc:
        raise ValueError(f"Unsupported link in {path.name}: {href}")
    local = (path.parent / unquote(target.path)).resolve() if target.path else path
    if local.is_dir() and local / 'README.md' in pages:
        local /= 'README.md'
    if local == GUIDE / 'index.html':
        return '#' + (target.fragment or 'walkthrough')
    fragment = unquote(target.fragment)
    if local in pages:
        if local.parent == ROOT / 'docs/adr' and local.name[:4].isdigit():
            paths.add(local.relative_to(ROOT).as_posix())
        return '#' + pages[local] + ('--' + fragment if fragment else '')
    if not local.exists() or local.suffix == '.md':
        raise ValueError(f"Missing documentation target in {path.relative_to(ROOT)}: {href}")
    relative = local.relative_to(ROOT).as_posix()
    paths.add(relative)
    kind = 'tree' if local.is_dir() else 'blob'
    return f"{REPO}/{kind}/{revision}/{quote(relative)}" + ('#' + target.fragment if fragment else '')


def chapter_html(path, pages, revision, viewers, paths, urls):
    md = MarkdownIt("commonmark", {"html": False}).enable('table')
    source = path.read_text(encoding="utf-8")
    if path.suffix == '.edn':
        paths.add(path.relative_to(ROOT).as_posix())
        return path.name, f'<h2>{escape(path.name)}</h2><pre tabindex="0"><code>{escape(source)}</code></pre>'
    if source.startswith('---\n'):
        source = source.split('\n---\n', 1)[1]
    tokens = md.parse(source)
    title = None
    anchors = set()
    for i, token in enumerate(tokens):
        if token.type in {"heading_open", "heading_close"}:
            if token.type == 'heading_open':
                heading = tokens[i + 1].content
                if title is None:
                    title = heading
                base = page_slug(heading)
                slug = base
                n = 1
                while slug in anchors:
                    slug = f'{base}-{n}'
                    n += 1
                anchors.add(slug)
                token.attrSet('id', pages[path] + '--' + slug)
                token.attrSet('tabindex', '-1')
            token.tag = f"h{min(int(token.tag[1:]) + 1, 6)}"
        children = token.children or []
        for link in children:
            if link.type != "link_open":
                continue
            href = str(link.attrGet("href"))
            local = (path.parent / href).resolve() if href.startswith('diagrams/') else None
            if path == GUIDE / 'walkthrough.md' and local is not None and local in viewers:
                if len(children) != 3 or tokens[i - 1].type != "paragraph_open":
                    raise ValueError(f"Diagram must be a standalone Markdown link: {href}")
                tokens[i - 1].hidden = tokens[i + 1].hidden = True
                token.type, token.content = "html_block", viewers.pop(local)
                token.children = None
            else:
                link.attrSet('href', document_link(href, path, pages, revision, paths, urls))
    body = md.renderer.render(tokens, md.options, {}).replace('<pre>', '<pre tabindex="0">')
    if not title:
        raise ValueError(f'Missing title in {path}')
    return title, body


def calculator_demo(paths):
    directory = ROOT / 'examples/calculator'
    html_file = directory / 'index.html'
    module = directory / 'calculator.mjs'
    paths.update(p.relative_to(ROOT).as_posix() for p in (html_file, module))
    html = html_file.read_text(encoding='utf-8')
    # srcdoc cannot resolve a sibling module in a standalone copy. Import the
    # exact example source as a data URL so the demo and its tests share code.
    specifier = "from './calculator.mjs'"
    if html.count(specifier) != 1:
        raise ValueError('Review the embedded calculator module import')
    uri = 'data:text/javascript,' + quote(module.read_text(encoding='utf-8'), safe='')
    html = html.replace(specifier, 'from "' + uri + '"')
    return f'<iframe class="calculator" title="Try the calculator" sandbox="allow-scripts allow-forms" srcdoc="{escape(html)}"></iframe>'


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
    groups = library_pages()
    pages = {p: chapter[0] for p, chapter in CHAPTERS.items()}
    pages.update({p: doc_id(p) for group in groups.values() for p in group})
    if len(set(pages.values())) != len(pages):
        raise ValueError('Duplicate chapter or document ID')
    tabs, panels = [], []

    def panel(key, label, body):
        tabs.append(f'<a id="tab-{key}" role="tab" aria-controls="{key}" href="#{key}">{escape(label)}</a>')
        panels.append(f'<section role="tabpanel" id="{key}" aria-labelledby="tab-{key}" tabindex="0">{body}</section>')

    for path, (key, label) in CHAPTERS.items():
        _, body = chapter_html(path, pages, revision, viewers, paths, urls)
        panel(key, label, body)
    index, articles = [], []
    for group, documents in groups.items():
        items = []
        for path in documents:
            title, body = chapter_html(path, pages, revision, viewers, paths, urls)
            key = pages[path]
            if path == ROOT / 'examples/calculator/README.md':
                body += calculator_demo(paths)
            items.append(f'<li><a href="#{key}">{escape(title)}</a></li>')
            articles.append(f'<article class="library-page" id="{key}" tabindex="-1">'
                            f'<a href="#library">All documentation</a>{body}</article>')
        index.append(f'<section><h3>{escape(group)}</h3><ul>{"".join(items)}</ul></section>')
    catalog = '<nav id="library-index" aria-label="Documentation index"><h2>Documentation library</h2>'
    panel('library', 'Documentation library', catalog + ''.join(index) + '</nav>' + ''.join(articles))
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
