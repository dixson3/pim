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
import json
import re
import shutil
import sys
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
    'docs/overview/walkthrough.md': 'walkthrough',
    'docs/architecture.md': 'architecture',
    'docs/adr/README.md': 'decisions',
    'docs/overview/scope.md': 'scope',
}


def library_id(path: str) -> str:
    return 'doc-' + path.removesuffix('.md').replace('/', '-').lower()


def require(condition: bool, message: str) -> None:
    if not condition:
        raise AssertionError(message)


def check_links(document: Page | Frame, source: Path) -> None:
    links = document.locator("a[href]").evaluate_all("""(anchors, source) => anchors.map(a => {
        const href = a.getAttribute('href');
        try {
            const base = document.querySelector('base[href]')?.getAttribute('href') || '';
            const url = new URL(href, new URL(base, source));
            const id = decodeURIComponent(url.hash.slice(1));
            const found = !id || !!document.getElementById(id) ||
                [...document.getElementsByName(id)].some(el => el.tagName === 'A');
            return {href, url: url.href, found};
        } catch { return {href, url: null}; }
    })""", source.as_uri())
    for link in links:
        href = link["href"].strip()
        require(bool(href and link["url"]), f"Empty or malformed link {href!r}")
        url = urlsplit(link["url"])
        if url.scheme in {"http", "https", "mailto", "tel"}:
            if url.hostname == 'github.com':
                match = re.fullmatch(r'/dixson3/pim/(?:blob|tree)/[^/]+/(.+\.md)', unquote(url.path))
                if match:
                    path = match[1]
                    require(not (path.startswith(('docs/', 'skills/pim/')) or path == 'README.md'
                                 or path.endswith('/README.md')),
                            f'Documentation link leaves the offline reader: {href!r}')
            continue
        require(url.scheme == "file", f"Unsupported link {href!r}")
        require(not urlsplit(href).scheme and not href.startswith("/"),
                f"Machine-specific file link {href!r}")
        path = Path(unquote(url.path))
        if path == source:
            require(link["found"], f"Missing fragment target for {href!r}")
        else:
            require(path.suffix.lower() != '.md', f'Markdown link leaves the offline reader: {href!r}')
            require(path.is_file(), f"Broken local link {href!r} ({path})")


def audit(document: Page | Frame, axe: Path | None, label: str, issues: set[str]) -> None:
    if axe is None:
        return
    if not document.evaluate('() => typeof window.axe?.run === "function"'):
        document.add_script_tag(path=str(axe))
    violations = document.evaluate("""async () => {
        const result = await axe.run(document, {iframes: false,
            runOnly: {type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']}});
        return result.violations.map(v => `${v.impact} ${v.id}: ${v.help} (${v.nodes.map(n => n.target).join(', ')})`);
    }""")
    issues.update(f'{label}: {violation}' for violation in violations)


def check_diagram(embed: Locator, source: Path, axe: Path | None, issues: set[str]) -> None:
    expect(embed).to_be_visible()
    expect(embed).to_have_accessible_name(NONEMPTY)
    embed.scroll_into_view_if_needed()
    handle = embed.element_handle()
    frame = handle.content_frame() if handle else None
    if frame is None:
        raise AssertionError('Diagram iframe has no browsing context')
    # Exercise the native viewer's keyboard node selection inside the embed.
    diagram = frame.locator('.diagram-container > svg').first
    expect(diagram).to_be_visible()
    node = diagram.locator('[data-node-id][aria-pressed]').first
    expect(node).to_be_visible()
    node.focus()
    expect(node).to_be_focused()
    initial = node.get_attribute('aria-pressed')
    require(initial in {'true', 'false'}, 'Diagram node has invalid aria-pressed')
    node.press('Enter')
    expect(node).to_have_attribute('aria-pressed', 'false' if initial == 'true' else 'true')
    check_links(frame, source)
    audit(frame, axe, embed.get_attribute('title') or 'Diagram', issues)


def check_layout(page: Page, panel: Locator, width: int) -> None:
    sizes = page.evaluate('''() => [document.documentElement.clientWidth,
        document.documentElement.scrollWidth, document.body.scrollWidth]''')
    require(all(size <= width + 1 for size in sizes),
            f"Page overflows {width}px viewport (layout widths {sizes})")
    for element in [panel, *panel.locator('iframe[srcdoc]:visible').all()]:
        box = element.bounding_box()
        require(box is not None and box['x'] >= -1 and box['x'] + box['width'] <= width + 1,
                f"Panel or diagram extends outside {width}px viewport ({box})")


def check_tablist(page: Page, tablist: Locator, source: Path,
                  width: int, axe: Path | None, issues: set[str]) -> int:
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
    diagrams = 0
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
        for embed in panel.locator('iframe[srcdoc]:visible').all():
            check_diagram(embed, source, axe, issues)
            diagrams += 1
        # A diagram interaction can move focus into its browsing context.
        tabs[i].focus()
    if width == 375:
        for i, tab in enumerate(tabs):
            tab.tap()
            state(i)
    return diagrams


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


def check_calculator(article: Locator, axe: Path | None, issues: set[str]) -> None:
    embed = article.locator('iframe[srcdoc][sandbox]')
    expect(embed).to_be_visible()
    expect(embed).to_have_accessible_name(NONEMPTY)
    handle = embed.element_handle()
    frame = handle.content_frame() if handle else None
    if frame is None:
        raise AssertionError('Calculator has no browsing context')
    frame.get_by_label('First number').fill('18')
    frame.get_by_label('Operation').select_option(label='Divide')
    frame.get_by_label('Second number').fill('3')
    frame.get_by_role('button', name='Calculate').click()
    expect(frame.locator('output')).to_have_text('6')
    audit(frame, axe, 'Calculator demo', issues)


def check_library(page: Page, width: int, axe: Path | None, issues: set[str]) -> int:
    library = page.locator('#library[role="tabpanel"]')
    index = library.locator('nav#library-index')
    articles = library.locator('article.library-page')
    tab = page.locator('[role="tab"][aria-controls="library"]')
    tab.click()
    expect(index).to_be_visible()
    listed = index.locator('a[href^="#doc-"]').evaluate_all('(links) => links.map(a => a.hash.slice(1))')
    embedded = articles.evaluate_all('(items) => items.map(el => el.id)')
    require(len(set(embedded)) == len(embedded), 'Multiple library pages have the same id')
    require(set(listed) == set(embedded), f'Library index differs from its pages: {set(listed) ^ set(embedded)}')
    docs = {p.relative_to(ROOT).as_posix() for p in (ROOT / 'docs').rglob('*.md')}
    docs.update(p.relative_to(ROOT).as_posix() for pattern in (
        'README.md', 'apps/*.md', 'crates/*/README.md', 'examples/*/README.md', 'skills/pim/*.md',
    ) for p in ROOT.glob(pattern))
    expected = {library_id(path) for path in docs - CHAPTER_SOURCES.keys()}
    require(expected <= set(listed), f'Missing offline documentation: {sorted(expected - set(listed))}')

    def active(route: str) -> Locator:
        expect(page).to_have_url(re.compile('#' + re.escape(route) + '$'))
        page_id = route.partition('--')[0]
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
        check_layout(page, library, width)
        if width == 375:
            check_reading_width(article)
        audit(page, axe, page_id, issues)
        if page_id == library_id('examples/calculator/README.md'):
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


def verify(page: Page, source: Path, copy: Path, width: int, axe: Path | None,
           issues: set[str]) -> str:
    page.goto(copy.as_uri())
    require(bool(page.title().strip()), 'Missing document title')
    expect(page.locator('html')).to_have_attribute('lang', NONEMPTY)
    expect(page.get_by_role('heading', level=1).first).to_be_visible()
    expect(page.get_by_role('main')).to_be_visible()
    check_links(page, source)
    lists = page.get_by_role('tablist').all()
    if not lists:
        audit(page, axe, 'Overview', issues)
        raise AssertionError('Missing visible [role=tablist]')
    count = sum(check_tablist(page, item, source, width, axe, issues) for item in lists)
    require(count == 2, 'Expected both interactive diagrams in the walkthrough')
    for chapter in (*CHAPTER_SOURCES.values(), 'library'):
        expect(page.locator(f'[role="tab"][aria-controls="{chapter}"]')).to_have_count(1)
    page.locator('[role="tab"][aria-controls="walkthrough"]').click()
    expect(page.locator('#walkthrough iframe[srcdoc]')).to_have_count(2)
    # Exercise the in-text chapter links the published reader actually offers.
    tested = 0
    for chapter in CHAPTER_SOURCES.values():
        panel = page.locator(f'[role="tabpanel"][id="{chapter}"]')
        tab = page.locator(f'[role="tab"][aria-controls="{chapter}"]')
        tab.click()
        links = panel.locator('a[href^="#"]:visible')
        destinations = links.evaluate_all('(links) => [...new Set(links.map(link => link.hash.slice(1)))]')
        for destination in destinations:
            if destination == chapter or destination not in CHAPTER_SOURCES.values():
                continue
            panel.locator(f'a[href="#{destination}"]:visible').first.click()
            expect(page.locator(f'#{destination}')).to_be_focused()
            expect(page.locator(f'[role="tab"][aria-controls="{destination}"]')).to_have_attribute('aria-selected', 'true')
            tab.click()
            tested += 1
    require(tested > 0, 'No links between chapters')
    pages = check_library(page, width, axe, issues)
    return f'{len(lists)} tablist(s), {count} interactive diagram(s), {pages} offline library pages'


def run_viewport(browser: Browser, source: Path, copy: Path, width: int, height: int,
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
        summary = verify(page, source, copy, width, axe, problems)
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
        desktop = run_viewport(browser, source, copy, 1280, 900, axe)
        mobile = run_viewport(browser, source, copy, 375, 812, axe)
        browser.close()
    return 0 if desktop and mobile else 1


if __name__ == '__main__':
    try:
        sys.exit(main())
    except Error as exc:
        sys.exit(str(exc))
