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

Only the input HTML is copied into the offline browser's directory. Relative
citations are checked against the source tree. Remote citations are not fetched.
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
            continue
        require(url.scheme == "file", f"Unsupported link {href!r}")
        require(not urlsplit(href).scheme and not href.startswith("/"),
                f"Machine-specific file link {href!r}")
        path = Path(unquote(url.path))
        if path == source:
            require(link["found"], f"Missing fragment target for {href!r}")
        else:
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
        for embed in panel.locator('iframe[srcdoc]').all():
            check_diagram(embed, source, axe, issues)
            diagrams += 1
        # A diagram interaction can move focus into its browsing context.
        tabs[i].focus()
    if width == 375:
        for i, tab in enumerate(tabs):
            tab.tap()
            state(i)
    return diagrams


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
    page.get_by_role('tab', name='Walkthrough', exact=True).click()
    expect(page.locator('#walkthrough iframe[srcdoc]')).to_have_count(2)
    for destination in ('architecture', 'decisions', 'walkthrough'):
        page.locator(f'[role="tabpanel"]:visible a[href="#{destination}"]').last.click()
        expect(page.locator(f'#{destination}')).to_be_focused()
        expect(page.locator(f'#tab-{destination}')).to_have_attribute('aria-selected', 'true')
    return f'{len(lists)} tablist(s), {count} interactive diagram(s)'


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
