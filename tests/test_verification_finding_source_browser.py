# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A finding opens its cited source without losing the map context."""

from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

import pytest
from explorer_support import browser
from studio_dataset import READY
from test_explorer_verdict import _plants, _scan

from archkeel.cli.core_explorer_http import _ExplorerServer

pytestmark = pytest.mark.usefixtures("studio_assets")


def test_finding_opens_exact_source_and_restores_map(release_core: Path, tmp_path: Path) -> None:
    with _scan(release_core, tmp_path / "cache", _plants()) as scan:
        with _ExplorerServer(scan.snapshot, scan.root, 0) as server, ThreadPoolExecutor() as pool:
            running = pool.submit(server.serve_forever)
            try:
                with browser(tmp_path / "profile", width=1440, height=1000) as page:
                    page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                    page.wait(READY, 60)
                    page.wait("document.querySelector('.react-flow__node-card') !== null")
                    page.evaluate(
                        "document.querySelector('.react-flow__node-card "
                        ".ak-wb-card-button').click()"
                    )
                    selected = page.evaluate(
                        "document.querySelector('.react-flow__node.selected')?.dataset.id"
                    )
                    assert selected
                    viewport = page.evaluate(
                        "document.querySelector('.react-flow__viewport').style.transform"
                    )
                    page.evaluate(
                        "document.querySelector('[data-verif-action=violations]').click()"
                    )
                    page.wait(
                        "document.querySelectorAll('#verification-findings > li').length >= 2"
                    )
                    for index, key in ((0, "Enter"), (1, " ")):
                        row = f"document.querySelectorAll('#verification-findings > li')[{index}]"
                        page.evaluate(f"{row}.querySelector('summary').focus()")
                        page.press(key)
                        page.wait(f"Boolean({row}.querySelector('.source .marked'))", timeout=15)
                        state = page.evaluate(f"""(() => {{
                          const row = {row}, panel = document.querySelector('.verification-panel');
                          const line = row.querySelector('.source .marked');
                          const source = row.querySelector('.inspector-source-trigger');
                          const b = line.getBoundingClientRect(), p = panel.getBoundingClientRect();
                          return {{ text: line.textContent, label: source.textContent,
                            visible: b.top >= p.top && b.bottom <= p.bottom, height: p.height }};
                        }})()""")
                        assert state["visible"] and state["height"] >= 400, state
                        assert state["text"].startswith(state["label"].rsplit(":", 1)[1] + ":"), (
                            state
                        )
                    page.press("Escape")
                    page.wait("!document.querySelector('#verification').open")
                    page.wait(
                        "document.querySelector('.react-flow__viewport').style.transform === "
                        f"{viewport!r}"
                    )
                    assert (
                        page.evaluate(
                            "document.querySelector('.react-flow__node.selected')?.dataset.id"
                        )
                        == selected
                    )
            finally:
                server.shutdown()
                running.result(timeout=5)


def test_finding_without_source_reference_stays_unknown(release_core: Path, tmp_path: Path) -> None:
    with _scan(release_core, tmp_path / "cache", _plants()) as scan:
        with _ExplorerServer(scan.snapshot, scan.root, 0) as server, ThreadPoolExecutor() as pool:
            running = pool.submit(server.serve_forever)
            try:
                with browser(tmp_path / "profile", width=1440, height=1000) as page:
                    page.send(
                        "Page.addScriptToEvaluateOnNewDocument",
                        source="""(() => {
                          const original = window.fetch;
                          window.sourceRequests = 0;
                          window.fetch = async (...args) => {
                            const response = await original(...args);
                            const url = new URL(args[0], location.href);
                            if (url.pathname === '/api/v1/source') window.sourceRequests++;
                            if (url.pathname !== '/api/v1/verification') return response;
                            const result = await response.json();
                            if (result.verification?.findings?.length) {
                              result.verification.findings[0].source_references =
                                result.verification.findings[0].locations.map(() => null);
                            }
                            return Response.json(result);
                          };
                        })()""",
                    )
                    page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                    page.wait(READY, 60)
                    page.wait("document.querySelector('[data-verif-action=violations]') !== null")
                    page.evaluate(
                        "document.querySelector('[data-verif-action=violations]').click()"
                    )
                    page.wait(
                        "document.querySelector('#verification-findings > li summary') !== null"
                    )
                    page.evaluate(
                        "document.querySelector('#verification-findings > li summary').click()"
                    )
                    row = "document.querySelector('#verification-findings > li')"
                    page.wait(f"{row}.innerText.includes('Source reference is not published.')")
                    page.wait(
                        "document.querySelector('.verification-panel')"
                        ".getBoundingClientRect().height >= 400"
                    )
                    assert page.evaluate(f"{row}.querySelector('details').open")
                    assert page.evaluate("window.sourceRequests") == 0
                    assert not page.evaluate(f"Boolean({row}.querySelector('.source .marked'))")
            finally:
                server.shutdown()
                running.result(timeout=5)


def test_duplicate_null_ids_open_only_the_selected_finding(
    release_core: Path, tmp_path: Path
) -> None:
    with _scan(release_core, tmp_path / "cache", _plants()) as scan:
        with _ExplorerServer(scan.snapshot, scan.root, 0) as server, ThreadPoolExecutor() as pool:
            running = pool.submit(server.serve_forever)
            try:
                with browser(tmp_path / "profile", width=1440, height=1000) as page:
                    page.send(
                        "Page.addScriptToEvaluateOnNewDocument",
                        source="""(() => {
                          const original = window.fetch;
                          window.fetch = async (...args) => {
                            const response = await original(...args);
                            if (new URL(args[0], location.href).pathname !== '/api/v1/verification')
                              return response;
                            const result = await response.json();
                            const rows = result.verification?.findings;
                            if (rows?.length >= 2 && rows[0].locations.length >= 2 &&
                                rows[0].source_references?.[1]) {
                              rows[1].locations = [rows[0].locations[1]];
                              rows[1].source_references = [rows[0].source_references[1]];
                              rows[0].locations = [rows[0].locations[0]];
                              rows[0].source_references = [rows[0].source_references[0]];
                              rows[0].id = rows[1].id = null;
                              rows[1].rule = rows[0].rule;
                              rows[1].source = rows[0].source;
                              rows[1].target = rows[0].target;
                              window.duplicateLocations = [
                                rows[0].locations[0], rows[1].locations[0]
                              ];
                            }
                            return Response.json(result);
                          };
                        })()""",
                    )
                    page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                    page.wait(READY, 60)
                    page.wait("document.querySelector('[data-verif-action=violations]') !== null")
                    page.evaluate(
                        "document.querySelector('[data-verif-action=violations]').click()"
                    )
                    page.wait(
                        "document.querySelectorAll('#verification-findings > li').length >= 2"
                    )
                    locations = page.evaluate("window.duplicateLocations")
                    assert len(locations) == 2 and locations[0] != locations[1]
                    first = "document.querySelectorAll('#verification-findings > li')[0]"
                    second = "document.querySelectorAll('#verification-findings > li')[1]"
                    page.evaluate(f"{first}.querySelector('summary').click()")
                    page.wait(f"Boolean({first}.querySelector('.source .marked'))", timeout=15)
                    assert not page.evaluate(f"Boolean({second}.querySelector('.source .marked'))")
                    page.evaluate(f"{second}.querySelector('summary').click()")
                    page.wait(f"Boolean({second}.querySelector('.source .marked'))", timeout=15)
                    for row in (first, second):
                        assert page.evaluate(f"""(() => {{
                          const row = {row};
                          const label = row.querySelector('.inspector-source-trigger').textContent;
                          const line = row.querySelector('.source .marked').textContent;
                          const path = label.slice(0, label.lastIndexOf(':'));
                          return line.startsWith(label.split(':').at(-1) + ':') &&
                            row.querySelector('.source h2').textContent === path;
                        }})()""")
            finally:
                server.shutdown()
                running.result(timeout=5)


def test_missing_first_reference_does_not_open_a_later_location(
    release_core: Path, tmp_path: Path
) -> None:
    with _scan(release_core, tmp_path / "cache", _plants()) as scan:
        with _ExplorerServer(scan.snapshot, scan.root, 0) as server, ThreadPoolExecutor() as pool:
            running = pool.submit(server.serve_forever)
            try:
                with browser(tmp_path / "profile", width=1440, height=1000) as page:
                    page.send(
                        "Page.addScriptToEvaluateOnNewDocument",
                        source="""(() => {
                          const original = window.fetch;
                          window.sourceRequests = 0;
                          window.fetch = async (...args) => {
                            const response = await original(...args);
                            const url = new URL(args[0], location.href);
                            if (url.pathname === '/api/v1/source') window.sourceRequests++;
                            if (url.pathname !== '/api/v1/verification') return response;
                            const result = await response.json();
                            const rows = result.verification?.findings;
                            if (rows?.length && rows[0].locations.length >= 2 &&
                                rows[0].source_references?.[1]) {
                              rows[0].locations = [rows[0].locations[0], rows[0].locations[1]];
                              rows[0].source_references = [null, rows[0].source_references[1]];
                            }
                            return Response.json(result);
                          };
                        })()""",
                    )
                    page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                    page.wait(READY, 60)
                    page.wait("document.querySelector('[data-verif-action=violations]') !== null")
                    page.evaluate(
                        "document.querySelector('[data-verif-action=violations]').click()"
                    )
                    row = "document.querySelector('#verification-findings > li')"
                    page.wait(f"Boolean({row}?.querySelector('summary'))")
                    page.evaluate(f"{row}.querySelector('summary').click()")
                    page.wait(f"{row}.innerText.includes('Source reference is not published.')")
                    page.wait(f"Boolean({row}.querySelector('.inspector-source-trigger'))")
                    assert page.evaluate("window.sourceRequests") == 0
                    page.evaluate(f"{row}.querySelector('.inspector-source-trigger').click()")
                    page.wait(f"Boolean({row}.querySelector('.source .marked'))", timeout=15)
                    assert page.evaluate(f"""(() => {{
                      const row = {row};
                      const label = row.querySelector('.inspector-source-trigger').textContent;
                      const line = row.querySelector('.source .marked').textContent;
                      const path = label.slice(0, label.lastIndexOf(':'));
                      return line.startsWith(label.split(':').at(-1) + ':') &&
                        row.querySelector('.source h2').textContent === path;
                    }})()""")
                    assert page.evaluate("window.sourceRequests") == 1
            finally:
                server.shutdown()
                running.result(timeout=5)


def test_reopening_a_finding_reloads_anchor_and_refuses_changed_source(
    release_core: Path, tmp_path: Path
) -> None:
    with _scan(release_core, tmp_path / "cache", _plants()) as scan:
        with _ExplorerServer(scan.snapshot, scan.root, 0) as server, ThreadPoolExecutor() as pool:
            running = pool.submit(server.serve_forever)
            try:
                with browser(tmp_path / "profile", width=1440, height=1000) as page:
                    page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                    page.wait(READY, 60)
                    page.wait("document.querySelector('[data-verif-action=violations]') !== null")
                    page.evaluate(
                        "document.querySelector('[data-verif-action=violations]').click()"
                    )
                    row = "document.querySelector('#verification-findings > li')"
                    page.wait(f"Boolean({row}?.querySelector('summary'))")
                    page.evaluate(f"{row}.querySelector('summary').click()")
                    page.wait(f"Boolean({row}.querySelector('.source .marked'))", timeout=15)
                    label = page.evaluate(
                        f"{row}.querySelector('.inspector-source-trigger').textContent"
                    )
                    page.wait(
                        f"[...{row}.querySelectorAll('button')]"
                        ".some(b => b.textContent === 'Next lines')"
                    )
                    page.evaluate(
                        f"[...{row}.querySelectorAll('button')]"
                        ".find(b => b.textContent === 'Next lines').click()"
                    )
                    page.wait(f"!{row}.querySelector('.source .marked')")
                    page.evaluate(f"{row}.querySelector('summary').click()")
                    page.wait(f"!{row}.querySelector('details').open")
                    page.evaluate(f"{row}.querySelector('summary').click()")
                    page.wait(f"Boolean({row}.querySelector('.source .marked'))", timeout=15)
                    assert page.evaluate(
                        f"{row}.querySelector('.source .marked').textContent"
                    ).startswith(label.rsplit(":", 1)[1] + ":")
                    source_path = scan.root / label.rsplit(":", 1)[0]
                    source_path.write_text(source_path.read_text() + "\n# changed after scan\n")
                    page.evaluate(f"{row}.querySelector('summary').click()")
                    page.wait(f"!{row}.querySelector('details').open")
                    page.evaluate(f"{row}.querySelector('summary').click()")
                    page.wait(
                        f"{row}.innerText.includes('Unknown: Could not load source.')", timeout=15
                    )
                    assert not page.evaluate(f"Boolean({row}.querySelector('.source .marked'))")
                    url = page.evaluate(
                        "performance.getEntriesByType('resource').map(e => new URL(e.name))"
                        ".filter(u => u.pathname === '/api/v1/source').at(-1).href"
                    )
                    params = parse_qs(urlsplit(url).query)
                    assert params["snapshot"] == [scan.snapshot.stem]
                    relpath, marked = label.rsplit(":", 1)
                    content = source_path.read_text().splitlines(keepends=True)
                    content[int(marked) - 1] = content[int(marked) - 1].rstrip() + "  # rescanned\n"
                    source_path.write_text("".join(content))
                    files = _plants() | {relpath: source_path.read_text()}
                    with _scan(release_core, tmp_path / "replacement", files) as replacement:
                        assert replacement.snapshot != scan.snapshot
                        new_page = replacement.ask("source", reference=params["reference"][0])
                        assert any("# rescanned" in line for line in new_page["lines"])
                        server.state.snapshot = replacement.snapshot
                        page.evaluate(f"{row}.querySelector('summary').click()")
                        page.wait(f"!{row}.querySelector('details').open")
                        page.evaluate(f"{row}.querySelector('summary').click()")
                        page.wait(f"{row}.innerText.includes('Unknown: Could not load source.')")
                        assert not page.evaluate(f"Boolean({row}.querySelector('.source .marked'))")
            finally:
                server.shutdown()
                running.result(timeout=5)
