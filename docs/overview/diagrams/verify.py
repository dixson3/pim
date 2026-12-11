# /// script
# requires-python = ">=3.11"
# dependencies = ["playwright==1.66.0"]
# ///
"""Rebuild native diagrams in isolation and verify the offline embedding contract.

Author: James Dixson (dixson3). MIT.
"""

import argparse
import hashlib
import json
import os
import shutil
import subprocess
import tempfile
from pathlib import Path

from playwright.sync_api import sync_playwright  # pyright: ignore[reportMissingImports]  # uv supplies the inline dependency.

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
ARCHIFY = Path(os.environ.get("ARCHIFY_HOME", Path.home() / ".agents/skills/archify"))


def verify_embedding(browser, entry, candidate, html, host):
    context = browser.new_context(offline=True)
    page = context.new_page()
    errors = []
    requests = []
    page.goto(host.as_uri())
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.on("request", lambda req: requests.append(req.url) if req.url.startswith(("http:", "https:", "file:")) else None)
    page.locator("iframe").evaluate("(frame, html) => { frame.srcdoc = html }", html)
    frame = page.frame_locator("iframe")
    nodes = candidate.get("components", candidate.get("nodes"))
    for node in nodes:
        element = frame.locator(f'#node-{node["id"]}')
        element.wait_for(state="visible")
        assert element.get_attribute("data-node-label") == node["label"]
    first = frame.locator(f'#node-{nodes[0]["id"]}')
    first.focus()
    first.press("Enter")
    assert first.get_attribute("aria-pressed") == "true", entry["file"]
    theme = frame.locator("#btn-theme")
    before = theme.get_attribute("aria-pressed")
    theme.click()
    assert theme.get_attribute("aria-pressed") != before, entry["file"]
    assert not errors and not requests, (entry["file"], errors, requests)
    context.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--build", action="store_true", help="refresh HTML and the portable receipt")
    args = parser.parse_args()
    version = json.loads((ARCHIFY / "package.json").read_text())["version"]
    assert version == "3.3.5", f"Expected Archify 3.3.5, found {version}"
    manifest = json.loads((HERE / "index.json").read_text())
    receipt = {"archify_version": version, "diagrams": []}
    with tempfile.TemporaryDirectory() as temp, sync_playwright() as playwright:
        scratch = Path(temp)
        host = scratch / "embed-test.html"
        host.write_text('<iframe sandbox="allow-scripts" width="1100" height="700"></iframe>')
        browser = playwright.chromium.launch(channel="chrome")
        for entry in manifest:
            source = HERE / entry["candidate"]
            candidate = json.loads(source.read_text())
            nodes = candidate.get("components", candidate.get("nodes"))
            paths = {ref["path"] for node in nodes for ref in node["sources"]}
            assert paths == set(entry["sources"]), f'Source list differs for {source.name}'
            assert entry["title"] == candidate["meta"]["title"] and entry["summary"].strip()
            for path in paths:
                pinned = subprocess.check_output(["git", "show", f'{candidate["meta"]["repository"]["revision"]}:{path}'], cwd=ROOT)
                assert pinned == (ROOT / path).read_bytes(), f'Source changed since diagram review: {path}'
            output = scratch / entry["file"]
            command = ["node", ARCHIFY / "bin/archify.mjs", "finalize", candidate["diagram_type"], source,
                       output, "--repo-root", ROOT, "--quality", "showcase", "--out-dir", scratch, "--json"]
            result = subprocess.run(command, cwd=ROOT, capture_output=True, text=True)
            if result.returncode:
                raise SystemExit(result.stdout + result.stderr)
            gates = json.loads(result.stdout)["gates"]
            assert all(gates[key] == "pass" for key in ("validate", "deliver", "check", "browser-check")), gates
            html = output.read_text()
            # Archify 3.3.5 labels its interactive canvas as one image. Expose
            # the focusable node buttons as children of a named group instead.
            image_role = 'role="img" lang="en" aria-labelledby="archify-diagram-title archify-diagram-description"'
            assert html.count(image_role) == 1, 'Review the Archify canvas accessibility contract'
            html = html.replace(image_role, image_role.replace('role="img"', 'role="group"'))
            output.write_text(html, encoding="utf-8")
            forbidden_prefixes = (str(ROOT), str(Path.home()), str(scratch), "/Users/", "/var/folders/", "/private/var/", "file:///")
            for prefix in forbidden_prefixes:
                assert prefix not in html, f'{output.name} contains a local path'
            verify_embedding(browser, entry, candidate, html, host)
            receipt["diagrams"].append({"candidate": source.name, "candidate_sha256": hashlib.sha256(source.read_bytes()).hexdigest(),
                                        "file": output.name, "file_sha256": hashlib.sha256(output.read_bytes()).hexdigest(),
                                        "bytes": output.stat().st_size, "checks": {**gates, "offline_srcdoc": "pass", "portable_paths": "pass"}})
            if not args.build:
                assert output.read_bytes() == (HERE / output.name).read_bytes(), f'Rebuild {output.name}'
        browser.close()
        encoded = json.dumps(receipt, indent=2) + "\n"
        if args.build:
            for entry in manifest:
                shutil.copyfile(scratch / entry["file"], HERE / entry["file"])
            (HERE / "receipt.json").write_text(encoded)
        else:
            assert encoded == (HERE / "receipt.json").read_text(), "Portable receipt differs"
    print(f'Verified {len(manifest)} diagrams against source pins and offline srcdoc embeds.')


if __name__ == "__main__":
    main()
