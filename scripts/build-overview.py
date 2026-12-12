#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = ["markdown-it-py==4.0.0"]
# ///
"""Build the standalone PIM reader or check it against its reviewed sources.

Author: James Dixson (dixson3). MIT.
"""

import argparse
import base64
import hashlib
import json
import re
import subprocess
import sys
from html import escape
from pathlib import Path
from string import Template
from urllib.parse import quote, unquote, urlsplit
from zipfile import is_zipfile

from markdown_it import MarkdownIt  # pyright: ignore[reportMissingImports]

ROOT = Path(__file__).resolve().parents[1]
GUIDE = ROOT / "docs/overview"
DIAGRAMS = GUIDE / "diagrams"
REPO = "https://github.com/dixson3/pim"
ISSUE = re.compile(re.escape(REPO) + r"/issues/(\d+)\Z")
REVIEW_DIR = ROOT / 'examples/review-processes'
REVIEW_GUIDES = tuple(REVIEW_DIR / f'{name}.md' for name in ('plan-review', 'code-review', 'prosevoice'))
CASE_DIR = ROOT / 'examples/momotron-calculator'
CASE_ARCHIVE = CASE_DIR / 'calculator-run.zip'
CASE_GROUP = 'Calculator case files'
CHAPTERS = {
    'rationale': ('Rationale', (GUIDE / 'rationale.md',)),
    'architecture': ('Architecture', (ROOT / 'docs/architecture.md',)),
    'process-memory': ('Process memory examples', REVIEW_GUIDES),
    'calculator-case': ('Calculator case', (CASE_DIR / 'README.md',)),
    'walkthrough': ('Walkthrough', (GUIDE / 'walkthrough.md',)),
    'decisions': ('Decision guide', (ROOT / 'docs/adr/README.md',)),
    'scope': ('Capabilities & gaps', (GUIDE / 'scope.md',)),
}
CHAPTER_DOCS = {path: key for key, (_, sources) in CHAPTERS.items() for path in sources}

# Keep all product and maintainer guides browsable without a server. Repository
# policy files and the planning archive are outside the product documentation.
LIBRARY = {
    "Getting started": ["README.md", "docs/overview/beads.md", "docs/tutorial.md", "docs/tutorial/**/*.md"],
    "Worked examples": ["examples/calculator/README.md", "examples/calculator/calculator-plan.edn",
                        "examples/calculator/test-suite.edn", "examples/calculator/plan_demo.py", "examples/review-processes/*.md",
                        "examples/review-processes/*.edn", "examples/review-processes/verify.sh", "examples/review-processes/*.jq",
                        "examples/review-processes/premise_fingerprint.py", "examples/review-processes/premise_fingerprint.LICENSE"],
    "App and document reference": ["apps/*.md", "docs/pim-edn/**/*.md"],
    "EDN definitions and example graphs": ["apps/**/*.edn", "docs/tutorial/**/*.edn", "examples/calculator/*.edn",
                                           "crates/pim-app/tests/fixtures/s02-instance-issue-plan.edn"],
    "Clients and examples": ["crates/*/README.md", "examples/*/README.md", "skills/pim/*.md"],
    "Architecture decisions": ["docs/adr/*.md"],
    "History and documentation maintenance": ["docs/**/*.md", "docs/overview/content.json", "docs/overview/diagrams/*.py"],
}


def page_slug(text):
    return re.sub(r"[^\w -]", "", text.lower()).strip().replace(" ", "-")


def case_files():
    # Case inputs are text, except for the published Momotron run archive.
    names = command('git', 'ls-files', '-z', '--cached', '--others', '--exclude-standard',
                    '--', CASE_DIR.relative_to(ROOT).as_posix()).decode().split('\0')
    files = {ROOT / name for name in names if name}
    files.add(CASE_ARCHIVE)  # A contributor's global Git excludes may ignore *.zip.
    files.discard(CASE_DIR / 'README.md')
    return sorted(path for path in files if path.is_file() and not path.is_symlink()
                  and not any(part.startswith('.') for part in path.relative_to(CASE_DIR).parts))


def library_pages():
    groups = {}
    case = case_files()
    seen = (set(CHAPTER_DOCS) - set(REVIEW_GUIDES)) | set(case)
    for group, patterns in LIBRARY.items():
        pages = []
        for pattern in patterns:
            for path in sorted(ROOT.glob(pattern), key=lambda p: (p.name != "README.md", p)):
                if path not in seen:
                    pages.append(path)
                    seen.add(path)
        groups[group] = pages
        if group == 'Worked examples':
            groups[CASE_GROUP] = case
    return groups


def doc_id(path):
    if CASE_DIR in path.parents:
        name = path.relative_to(ROOT).as_posix().lower()
        return 'doc-' + re.sub(r'[^a-z0-9._]+', '-', name)
    key = 'doc-' + '-'.join(path.relative_to(ROOT).with_suffix('').parts).lower()
    # Preserve the existing deep links to standalone definitions when adding a
    # worked narrative of the same name.
    if path.suffix == '.md' and path.with_suffix('.edn').is_file():
        return key + '-guide'
    if path.suffix == '.LICENSE':
        return key + '-license'
    return key


def read_json(path):
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as error:
        raise ValueError(f"Invalid JSON in {path}: {error}") from error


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
    try:
        issue = json.loads(command("gh", "api", f"repos/dixson3/pim/issues/{number}"))
    except json.JSONDecodeError as error:
        raise ValueError(f"GitHub returned invalid JSON for {url}: {error}") from error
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


def diagram_figures(diagrams):
    # Check that every SVG can be reproduced from the maintained drawings.
    command(sys.executable, str(DIAGRAMS / 'verify.py'))
    figures = {}
    for path, diagram in diagrams.items():
        title = escape(diagram['title'])
        description = ''.join(f'<p>{escape(line)}</p>' for line in diagram['description'])
        figures[path] = (
            f'<figcaption><strong>{title}</strong><p>{escape(diagram["summary"])}</p></figcaption>'
            f'{path.read_text(encoding="utf-8")}<details><summary>Read the diagram in words</summary>'
            f'{description}</details>')
    return figures


def document_link(href, path, pages, revision, paths, urls):
    target = urlsplit(href)
    if target.scheme in {"https", "http", "mailto"}:
        if ISSUE.fullmatch(href) and path in CHAPTER_DOCS:
            urls.add(href)
        return href
    if target.scheme or target.netloc:
        raise ValueError(f"Unsupported link in {path.name}: {href}")
    local = (path.parent / unquote(target.path)).resolve() if target.path else path
    if local.is_dir() and local / 'README.md' in pages:
        local /= 'README.md'
    if local == GUIDE / 'index.html':
        return '#' + (target.fragment or next(iter(CHAPTERS)))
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


def diagram_paragraph(children, figures, path, pages):
    """Keep adjacent diagrams together for comparison at wider reader sizes."""
    images = [item for item in children if item.type == 'image']
    if not images:
        return None
    if any(item.type not in {'image', 'softbreak'} for item in children):
        raise ValueError(f'Put each diagram or comparison pair in its own paragraph in {path}')
    drawings = []
    for item in images:
        asset = (path.parent / str(item.attrGet('src'))).resolve()
        body = figures.pop(asset, None)
        if body is None:
            raise ValueError(f'Missing or repeated diagram {asset.name} in {path.relative_to(ROOT)}')
        drawings.append(f'<figure id="{pages[asset]}" tabindex="-1">{body}</figure>')
    if len(drawings) == 1:
        return drawings[0]
    return '<div class="diagram-pair">' + ''.join(drawings) + '</div>'


def source_listing(path, paths):
    if path == CASE_ARCHIVE:
        if not is_zipfile(path):
            raise ValueError(f'Invalid calculator run archive: {path}')
        data = path.read_bytes()
        encoded = base64.b64encode(data).decode('ascii')
        return path.name, (f'<h2>{path.name}</h2><p>{len(data):,} bytes · SHA-256 '
                           f'<code>{hashlib.sha256(data).hexdigest()}</code></p>'
                           f'<a id="case-run-download" download="{path.name}" '
                           f'href="data:application/zip;base64,{encoded}">Download {path.name}</a>')
    # Shipped EDNs are implementation evidence. Other library listings are
    # editable reader sources, embedded verbatim alongside the Markdown.
    if (path.suffix == '.edn' and
            (ROOT / 'examples' not in path.parents or path == ROOT / 'examples/calculator/review.graph.edn')):
        paths.add(path.relative_to(ROOT).as_posix())
    source = path.read_text(encoding='utf-8')
    layout = ' class="long-lines"' if any(len(line) > 4096 for line in source.split('\n')) else ''
    title = path.relative_to(CASE_DIR).as_posix() if CASE_DIR in path.parents else path.name
    return title, (f'<h2>{escape(title)}</h2><pre{layout} tabindex="0">'
                   f'<code class="language-{escape(path.suffix[1:])}">{escape(source, quote=False)}</code></pre>')


def chapter_html(path, pages, revision, viewers, paths, urls, heading_offset=1):
    if path.suffix != '.md':
        return source_listing(path, paths)
    md = MarkdownIt('commonmark', {'html': False}).enable('table')
    source = path.read_text(encoding='utf-8')
    if source.startswith('---\n'):
        source = source.split('\n---\n', 1)[1]
    tokens = md.parse(source)
    definition = CASE_DIR / 'plan.edn' if path == CASE_DIR / 'README.md' else path.with_suffix('.edn')
    if path == CASE_DIR / 'README.md' or (path.parent == REVIEW_DIR and definition.is_file()):
        edn = definition.read_text(encoding='utf-8')
        if not any(token.type == 'fence' and token.content == edn for token in tokens):
            raise ValueError(f'Update the full EDN listing in {path.name} to match {definition.name}')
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
            token.tag = f"h{min(int(token.tag[1:]) + heading_offset, 6)}"
        children = token.children or []
        if token.type == 'inline':
            drawing = diagram_paragraph(children, viewers, path, pages)
            if drawing:
                tokens[i - 1].hidden = tokens[i + 1].hidden = True
                token.type, token.content, token.children = 'html_block', drawing, None
                continue
        for link in children:
            if link.type == 'link_open':
                href = str(link.attrGet('href'))
                destination = document_link(href, path, pages, revision, paths, urls)
                link.attrSet('href', destination)
                if CASE_ARCHIVE in pages and destination == '#' + pages[CASE_ARCHIVE]:
                    link.attrSet('data-case-download', '')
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


def review_chapter(label, sources, documents, pages):
    links, articles = [], []
    for path in sources:
        title, body = documents[path]
        links.append(f'<li><a href="#{pages[path]}">{escape(title)}</a></li>')
        articles.append(f'<article id="{pages[path]}" tabindex="-1">{body}</article>')
    return (f'<h2>{escape(label)}</h2><nav aria-label="Review examples"><ul>{"".join(links)}</ul></nav>'
            + ''.join(articles))


def case_file_navigation(files, pages):
    items = []
    for path in files:
        download = ' data-case-download' if path == CASE_ARCHIVE else ''
        label = escape(path.relative_to(CASE_DIR).as_posix())
        items.append(f'<li><a href="#{pages[path]}"{download}>{label}</a></li>')
    return f'<nav aria-label="Calculator case files"><h3>Case files</h3><ul>{"".join(items)}</ul></nav>'


def render(args):
    baseline = read_json(GUIDE / "baseline.json")
    revision = baseline["revision"]
    if not baseline["impact"].strip():
        raise ValueError("Record the overview impact or no-change rationale in baseline.json")
    manifest = read_json(GUIDE / 'content.json')
    diagrams = {DIAGRAMS / item['file']: item for item in manifest['diagrams']}
    diagrams.update({ROOT / item['file']: item for item in manifest['example_diagrams']})
    paths = {p for diagram in diagrams.values() for p in diagram['sources']}
    urls = set()
    viewers = diagram_figures(diagrams)
    groups = library_pages()
    pages = dict(CHAPTER_DOCS)
    pages.update({p: doc_id(p) for group in groups.values() for p in group})
    # A plain Markdown link to an SVG opens the drawing within its narrative.
    # Existing walkthrough figure URLs stay valid in copied readers.
    for asset, diagram in diagrams.items():
        if asset.parent == DIAGRAMS:
            pages[asset] = 'walkthrough--' + asset.stem
        else:
            pages[asset] = pages[ROOT / diagram['page']] + '--figure-' + asset.stem
    if len(set(pages.values())) != len(pages):
        raise ValueError('Duplicate chapter or document ID')
    tabs, panels = [], []

    def panel(key, label, body):
        tabs.append(f'<a id="tab-{key}" role="tab" aria-controls="{key}" href="#{key}">{escape(label)}</a>')
        panels.append(f'<section role="tabpanel" id="{key}" aria-labelledby="tab-{key}" tabindex="0">{body}</section>')

    documents = {path: chapter_html(path, pages, revision, viewers, paths, urls,
                                    heading_offset=2 if path in REVIEW_GUIDES else 1)
                 for path in pages if path not in diagrams}
    for key, (label, sources) in CHAPTERS.items():
        if key == 'process-memory':
            body = review_chapter(label, sources, documents, pages)
        else:
            _, body = documents[sources[0]]
        if key == 'calculator-case':
            body += case_file_navigation(groups[CASE_GROUP], pages)
        panel(key, label, body)
    index, articles = [], []
    for group, members in groups.items():
        items = []
        for path in members:
            key = pages[path]
            title, body = documents[path]
            if group == CASE_GROUP:
                title = path.relative_to(CASE_DIR).as_posix()
            items.append(f'<li><a href="#{key}">{escape(title)}</a></li>')
            if path in CHAPTER_DOCS:
                continue
            if path == ROOT / 'examples/calculator/README.md':
                body += calculator_demo(paths)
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
