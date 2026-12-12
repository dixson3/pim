#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = ["playwright==1.66.0"]
# ///
"""Verify the portable PIM overview with Chromium.

Author: James Dixson (dixson3). MIT.

    uv run --script scripts/test-overview.py
    uv run --script scripts/test-overview.py path/to/index.html --axe path/to/axe.min.js

Install the matching Chromium once with
    uv run --with playwright==1.66.0 playwright install chromium --only-shell

Only the input HTML is copied into the offline browser's directory. The library,
its links and chapter history must work from that copy. Remote citations are not fetched.
"""

import argparse
import hashlib
import json
import re
import shutil
import subprocess
import sys
from collections import Counter
from pathlib import Path
from tempfile import TemporaryDirectory
from urllib.parse import unquote, urlsplit

from playwright.sync_api import (
    Browser,
    Error,
    Frame,
    Locator,
    Page,
    Route,
    expect,
    sync_playwright,
)

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_GUIDE = ROOT / "docs/overview/index.html"
NONEMPTY = re.compile(r"\S")
TIMEOUT = 5_000
CHAPTER_SOURCES = {
    'docs/overview/rationale.md': 'rationale',
    'docs/architecture.md': 'architecture',
    'examples/momotron-calculator/README.md': 'calculator-case',
    'docs/overview/walkthrough.md': 'walkthrough',
    'docs/adr/README.md': 'decisions',
    'docs/overview/scope.md': 'scope',
}


CHAPTER_ORDER = ['rationale', 'architecture', 'process-memory', 'calculator-case',
                 'walkthrough', 'decisions', 'scope', 'library']
CASE_DIR = ROOT / 'examples/momotron-calculator'
CASE_ARCHIVE = CASE_DIR / 'calculator-run.zip'
REVIEW_DIR = 'examples/review-processes'
NARRATIVES = {f'{REVIEW_DIR}/{name}.md' for name in ('plan-review', 'code-review', 'prosevoice')}


def library_id(path: str) -> str:
    base = 'doc-' + str(Path(path).with_suffix('')).replace('/', '-').lower()
    if path.startswith('examples/momotron-calculator/'):
        return 'doc-' + re.sub(r'[^a-z0-9._]+', '-', path.lower())
    if path.endswith('.md') and (ROOT / path).with_suffix('.edn').is_file():
        return base + '-guide'
    return base


def require(condition: bool, message: str) -> None:
    if not condition:
        raise AssertionError(message)


def check_ids(document: Page | Frame) -> None:
    counts = Counter(document.locator('[id]').evaluate_all('elements => elements.map(el => el.id)'))
    require('' not in counts, 'Empty fragment ID')
    duplicates = [key for key, count in counts.items() if count > 1]
    require(not duplicates, f'Duplicate IDs in {document.url}: {duplicates}')


def check_links(document: Page | Frame, copy: Path) -> None:
    # The dedicated download check validates the single archive payload. Keep its
    # base64 data out of link enumeration and browser protocol messages.
    links = document.locator('a[href]:not(#case-run-download)').evaluate_all("""(anchors, source) => anchors.map(a => {
        const href = a.getAttribute('href');
        try {
            const base = document.querySelector('base[href]')?.getAttribute('href') || '';
            const url = new URL(href, new URL(base, source));
            const id = decodeURIComponent(url.hash.slice(1));
            const found = !id || !!document.getElementById(id) ||
                [...document.getElementsByName(id)].some(el => el.tagName === 'A');
            return {href, url: url.href, found};
        } catch { return {href, url: null}; }
    })""", copy.as_uri())
    for link in links:
        href = link["href"].strip()
        require(bool(href and link["url"]), f"Empty or malformed link {href!r}")
        url = urlsplit(link["url"])
        if url.scheme in {"http", "https", "mailto", "tel"}:
            if url.hostname == 'github.com':
                match = re.fullmatch(r'/dixson3/pim/(blob|tree)/[^/]+/(.+)', unquote(url.path))
                if match:
                    kind, path = match.groups()
                    target = ROOT / path
                    require(target.is_file() if kind == 'blob' else target.is_dir(),
                            f'Source link has no corresponding repository {kind}: {href!r}')
                    if path.endswith('.md'):
                        require(not (path.startswith(('docs/', 'skills/pim/', 'examples/momotron-calculator/'))
                                     or path == 'README.md'
                                     or path in NARRATIVES or path.endswith('/README.md')),
                                f'Documentation link leaves the offline reader: {href!r}')
            continue
        require(url.scheme == "file", f"Unsupported link {href!r}")
        require(not urlsplit(href).scheme and not href.startswith("/"),
                f"Machine-specific file link {href!r}")
        path = Path(unquote(url.path))
        require(path == copy, f'Local link leaves the standalone reader: {href!r}')
        require(link['found'], f'Missing fragment target for {href!r}')


def audit(document: Page | Frame, axe: Path | None, label: str, issues: set[str], *, article_id: str | None = None) -> None:
    if axe is None:
        return
    if not document.evaluate('() => typeof window.axe?.run === "function"'):
        document.add_script_tag(path=str(axe))
    violations = document.evaluate("""async articleId => {
        const scope = articleId ? document.getElementById(articleId) : document;
        const result = await axe.run(scope, {iframes: false,
            runOnly: {type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']}});
        return result.violations.map(v => `${v.impact} ${v.id}: ${v.help} (${v.nodes.map(n => n.target).join(', ')})`);
    }""", article_id)
    issues.update(f'{label}: {violation}' for violation in violations)


def check_figure(figure: Locator, asset: Path, issues: set[str]) -> None:
    """Scroll each piece of the drawing into view and check its visible bounds."""
    expect(figure).to_be_visible()
    expect(figure.locator('figcaption')).to_have_text(NONEMPTY)
    image = figure.get_by_role('img')
    expect(image).to_be_visible()
    expect(image).to_have_attribute('aria-labelledby', NONEMPTY)
    expect(image).to_have_accessible_name(NONEMPTY)
    # Distinguish the actual drawing from another visible SVG with a similar caption.
    graph = image.evaluate('''(svg, source) => {
        const asset = new DOMParser().parseFromString(source, 'image/svg+xml');
        const edges = root => [...root.querySelectorAll('[data-from][data-to]')]
            .filter(el => root === asset || el.checkVisibility({opacityProperty: true, visibilityProperty: true}))
            .map(el => [el.dataset.from, el.dataset.to, el.dataset.outcome || '']);
        return {labels: [...asset.querySelectorAll('text')].map(el => el.textContent.trim()),
                expectedEdges: edges(asset), visibleEdges: edges(svg)};
    }''', asset.read_text(encoding='utf-8'))
    expected = Counter(graph['labels'])
    if sorted(graph['visibleEdges']) != sorted(graph['expectedEdges']):
        issues.add(f'{asset.name}: visible paths differ from the source graph edges')
    labels = image.locator('text').evaluate_all('''elements => elements.filter(el =>
        el.checkVisibility({opacityProperty: true, visibilityProperty: true}) &&
        el.getBoundingClientRect().width && el.getBoundingClientRect().height
    ).map(el => el.textContent.trim())''')
    actual = Counter(labels)
    if not expected or actual != expected:
        issues.add(f'{asset.name}: drawing labels differ (missing {expected - actual}, unexpected {actual - expected})')
    problems = figure.evaluate('''figure => {
        const problems = [];
        const visible = el => el.checkVisibility({opacityProperty: true, visibilityProperty: true});
        const artwork = [...figure.querySelectorAll('svg')].filter(visible);
        for (const svg of artwork) {
            const marks = [...svg.querySelectorAll('path, line, polyline, polygon, rect, circle, ellipse, use, text')]
                .filter(el => !el.closest('defs, symbol, marker, clipPath, mask') && visible(el));
            const bounds = svg.getBoundingClientRect();
            if (bounds.width < 32 || bounds.height < 32) problems.push('no usable drawing area');
            if (!marks.some(mark => mark.localName !== 'text' &&
                    (mark.getBoundingClientRect().width || mark.getBoundingClientRect().height))) {
                problems.push('no visible shapes');
            }
            const clipped = [];
            for (let parent = svg.parentElement; parent; parent = parent.parentElement) {
                const style = getComputedStyle(parent);
                const left = ['hidden', 'clip'].includes(style.overflowX) ? parent.scrollLeft : null;
                const top = ['hidden', 'clip'].includes(style.overflowY) ? parent.scrollTop : null;
                if (left !== null || top !== null) clipped.push({parent, left, top});
            }
            function edgeVisible(mark, edge) {
                mark.scrollIntoView({block: edge, inline: edge, behavior: 'instant'});
                // Chromium can scroll hidden overflow programmatically. Readers cannot.
                for (const {parent, left, top} of clipped) {
                    if (left !== null) parent.scrollLeft = left;
                    if (top !== null) parent.scrollTop = top;
                }
                const r = mark.getBoundingClientRect();
                if (!r.width && !r.height) return true;
                let left = 0, right = document.documentElement.clientWidth;
                let top = 0, bottom = document.documentElement.clientHeight;
                for (let parent = mark.parentElement; parent; parent = parent.parentElement) {
                    const style = getComputedStyle(parent);
                    const box = parent.getBoundingClientRect();
                    if (style.overflowX !== 'visible') {
                        left = Math.max(left, box.left);
                        right = Math.min(right, box.right);
                    }
                    if (style.overflowY !== 'visible') {
                        top = Math.max(top, box.top);
                        bottom = Math.min(bottom, box.bottom);
                    }
                }
                return edge === 'start' ? r.left >= left - 1 && r.top >= top - 1
                                        : r.right <= right + 1 && r.bottom <= bottom + 1;
            }
            for (const mark of marks) {
                if (!edgeVisible(mark, 'start') || !edgeVisible(mark, 'end')) {
                    problems.push(`clipped ${mark.localName} ${mark.textContent.trim()}`);
                }
            }
        }
        if (!artwork.length) problems.push('missing visible artwork');
        return problems;
    }''')
    if problems:
        issues.add(f'Figure {figure.get_attribute("id")!r}: {problems}')
    details = figure.locator('details')
    summary = details.locator('summary')
    summary.focus()
    if not details.evaluate('el => el.open'):
        summary.press('Enter')
    expect(details).to_have_js_property('open', True)
    require(len(details.inner_text().strip()) > len(summary.inner_text().strip()),
            f'{asset.name} has an empty expanded description')
    summary.press('Enter')
    expect(details).to_have_js_property('open', False)


def check_layout(page: Page, panel: Locator, width: int) -> None:
    sizes = page.evaluate('''() => [document.documentElement.clientWidth,
        document.documentElement.scrollWidth, document.body.scrollWidth]''')
    require(all(size <= width + 1 for size in sizes),
            f"Page overflows {width}px viewport (layout widths {sizes})")
    for element in [panel, *panel.locator('iframe[srcdoc]:visible').all()]:
        box = element.bounding_box()
        require(box is not None and box['x'] >= -1 and box['x'] + box['width'] <= width + 1,
                f"Panel or diagram extends outside {width}px viewport ({box})")


def check_tablist(page: Page, tablist: Locator, width: int,
                  axe: Path | None, issues: set[str]) -> None:
    expect(tablist).to_have_accessible_name(NONEMPTY)
    tabs = tablist.get_by_role('tab').all()
    require(len(tabs) >= 2, 'Tablist needs at least two visible tabs')
    panels = []
    for tab in tabs:
        expect(tab).to_have_accessible_name(NONEMPTY)
        tab_id = tab.get_attribute('id')
        panel_id = tab.get_attribute('aria-controls')
        require(bool(tab_id and panel_id), 'Tab needs id and aria-controls')
        panel = page.locator(f'[role="tabpanel"][id={json.dumps(panel_id)}]')
        expect(panel).to_have_count(1)
        require(tab_id in (panel.get_attribute('aria-labelledby') or '').split(),
                f'Panel {panel_id!r} must be labelled by its tab {tab_id!r}')
        panels.append(panel)

    def state(active: int) -> None:
        for i, (tab, panel) in enumerate(zip(tabs, panels, strict=True)):
            expect(tab).to_have_attribute('aria-selected', 'true' if i == active else 'false')
            require(tab.evaluate('(el) => el.tabIndex') == (0 if i == active else -1),
                    f'Incorrect roving tabindex on tab {i + 1}')
            if i == active:
                expect(panel).to_be_visible()
                expect(panel).to_have_accessible_name(NONEMPTY)
            else:
                expect(panel).to_be_hidden()

    selected = [i for i, tab in enumerate(tabs) if tab.get_attribute('aria-selected') == 'true']
    require(len(selected) == 1, 'Tablist needs exactly one selected tab')
    initial = selected[0]
    state(initial)
    tabs[initial].focus()

    def move(key: str, destination: int) -> None:
        page.keyboard.press(key)
        tab = tabs[destination]
        expect(tab).to_be_focused()
        require(tab.evaluate('(el) => el.matches(":focus-visible")'),
                f'Keyboard focus was lost on {key}')
        # WAI-ARIA permits either arrow activation or manual activation with Enter.
        if tab.get_attribute('aria-selected') != 'true':
            page.keyboard.press('Enter')
        expect(tab).to_be_focused()
        state(destination)

    vertical = tablist.get_attribute('aria-orientation') == 'vertical'
    forward, back = ('ArrowDown', 'ArrowUp') if vertical else ('ArrowRight', 'ArrowLeft')
    last = len(tabs) - 1
    move('Home', 0)
    move('End', last)
    move('Home', 0)
    move(back, last)
    move(forward, 0)
    for i, panel in enumerate(panels):
        if i:
            move(forward, i)
        page.keyboard.press('Tab')
        focus_ok = panel.evaluate('(el) => el.contains(document.activeElement)')
        require(focus_ok, f'Tab did not move focus into panel {i + 1}')
        page.keyboard.press('Shift+Tab')
        expect(tabs[i]).to_be_focused()
        check_layout(page, panel, width)
        audit(page, axe, f'Panel {panel.get_attribute("id")}', issues)
        tabs[i].focus()
    if width == 375:
        for i, tab in enumerate(tabs):
            tab.tap()
            state(i)


def check_reading_width(article: Locator) -> None:
    """Wide examples must fit, wrap, or scroll within the article on a phone."""
    problems = article.locator('table, pre').evaluate_all('''elements => elements.flatMap(el => {
        const page = document.documentElement;
        for (let box = el; box && box !== page; box = box.parentElement) {
            const overflow = getComputedStyle(box).overflowX;
            if (box.scrollWidth <= box.clientWidth + 1) continue;
            if (['auto', 'scroll'].includes(overflow)) return [];
            if (['hidden', 'clip'].includes(overflow)) return [el.textContent.trim().slice(0, 70)];
        }
        const rect = el.getBoundingClientRect();
        return rect.left >= -1 && rect.right <= page.clientWidth + 1 ? [] : [el.textContent.trim().slice(0, 70)];
    })''')
    require(not problems, f'Unreachable table or code in {article.get_attribute("id")}: {problems}')


def check_exact_listing(article: Locator, definition: Path) -> None:
    blocks = article.locator('pre code')
    with definition.open('rb') as listing:
        digest = hashlib.file_digest(listing, 'sha256').hexdigest()
    matches = blocks.evaluate_all('''async (blocks, source) => {
        const matches = [];
        for (const [i, block] of blocks.entries()) {
            const bytes = new TextEncoder().encode(block.textContent);
            if (bytes.length !== source.length) continue;
            const hash = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes));
            if (Array.from(hash, b => b.toString(16).padStart(2, '0')).join('') === source.sha) matches.push(i);
        }
        return matches;
    }''', {'length': definition.stat().st_size, 'sha': digest})
    require(len(matches) == 1,
            f'{article.get_attribute("id")} needs one complete, byte-identical copy of {definition.name}')
    expect(blocks.nth(matches[0])).to_be_visible()


def check_article_figure(article: Locator, source: Path, issues: set[str]) -> None:
    markdown = source.read_text(encoding='utf-8')
    embeds = re.findall(r'^!\[[^\]\n]*\]\(([^)\s]+\.svg)\)\s*$', markdown, re.MULTILINE)
    require(len(embeds) == 1, f'{source.relative_to(ROOT)} needs one embedded SVG drawing')
    asset = source.parent / embeds[0]
    require(asset.is_file(), f'Missing diagram source {asset}')
    figure = article.locator('figure')
    expect(figure).to_have_count(1)
    check_figure(figure, asset, issues)
    if source == ROOT / 'examples/calculator/README.md':
        require(asset == source.with_name('calculator-plan.svg'), f'{source.name} must embed the calculator plan')
        for owner in ('arithmetic', 'wire'):
            for hook in ('test-suite', 'code-review'):
                run_node = figure.locator(f'svg [data-owner="{owner}"][data-node="{owner}/{hook}"]')
                expect(run_node.get_by_text(hook, exact=True)).to_be_visible()
    else:
        require(asset == source.with_suffix('.svg'), f'{source.name} must embed its own process drawing')
        citations = set(re.findall(r'\]\((https://github\.com/[^)\s]+)\)', markdown))
        require(bool(citations), f'{source.name} is missing source citations')
        for href in sorted(citations):
            link = article.locator(f'a[href={json.dumps(href)}]').first
            expect(link).to_be_visible()
            expect(link).to_have_accessible_name(NONEMPTY)


def check_calculator(article: Locator, axe: Path | None, issues: set[str]) -> None:
    embed = article.locator('iframe[srcdoc][sandbox]')
    expect(embed).to_be_visible()
    expect(embed).to_have_accessible_name(NONEMPTY)
    handle = embed.element_handle()
    frame = handle.content_frame() if handle else None
    if frame is None:
        raise AssertionError('Calculator has no browsing context')
    check_ids(frame)
    frame.get_by_label('First number').fill('18')
    frame.get_by_label('Operation').select_option(label='Divide')
    frame.get_by_label('Second number').fill('3')
    frame.get_by_role('button', name='Calculate').click()
    expect(frame.locator('output')).to_have_text('6')
    audit(frame, axe, 'Calculator demo', issues)


def check_case_download(page: Page, case: Locator) -> None:
    archive = page.locator('#case-run-download')
    expect(archive).to_have_count(1)
    expect(archive).to_have_attribute('download', 'calculator-run.zip')
    require(archive.evaluate("a => a.getAttribute('href').startsWith('data:application/zip;base64,')"),
            'Case download needs an inline ZIP payload')
    expect(page.locator('a[href^="data:application/zip;"]')).to_have_count(1)
    link = case.locator('a[data-case-download]').first
    expect(link).to_be_visible()
    with page.expect_download() as result:
        link.press('Enter')
    download = result.value
    require(download.suggested_filename == CASE_ARCHIVE.name, 'Incorrect archive download filename')
    with Path(download.path()).open('rb') as saved, CASE_ARCHIVE.open('rb') as original:
        require(hashlib.file_digest(saved, 'sha256').digest() == hashlib.file_digest(original, 'sha256').digest(),
                'Offline ZIP download differs from the recorded calculator run')
    expect(case).to_be_visible()


def check_leading_chapters(page: Page, width: int) -> dict[str, Path]:
    tabs = page.get_by_role('tab')
    expect(tabs.first).to_have_attribute('aria-selected', 'true')
    require(tabs.evaluate_all("tabs => tabs.map(tab => tab.getAttribute('aria-controls'))") == CHAPTER_ORDER,
            'Unexpected chapter order')
    for source, chapter in CHAPTER_SOURCES.items():
        page.locator(f'#tab-{chapter}').click()
        heading = next(line.removeprefix('# ') for line in (ROOT / source).read_text(encoding='utf-8').splitlines()
                       if line.startswith('# '))
        expect(page.locator(f'#{chapter}').get_by_role('heading', level=2).first).to_have_text(heading)
        if chapter == 'architecture':
            expect(page.get_by_role('heading', level=2, name=heading, exact=True, include_hidden=True)).to_have_count(1)

    page.locator('#tab-process-memory').click()
    process = page.locator('#process-memory')
    for source in NARRATIVES:
        article = process.locator(f'article[id="{library_id(source)}"]')
        expect(article.get_by_role('heading', level=3).first).to_be_visible()
        expect(article.locator('figure svg')).to_be_visible()
        check_exact_listing(article, (ROOT / source).with_suffix('.edn'))
    check_layout(page, process, width)
    check_reading_width(process)

    page.locator('#tab-calculator-case').click()
    case = page.locator('#calculator-case')
    check_layout(page, case, width)
    check_reading_width(case)
    entries = case.get_by_role('navigation', name='Calculator case files').locator('a').evaluate_all(
        'links => links.map(a => [a.hash.slice(1), a.textContent])')
    files = {key: CASE_DIR / name for key, name in entries}
    require(all(path.is_file() and path.resolve().is_relative_to(CASE_DIR) for path in files.values()),
            'Calculator case index references an absent or unrelated file')
    names = subprocess.check_output(['git', 'ls-files', '-z', '--cached', '--others', '--exclude-standard',
                                     '--', CASE_DIR.relative_to(ROOT)], cwd=ROOT).decode().split('\0')
    required = {ROOT / name for name in names if name and (ROOT / name).is_file() and not (ROOT / name).is_symlink()
                and not any(part.startswith('.') for part in Path(name).parts)}
    required.discard(CASE_DIR / 'README.md')
    required.update((CASE_ARCHIVE, CASE_DIR / 'plan-log.edn', CASE_DIR / 'result.edn'))
    require(required <= set(files.values()), f'Missing calculator case documents: {required - set(files.values())}')
    check_case_download(page, case)
    source = CASE_DIR / 'plan-log.edn'
    key = next(key for key, path in files.items() if path == source)
    case.get_by_role('navigation').locator(f'a[href="#{key}"]').click()
    expect(page.locator(f'article[id="{key}"]')).to_be_focused()
    page.go_back()
    expect(case).to_be_focused()
    return files


def check_library(page: Page, width: int, axe: Path | None, issues: set[str], case_files: dict[str, Path]) -> int:
    library = page.locator('#library[role="tabpanel"]')
    index = library.locator('nav#library-index')
    articles = library.locator('article.library-page')
    tab = page.locator('[role="tab"][aria-controls="library"]')
    tab.click()
    expect(index).to_be_visible()
    listed = index.locator('a[href^="#doc-"]').evaluate_all('(links) => links.map(a => a.hash.slice(1))')
    embedded = articles.evaluate_all('(items) => items.map(el => el.id)')
    require(len(set(embedded)) == len(embedded), 'Multiple library pages have the same id')
    guides = {library_id(path): ROOT / path for path in NARRATIVES}
    indexed = set(embedded) | guides.keys()
    require(set(listed) == indexed, f'Library index differs from its pages: {set(listed) ^ indexed}')
    require(case_files.keys() <= set(embedded), 'Case files missing from library')
    docs = {p.relative_to(ROOT).as_posix() for p in (ROOT / 'docs').rglob('*.md')}
    docs.update(p.relative_to(ROOT).as_posix() for pattern in (
        'README.md', 'apps/*.md', 'crates/*/README.md', 'examples/*/README.md', 'skills/pim/*.md',
    ) for p in ROOT.glob(pattern))
    edn = {library_id(p.relative_to(ROOT).as_posix()): p for pattern in (
        'apps/**/*.edn', 'docs/tutorial/**/*.edn', 'examples/calculator/*.edn',
        'examples/review-processes/*.edn', 'crates/pim-app/tests/fixtures/s02-instance-issue-plan.edn',
    ) for p in ROOT.glob(pattern)}
    definitions = {library_id(Path(path).with_suffix('.edn').as_posix()) for path in NARRATIVES}
    required_examples = definitions | {library_id(f'{REVIEW_DIR}/plan-issues.edn')}
    require(required_examples <= edn.keys(), f'Missing review examples: {sorted(required_examples - edn.keys())}')
    expected = {library_id(path) for path in docs - CHAPTER_SOURCES.keys()} | edn.keys() | guides.keys()
    require(expected <= set(listed), f'Missing offline documentation: {sorted(expected - set(listed))}')

    def active(route: str) -> Locator:
        expect(page).to_have_url(re.compile('#' + re.escape(route) + '$'))
        page_id = route.partition('--')[0]
        if page_id in guides:
            article = page.locator(f'#process-memory article[id={json.dumps(page_id)}]')
            expect(article).to_be_visible()
            expect(page.locator('#tab-process-memory')).to_have_attribute('aria-selected', 'true')
            return article
        article = library.locator(f'article[id={json.dumps(page_id)}]')
        expect(article).to_be_visible()
        expect(articles.filter(visible=True)).to_have_count(1)
        expect(index).to_be_hidden()
        expect(tab).to_have_attribute('aria-selected', 'true')
        return article

    for page_id in dict.fromkeys(listed):
        index.locator(f'a[href={json.dumps("#" + page_id)}]').first.click()
        article = active(page_id)
        require(article.evaluate('el => el.contains(document.activeElement)'),
                f'Opening #{page_id} left focus outside the document')
        check_layout(page, article, width)
        check_reading_width(article)
        audit(page, axe, page_id, issues, article_id=page_id)
        if page_id in case_files and case_files[page_id].suffix not in {'.md', '.zip'}:
            check_exact_listing(article, case_files[page_id])
        if page_id in edn:
            check_exact_listing(article, edn[page_id])
        if page_id in guides:
            narrative = guides[page_id]
            definition = narrative.with_suffix('.edn')
            check_exact_listing(article, definition)
            check_article_figure(article, narrative, issues)
            definition_id = library_id(definition.relative_to(ROOT).as_posix())
            link = article.locator(f'a[href="#{definition_id}"]').first
            expect(link).to_be_visible()
            link.press('Enter')
            check_exact_listing(active(definition_id), definition)
            page.go_back()
            active(page_id)
        if page_id == library_id('examples/review-processes/README.md'):
            for guide_id in guides:
                link = article.locator(f'a[href="#{guide_id}"]').first
                link.focus()
                link.press('Enter')
                guide = active(guide_id)
                require(guide.evaluate('el => el.contains(document.activeElement)'),
                        f'Following the guide link left focus outside #{guide_id}')
                page.reload()
                active(guide_id)
                page.go_back()
                active(page_id)
        if page_id == library_id('examples/calculator/README.md'):
            check_article_figure(article, ROOT / 'examples/calculator/README.md', issues)
            check_calculator(article, axe, issues)
        # Follow a real link to a heading on a different page in the EDN reference.
        if page_id == library_id('docs/pim-edn/README.md'):
            link = article.locator('a[href^="#doc-"][href*="--"]').evaluate_all('''(links, id) =>
                links.map(a => a.hash).find(hash => !hash.startsWith('#' + id + '--'))''', page_id)
            require(bool(link), 'EDN reference has no cross-document heading link')
            anchor = article.locator(f'a[href={json.dumps(link)}]').first
            anchor.focus()
            anchor.press('Enter')
            active(link[1:])
            target = page.locator(f'[id={json.dumps(unquote(link[1:]))}]')
            expect(target).to_be_focused()
            page.reload()
            active(link[1:])
            expect(target).to_be_focused()
            page.go_back()
            active(page_id)
            require(article.evaluate('el => el.contains(document.activeElement)'),
                    'Back from a cross-document heading left focus outside the previous document')
        page.go_back()
        expect(page).to_have_url(re.compile(r'#library$'))
        expect(index).to_be_visible()
        expect(articles.filter(visible=True)).to_have_count(0)
        require(library.evaluate('el => el.contains(document.activeElement)'),
                'Back to the library left focus outside the catalog')
    return len(embedded)


def check_walkthrough_figures(page: Page, width: int, issues: set[str]) -> int:
    page.locator('[role="tab"][aria-controls="walkthrough"]').click()
    figures = page.locator('#walkthrough figure')
    count = figures.count()
    require(count == 4, f'Expected four walkthrough figures, found {count}')
    for name in ('review-landscape', 'plan-activity', 'issue-dag', 'process-dag'):
        figure = page.locator(f'figure#walkthrough--{name}')
        expect(figure).to_have_count(1)
        check_figure(figure, ROOT / 'docs/overview/diagrams' / f'{name}.svg', issues)
    issue = page.locator('.diagram-pair #walkthrough--issue-dag').bounding_box()
    process = page.locator('.diagram-pair #walkthrough--process-dag').bounding_box()
    if issue is None or process is None:
        raise AssertionError('Missing visible DAG pair')
    if width == 375:
        require(issue['y'] + issue['height'] <= process['y'] + 1,
                'On a phone the process DAG must follow the issue DAG vertically')
    else:
        require(issue['x'] + issue['width'] <= process['x'] + 1
                and abs(issue['y'] - process['y']) <= 2,
                'Desktop must show the issue and process DAGs side by side')
    return count


def verify(page: Page, copy: Path, width: int, axe: Path | None,
           issues: set[str]) -> str:
    page.goto(copy.as_uri())
    require(bool(page.title().strip()), 'Missing document title')
    expect(page.locator('html')).to_have_attribute('lang', NONEMPTY)
    expect(page.get_by_role('heading', level=1).first).to_be_visible()
    expect(page.get_by_role('main')).to_be_visible()
    check_ids(page)
    check_links(page, copy)
    lists = page.get_by_role('tablist').all()
    if not lists:
        audit(page, axe, 'Overview', issues)
        raise AssertionError('Missing visible [role=tablist]')
    case_files = check_leading_chapters(page, width)
    page.goto(copy.as_uri() + '#architecture--how-pim-records-a-document-review')
    expect(page.locator('#tab-architecture')).to_have_attribute('aria-selected', 'true')
    figure_id = library_id(f'{REVIEW_DIR}/plan-review.md') + '--figure-plan-review'
    page.goto(copy.as_uri() + '#' + figure_id)
    expect(page.locator(f'[id="{figure_id}"]')).to_be_focused()
    expect(page.locator('#tab-process-memory')).to_have_attribute('aria-selected', 'true')
    for item in lists:
        check_tablist(page, item, width, axe, issues)
    count = check_walkthrough_figures(page, width, issues)
    # Exercise the in-text chapter links the published reader actually offers.
    tested = 0
    for chapter in CHAPTER_ORDER[:-1]:
        panel = page.locator(f'[role="tabpanel"][id="{chapter}"]')
        tab = page.locator(f'[role="tab"][aria-controls="{chapter}"]')
        tab.click()
        links = panel.locator('a[href^="#"]:visible')
        destinations = links.evaluate_all('(links) => [...new Set(links.map(link => link.hash.slice(1)))]')
        for destination in destinations:
            if destination == chapter or destination not in CHAPTER_ORDER[:-1]:
                continue
            panel.locator(f'a[href="#{destination}"]:visible').first.click()
            expect(page.locator(f'#{destination}')).to_be_focused()
            expect(page.locator(f'[role="tab"][aria-controls="{destination}"]')).to_have_attribute('aria-selected', 'true')
            tab.click()
            tested += 1
    require(tested > 0, 'No links between chapters')
    pages = check_library(page, width, axe, issues, case_files)
    return f'{len(lists)} tablist(s), {count} walkthrough figure(s), {pages} offline library pages'


def run_viewport(browser: Browser, copy: Path, width: int, height: int,
                 axe: Path | None) -> bool:
    context = browser.new_context(viewport={'width': width, 'height': height},
                                  is_mobile=width == 375, has_touch=width == 375,
                                  offline=True, service_workers='block')
    context.set_default_timeout(TIMEOUT)
    problems: set[str] = set()

    def route_request(route: Route) -> None:
        url = route.request.url
        if url == copy.as_uri() or urlsplit(url).scheme in {'about', 'data', 'blob'}:
            route.continue_()
        else:
            problems.add(f'External dependency: {url[:300]}')
            route.abort()

    context.route('**/*', route_request)
    page = context.new_page()
    page.on('pageerror', lambda exc: problems.add(f'JavaScript error: {exc}'))
    page.on('requestfailed', lambda req: problems.add(f'Failed request: {req.url[:300]}'))
    summary = ''
    try:
        summary = verify(page, copy, width, axe, problems)
    except (AssertionError, Error) as exc:
        problems.add(str(exc))
    finally:
        context.close()
    for problem in sorted(problems):
        print(f'FAIL {width}px: {problem}', file=sys.stderr)
    if not problems:
        print(f'PASS {width}px: {summary}')
    return not problems


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('guide', type=Path, default=DEFAULT_GUIDE, nargs='?')
    parser.add_argument('--axe', type=Path, help='local axe-core browser bundle (axe.min.js)')
    args = parser.parse_args()
    source = args.guide.resolve()
    if not source.is_file():
        parser.error(f'Guide does not exist: {source}')
    axe = args.axe or next((p for p in (base / 'node_modules/axe-core/axe.min.js'
                                        for base in (Path.cwd(), ROOT)) if p.is_file()), None)
    if axe and not axe.is_file():
        parser.error(f'axe bundle does not exist: {axe}')
    print(f'Guide: {source}\naxe-core: {axe or "skipped (no local bundle)"}')
    expect.set_options(timeout=TIMEOUT)
    with TemporaryDirectory() as directory, sync_playwright() as playwright:
        copy = Path(directory).resolve() / source.name
        shutil.copyfile(source, copy)
        browser = playwright.chromium.launch()
        desktop = run_viewport(browser, copy, 1280, 900, axe)
        mobile = run_viewport(browser, copy, 375, 812, axe)
        browser.close()
    return 0 if desktop and mobile else 1


if __name__ == '__main__':
    try:
        sys.exit(main())
    except Error as exc:
        sys.exit(str(exc))
