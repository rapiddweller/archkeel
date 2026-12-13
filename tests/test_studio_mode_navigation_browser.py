# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Chrome E2E tests for P0-E breadcrumbs, #2533 layer Open, P0-4 drawer/edges, P1-2, P1-3."""

from __future__ import annotations

import json
import os
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from queue import Queue
from threading import Thread

import pytest
from corpus_support import commit_tree
from explorer_support import Browser, browser
from studio_dataset import READY
from test_explorer_verdict import _plants, _scan

from archkeel.cli.core_explorer_http import _ExplorerServer
from archkeel.explorer.snapshot.store import SnapshotIdentity, publish_snapshot
from archkeel.explorer_finding import Basis, Finding, finding_row_body
from archkeel.explorer_queries import populate
from archkeel.explorer_verdict import VerdictRows

pytestmark = pytest.mark.usefixtures("studio_assets")


def _write_system_project(root: Path) -> None:
    root.mkdir(parents=True, exist_ok=True)
    (root / "archkeel.toml").write_text(
        '[scan]\nlanguage = "python"\nroots = ["demo"]\nnamespace = "demo"\n',
        encoding="utf-8",
    )
    for rel in ("", "native", "native/core_a", "native/core_b", "shell", "util"):
        pkg = root / "demo" / rel if rel else root / "demo"
        pkg.mkdir(parents=True, exist_ok=True)
        (pkg / "__init__.py").write_text("", encoding="utf-8")
    (root / "demo" / "util" / "helpers.py").write_text(
        "def helper() -> int:\n    return 42\n", encoding="utf-8"
    )
    (root / "demo" / "util" / ".archkeel.json").write_text(
        json.dumps(
            {
                "schema": "archkeel-contract-6",
                "id": "util",
                "layer": "core",
                "responsibilities": ["Standalone utilities."],
            }
        ),
        encoding="utf-8",
    )
    (root / "demo" / "native" / "core_a" / "api.py").write_text(
        "def run() -> int:\n    return 1\n", encoding="utf-8"
    )
    (root / "demo" / "native" / "core_b" / "impl.py").write_text(
        "from demo.native.core_a.api import run\n\ndef call_a() -> int:\n    return run()\n",
        encoding="utf-8",
    )
    (root / "demo" / "shell" / "cmd.py").write_text(
        "from demo.native.core_a.api import run\n\ndef main() -> int:\n    return run()\n",
        encoding="utf-8",
    )
    (root / ".archkeel.json").write_text(
        json.dumps(
            {
                "schema": "archkeel-contract-6",
                "id": "archkeel",
                "responsibilities": ["Own the system."],
            }
        ),
        encoding="utf-8",
    )
    (root / "demo" / "native" / ".archkeel.json").write_text(
        json.dumps(
            {
                "schema": "archkeel-contract-6",
                "id": "native",
                "layer": "core",
                "responsibilities": ["Own native core."],
            }
        ),
        encoding="utf-8",
    )
    (root / "demo" / "native" / "core_a" / ".archkeel.json").write_text(
        json.dumps(
            {
                "schema": "archkeel-contract-6",
                "id": "core_a",
                "layer": "foundation",
                "responsibilities": ["Core A."],
                "provides": [
                    {
                        "id": "api",
                        "operations": [
                            {
                                "name": "run",
                                "binding": "demo.native.core_a.api:run",
                                "signature": {"parameters": [], "returns": "integer"},
                            }
                        ],
                    }
                ],
            }
        ),
        encoding="utf-8",
    )
    (root / "demo" / "native" / "core_b" / ".archkeel.json").write_text(
        json.dumps(
            {
                "schema": "archkeel-contract-6",
                "id": "core_b",
                "layer": "evaluation",
                "responsibilities": ["Core B."],
                "requires": [
                    {
                        "component": "core_a",
                        "rationale": "Call Core A.",
                        "through": ["api.run"],
                    }
                ],
            }
        ),
        encoding="utf-8",
    )
    (root / "demo" / "shell" / ".archkeel.json").write_text(
        json.dumps(
            {
                "schema": "archkeel-contract-6",
                "id": "shell",
                "layer": "edge",
                "responsibilities": ["Shell commands."],
                "requires": [
                    {"component": "core_a", "rationale": "Call Core A.", "through": ["api.run"]}
                ],
            }
        ),
        encoding="utf-8",
    )


def _start_studio(root: Path, cache: Path) -> tuple[subprocess.Popen[str], str]:
    proc = subprocess.Popen(
        [
            sys.executable,
            "-m",
            "archkeel.cli",
            "studio",
            "--root",
            str(root),
            "--no-open",
            "--json",
        ],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        env=os.environ | {"XDG_CACHE_HOME": str(cache)},
    )
    stdout = proc.stdout
    assert stdout is not None
    lines: Queue[str] = Queue()
    Thread(target=lambda: lines.put(stdout.readline()), daemon=True).start()
    raw = lines.get(timeout=60)
    info = json.loads(raw)
    assert "url" in info, (info, proc.stderr.read() if proc.stderr else "")
    return proc, str(info["url"]).rstrip("/")


def _wait_edges(page: Browser, selector: str = ".ak-wb .react-flow__edge") -> None:
    page.wait(f"document.querySelectorAll({json.dumps(selector)}).length >= 1", timeout=30)
    page.evaluate("new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))")


def _verify_edge_activation(page: Browser, stage: str, edge_sel: str, active_sel: str) -> None:
    events = (
        "edge.focus();"
        " edge.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));",
        "edge.focus();"
        " edge.dispatchEvent("
        "new KeyboardEvent('keydown', { key: ' ', code: 'Space', bubbles: true }));",
        "edge.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true }));",
    )
    pane = json.dumps(f"{stage} .react-flow__pane")
    target = json.dumps(edge_sel)
    for event_js in events:
        page.evaluate(
            f"(() => {{ document.querySelector({pane}).click(); "
            f"const edge = document.querySelector({target}); {event_js} }})()"
        )
        if stage == ".ak-wb":
            page.inspect_line()
        page.wait(active_sel, timeout=10)


def _dblclick(page: Browser, selector: str) -> None:
    page.evaluate(
        f"document.querySelector({json.dumps(selector)})"
        ".dispatchEvent(new MouseEvent('dblclick', { bubbles: true }))"
    )


def _wait_crumbs(page: Browser, count: int, comparator: str = "===") -> None:
    page.wait(
        f"document.querySelectorAll('#scope-breadcrumbs :is(button, strong)').length"
        f" {comparator} {count}",
        timeout=20,
    )


def test_mode_navigation_breadcrumbs_empty_states_and_layer_cards_in_chrome(
    tmp_path: Path, release_core: Path
) -> None:
    root = tmp_path / "project"
    _write_system_project(root)
    commit_tree(root)
    proc, url = _start_studio(root, tmp_path / "cache")
    try:
        with browser(tmp_path / "chrome", width=1440, height=900) as page:
            page.send("Page.navigate", url=url)
            page.wait(READY, timeout=30)

            # Open root `archkeel` component to view `native` and `shell` with edges.
            arch_card = '[data-id="component:archkeel"] .ak-wb-card-button'
            native_card = '[data-id="component:native"] .ak-wb-card-button'
            page.wait(f"document.querySelector({json.dumps(arch_card)}) !== null", timeout=15)
            _dblclick(page, arch_card)
            page.wait(f"document.querySelector({json.dumps(native_card)}) !== null", timeout=15)

            # P0-4 on Explore map SVG edges: keyboard Enter / Space and MouseEvent click.
            page.facet("imports")
            _wait_edges(page)
            _verify_edge_activation(
                page,
                ".ak-wb",
                ".ak-wb .react-flow__edge",
                "document.querySelector('#selection-details')?.textContent.length > 0",
            )

            # Drill into `native`: #2533 hides dead `Open` button on virtual <<layer>> groups.
            page.evaluate(
                "document.querySelector("
                "'#architecture-tree .studio-tree-expand[aria-expanded=\"false\"]')?.click()"
            )
            native_tree = '#architecture-tree [data-component-id="component:native"]'
            arch_tree = '#architecture-tree [data-component-id="component:archkeel"]'
            shell_tree = '#architecture-tree [data-component-id="component:shell"]'
            util_tree = '#architecture-tree [data-component-id="component:util"]'
            page.wait(f"document.querySelector({json.dumps(native_tree)}) !== null", timeout=10)
            _dblclick(page, native_tree)
            _wait_crumbs(page, 3, ">=")
            page.wait("document.querySelectorAll('.ak-wb-group').length >= 1", timeout=20)
            layer_open_buttons = page.evaluate(
                """[...document.querySelectorAll('.ak-wb-group')]
                  .filter(g => g.querySelector('.ak-wb-stereotype')?.textContent?.includes('layer'))
                  .map(g => [...g.querySelectorAll('.ak-wb-group-head button')]
                    .filter(b => b.textContent.trim() === 'Open').length)"""
            )
            assert layer_open_buttons and all(count == 0 for count in layer_open_buttons), (
                layer_open_buttons
            )

            # P1-3: Switching Explore -> Design while scoped to `native` preserves `native`.
            page.evaluate("document.getElementById('mode-design').click()")
            page.wait(
                "document.querySelector('.ak-uml-title')?.textContent.includes('native')",
                timeout=20,
            )
            modes = "[...document.querySelectorAll('.studio-mode .studio-control')]"
            visible = modes + ".filter(b => b.offsetWidth).map(b => b.innerText)"
            assert page.evaluate(visible) == ["Explore", "Design", "Scenarios"]
            active = modes + ".filter(b => b.ariaPressed === 'true').map(b => b.id)"
            assert page.evaluate(active) == ["mode-design"]
            page.evaluate("document.getElementById('story').click()")
            page.wait(f"{active}.join() === 'story'")
            # Scenarios suspends the map. Wait for Explore to restore the snapshot tree.
            page.evaluate("document.getElementById('mode-explore').click()")
            page.wait(READY, timeout=20)
            page.wait(
                "document.querySelector('#scope-breadcrumbs')?.textContent.includes('native')",
                timeout=20,
            )
            assert page.evaluate(active) == ["mode-explore"]
            _wait_crumbs(page, 3)
            crumb = "document.querySelector('#scope-breadcrumbs button:last-of-type')"
            assert page.evaluate(f"{crumb}.textContent") == "archkeel"
            assert page.evaluate(f"getComputedStyle({crumb}).fontSize") == "14px"
            assert page.evaluate(f"{crumb}.offsetHeight") >= 32
            page.evaluate(f"{crumb}.click()")
            _wait_crumbs(page, 2)
            assert not page.evaluate("document.querySelector('.studio-error')?.textContent")

            # P0-E: Double-clicking `archkeel` in Architecture Tree opens `archkeel` map.
            _dblclick(page, native_tree)
            _wait_crumbs(page, 3)
            _dblclick(page, arch_tree)
            _wait_crumbs(page, 2)

            # P1-2: Empty views disambiguate reasons and expose direct parent navigation button.
            _dblclick(page, shell_tree)
            page.wait(
                "document.querySelector('#scope-breadcrumbs')?.textContent.includes('shell')",
                timeout=20,
            )
            page.facet("declared")
            page.wait(
                "document.querySelector('.ak-wb-page-count')?.textContent"
                ".includes('grants cross this boundary')",
                timeout=10,
            )
            assert page.evaluate("Boolean(document.querySelector('.ak-wb-facet-link'))")
            # No inter-part records exist here. Do not offer an empty interface map.
            assert page.evaluate(
                """document.querySelector('#map-facets option[value="interfaces"]') === null"""
            )
            page.evaluate("document.querySelector('.ak-wb-facet-link').click()")
            _wait_crumbs(page, 2)
            _dblclick(page, util_tree)
            page.wait(
                "document.querySelector('#scope-breadcrumbs')?.textContent.includes('util')",
                timeout=15,
            )
            # With no local calls, the diagram still shows module cards.
            page.wait("!!document.querySelector('[data-kind=module]')", timeout=10)
            assert page.evaluate(
                """document.querySelector('#map-facets option[value="calls"]') === null"""
            )
            # P0-4 on Design UmlBoard edges (keyboard Enter/Space & MouseEvent click).
            _dblclick(page, arch_tree)
            _wait_crumbs(page, 2)
            page.evaluate("document.getElementById('mode-design').click()")
            _wait_edges(page, ".ak-uml-stage .react-flow__edge[tabindex='0']")
            _verify_edge_activation(
                page,
                ".ak-uml-stage",
                '.ak-uml-stage .react-flow__edge[tabindex="0"]',
                "document.querySelector('.ak-uml-stage .react-flow__edge.selected') !== null",
            )
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait(timeout=5)


def test_verification_drawer_preserves_whiteboard_height_with_1050_findings(
    release_core: Path, tmp_path: Path
) -> None:
    import sqlite3

    with _scan(release_core, tmp_path / "cache", _plants()) as scan:
        with sqlite3.connect(scan.snapshot) as db:
            rows = [
                (
                    f"{10000 + i:08d}",
                    "BOUNDARY",
                    json.dumps(
                        finding_row_body(
                            Finding(
                                rule="BOUNDARY",
                                subject=f"shop.order.fn_{i}",
                                at="shop/order.py:1",
                                basis=Basis.PROVEN,
                                components=("order", "catalog"),
                                detail={"target": "catalog"},
                            )
                        )
                    ),
                )
                for i in range(1050)
            ]
            db.executemany("INSERT INTO violation VALUES (?,?,?)", rows)
            doc = json.loads(db.execute("SELECT document FROM frame").fetchone()[0])
            doc["verification"]["findings_count"] = len(rows)
            doc["verification"]["status"] = "FAIL"
            db.execute("UPDATE frame SET document = ?", (json.dumps(doc),))
            db.execute("UPDATE verdict SET status = 'FAIL', rules_violated = 1")
            db.commit()

        server = _ExplorerServer(scan.snapshot, scan.root, 0, fingerprint=scan.fingerprint)
        with server, ThreadPoolExecutor() as pool:
            worker = pool.submit(server.serve_forever)
            try:
                url = f"http://127.0.0.1:{server.server_port}/"
                with browser(tmp_path / "chrome", width=1440, height=1200) as page:
                    page.send("Page.navigate", url=url)
                    page.wait(READY, timeout=30)
                    pre_open = page.evaluate(
                        "document.querySelector('.ak-wb').getBoundingClientRect().height"
                    )
                    page.evaluate(
                        "document.querySelector('.verification-drawer > summary').click()"
                    )
                    page.wait(
                        "document.querySelector('.verification-drawer')?.hasAttribute('open')",
                        timeout=10,
                    )
                    page.wait(
                        "document.querySelectorAll('#verification-counts li').length >= 4",
                        timeout=15,
                    )
                    metrics = page.evaluate(
                        """(() => {
                          const h = s => document.querySelector(s)?.getBoundingClientRect().height;
                          const wb = h('.ak-wb');
                          const drawer = h('.verification-drawer');
                          const container = h('.studio-main') ?? (wb + drawer);
                          const hasHandle = Boolean(
                            document.querySelector('.verification-resize-handle'));
                          return { wb, drawer, container, hasHandle };
                        })()"""
                    )
                    ratio = metrics["wb"] / pre_open
                    assert ratio >= 0.80, (metrics, pre_open, ratio)
                    assert metrics["drawer"] <= metrics["container"] * 0.20, metrics
                    assert metrics["hasHandle"]
            finally:
                server.shutdown()
                worker.result(timeout=5)


def test_system_mode_unwrapped_root_breadcrumb_after_design_switch(
    release_core: Path, tmp_path: Path
) -> None:
    root = tmp_path / "sysproj"
    _write_system_project(root)
    topology = {
        "version": 1,
        "system_parts": [
            {"id": "native", "title": "native"},
            {"id": "shell", "title": "shell"},
        ],
        "components": [
            {"id": "native", "name": "native", "parent": None},
            {"id": "core_a", "name": "core_a", "parent": "native"},
            {"id": "shell", "name": "shell", "parent": None},
        ],
        "modules": [
            {
                "name": "demo.native.core_a.api",
                "path": "demo/native/core_a/api.py",
                "component": "core_a",
            },
            {"name": "demo.shell.cmd", "path": "demo/shell/cmd.py", "component": "shell"},
        ],
        "edges": [],
    }
    snap = tmp_path / "sys.sqlite3"
    publish_snapshot(
        snap,
        SnapshotIdentity("rev", "policy", "source"),
        lambda db: populate(
            db,
            topology,
            root,
            VerdictRows("PASS", 0, 0, 0, "sys", {}, (), (), {}, (), ()),
        ),
        "complete",
    )
    with (
        _ExplorerServer(snap, root, 0, core=lambda: release_core) as server,
        ThreadPoolExecutor() as pool,
    ):
        worker = pool.submit(server.serve_forever)
        try:
            url = f"http://127.0.0.1:{server.server_port}/"
            with browser(tmp_path / "chrome", width=1440, height=900) as page:
                page.send("Page.navigate", url=url)
                page.wait(READY, timeout=30)
                native_card = '[data-id="component:native"] .ak-wb-card-button'
                page.wait(f"document.querySelector({json.dumps(native_card)}) !== null", timeout=15)
                _dblclick(page, native_card)
                page.wait(
                    "document.querySelector('#scope-breadcrumbs')?.textContent.includes('native')",
                    timeout=15,
                )
                page.evaluate("document.getElementById('mode-design').click()")
                page.wait(
                    "document.querySelector('.ak-uml-title')?.textContent.includes('native')",
                    timeout=15,
                )
                page.evaluate("document.getElementById('mode-explore').click()")
                page.wait(
                    "document.querySelector('#scope-breadcrumbs button') !== null",
                    timeout=15,
                )
                page.evaluate("document.querySelector('#scope-breadcrumbs button').click()")
                page.wait(
                    f"document.querySelector({json.dumps(native_card)}) !== null",
                    timeout=15,
                )
                assert not page.evaluate("document.querySelector('.studio-error')?.textContent")
        finally:
            server.shutdown()
            worker.result(timeout=5)
