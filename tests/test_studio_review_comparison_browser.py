# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Browser E2E tests for #2532: intent-vs-implementation review and Studio review usability."""

from __future__ import annotations

import json
import os
import subprocess
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import pytest
from explorer_support import Browser, browser
from studio_dataset import READY
from test_explorer_review_query import node, scan_repo

from archkeel.cli.core_explorer_http import _ExplorerServer

pytestmark = pytest.mark.usefixtures("studio_assets")


def write_review_repo(root: Path) -> None:
    """Create a multi-package Python repo with covered, uncovered, planned, and unresolved edges."""
    (root / "src" / "app" / "runtime").mkdir(parents=True)
    (root / "src" / "app" / "io" / "store").mkdir(parents=True)
    (root / "src" / "app" / "io" / "net").mkdir(parents=True)
    for pkg in ("app", "app/runtime", "app/io", "app/io/store", "app/io/net"):
        (root / "src" / pkg / "__init__.py").write_text("", encoding="utf-8")
    (root / "src" / "app" / "runtime" / "runner.py").write_text(
        "from app.io.store.api import open_file, secret_admin, Handle\n"
        "from app.io.net.legacy import legacy_memo\n"
        "from app.missing_mod import ghost\n\n"
        "def run(handle: Handle) -> str:\n"
        "    open_file('x')\n"
        "    secret_admin()\n"
        "    legacy_memo()\n"
        "    return handle.ok() + handle.secret()\n",
        encoding="utf-8",
    )
    (root / "src" / "app" / "io" / "store" / "api.py").write_text(
        "class Handle:\n"
        "    def ok(self) -> str:\n"
        "        return 'ok'\n"
        "    def secret(self) -> str:\n"
        "        return 'raw'\n\n"
        "def open_file(path: str) -> str:\n"
        "    return path\n\n"
        "def secret_admin() -> None:\n"
        "    pass\n",
        encoding="utf-8",
    )
    (root / "src" / "app" / "io" / "net" / "legacy.py").write_text(
        "def legacy_memo() -> int:\n    return 1\n", encoding="utf-8"
    )
    (root / "src" / "app" / "io" / "net" / "lifecycle.py").write_text(
        "def placeholder() -> int:\n    return 2\n", encoding="utf-8"
    )
    (root / "AD-1.md").write_text("# AD-1\n", encoding="utf-8")
    (root / "archkeel.toml").write_text(
        '[scan]\nlanguage = "python"\nroots = ["src"]\nnamespace = "app"\n', encoding="utf-8"
    )
    rules = [
        {
            "id": "REQUIRES",
            "kind": "complete_requires",
            "include_type_checking": False,
            "rationale": "Only granted operations.",
            "decided_by": "architect",
            "provenance": ["AD-1.md"],
        },
        {
            "id": "PRIVATE",
            "kind": "interface_boundary",
            "rationale": "Only provides.",
            "decided_by": "architect",
            "provenance": ["AD-1.md"],
        },
    ]
    (root / ".archkeel.json").write_text(json.dumps(node("app", rules=rules)), encoding="utf-8")
    io_doc = node(
        "io",
        provides=[
            {
                "id": "storage",
                "operations": [
                    {
                        "name": "open_file",
                        "binding": "app.io.store.api:open_file",
                        "signature": {
                            "parameters": [{"name": "path", "type": "text"}],
                            "returns": "text",
                        },
                    },
                    {"name": "Handle", "binding": "app.io.store.api:Handle"},
                ],
            },
            {
                "id": "source-lifecycle",
                "operations": [
                    {
                        "name": "for_include",
                        "binding": "app.io.net.lifecycle:for_include",
                        "lifecycle": "planned",
                        "signature": {
                            "parameters": [{"name": "memo", "type": "text"}],
                            "returns": "integer",
                        },
                    }
                ],
            },
        ],
        types=[
            {
                "kind": "opaque",
                "name": "Handle",
                "binding": "app.io.store.api:Handle",
                "methods": [{"name": "ok"}, {"name": "secret"}],
            }
        ],
    )
    runtime_doc = node(
        "runtime",
        requires=[
            {
                "component": "io",
                "rationale": (
                    "Use storage ops and migrate legacy_memo to source-lifecycle.for_include(memo)."
                ),
                "through": [
                    "storage.open_file",
                    "storage.Handle",
                    "source-lifecycle.for_include",
                ],
                "uses": [{"type": "Handle", "members": ["ok"]}],
            }
        ],
    )
    (root / "src" / "app" / "io" / ".archkeel.json").write_text(
        json.dumps(io_doc), encoding="utf-8"
    )
    (root / "src" / "app" / "runtime" / ".archkeel.json").write_text(
        json.dumps(runtime_doc), encoding="utf-8"
    )
    env = {
        **os.environ,
        "GIT_AUTHOR_NAME": "Test",
        "GIT_AUTHOR_EMAIL": "t@t",
        "GIT_COMMITTER_NAME": "Test",
        "GIT_COMMITTER_EMAIL": "t@t",
    }
    subprocess.run(["git", "init", "-q"], cwd=root, check=True, env=env)
    subprocess.run(["git", "add", "-A"], cwd=root, check=True, env=env)
    subprocess.run(["git", "commit", "-qm", "init"], cwd=root, env=env)


def _drag_handle(page: Browser, selector: str, dy: float) -> None:
    box = page.evaluate(
        f"(() => {{ const r = document.querySelector({json.dumps(selector)})"
        ".getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()"
    )
    page.send("Input.dispatchMouseEvent", type="mouseMoved", x=box["x"], y=box["y"])
    page.send(
        "Input.dispatchMouseEvent",
        type="mousePressed",
        x=box["x"],
        y=box["y"],
        button="left",
        clickCount=1,
    )
    for step in range(1, 5):
        page.send(
            "Input.dispatchMouseEvent",
            type="mouseMoved",
            x=box["x"],
            y=box["y"] + dy * (step / 4),
            button="left",
        )
    page.send(
        "Input.dispatchMouseEvent",
        type="mouseReleased",
        x=box["x"],
        y=box["y"] + dy,
        button="left",
        clickCount=1,
    )
    page.evaluate("new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))")


def test_studio_review_comparison_addressable_context_and_resizable_panel(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "repo"
    write_review_repo(root)
    snap, fp = scan_repo(root, tmp_path / "cache", release_core, monkeypatch)
    server = _ExplorerServer(snap, root, 0, fingerprint=fp, core=lambda: release_core)
    with (
        server,
        ThreadPoolExecutor() as pool,
        browser(tmp_path / "chrome", width=1440, height=1200) as page,
    ):
        running = pool.submit(server.serve_forever)
        try:
            page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
            page.wait(READY, timeout=30)
            app_btn = '[data-id="component:app"] .ak-wb-card-button'
            page.wait(f"document.querySelector({json.dumps(app_btn)}) !== null", timeout=15)
            page.evaluate(
                f"document.querySelector({json.dumps(app_btn)})"
                ".dispatchEvent(new MouseEvent('dblclick', { bubbles: true }))"
            )
            page.facet("declared")
            page.wait("document.querySelectorAll('.react-flow__edge').length >= 1", timeout=20)

            # A1 + D5: Select Runtime -> IO edge by keyboard in Declared facet.
            page.evaluate(
                "(() => { const e = [...document.querySelectorAll('.react-flow__edge')]"
                ".find(el => (el.getAttribute('aria-label') || '')"
                ".toLowerCase().includes('runtime')); e.focus(); })()"
            )
            page.press("Enter")
            page.inspect_line()
            page.wait(
                "document.querySelector('#selection-details .inspector-review') !== null",
                timeout=15,
            )
            grants_sel = '#selection-details [data-review-section="grants"]'
            page.wait(f"document.querySelector({json.dumps(grants_sel)}) !== null", timeout=15)

            assert page.evaluate(f"document.querySelector({json.dumps(grants_sel)}).open") is False
            page.evaluate(f"document.querySelector({json.dumps(grants_sel + ' summary')}).click()")
            inspector_text = page.evaluate("document.querySelector('#selection-details').innerText")
            # A2 & A3: Consumer/provider, 4 conditions, grants, findings, known vs unresolved.
            assert "Consumer: runtime" in inspector_text and "Provider: io" in inspector_text
            for cond in ("covered:", "uncovered:", "planned_unobserved:", "undecided:"):
                assert cond in inspector_text, cond
            assert "storage.open_file" in inspector_text
            assert "Handle (ok)" in inspector_text
            assert "Canonical Eval findings" in inspector_text
            assert "no synthetic edge verdict" in inspector_text.lower()
            assert "Known resolved targets" in inspector_text
            assert "Unresolved sites" in inspector_text
            # A5: Planned declaration + indirect migration candidate (equivalence_inferred: false).
            assert "absence of observation is not absence" in inspector_text.lower()
            assert "equivalence_inferred: false" in inspector_text
            assert "source-lifecycle.for_include" in inspector_text

            # Provenance section distinguishes live vs evaluated contract revisions & freshness.
            prov_sel = '#selection-details [data-review-section="provenance"]'
            page.evaluate(f"document.querySelector({json.dumps(prov_sel + ' summary')}).click()")
            prov_text = page.evaluate(f"document.querySelector({json.dumps(prov_sel)}).innerText")
            for label in (
                "Snapshot ID",
                "Live contract rev",
                "Evaluated rev",
                "Source commit",
                "Input freshness",
                "Stored integrity",
            ):
                assert label in prov_text, label
            for label in ("Review scope", "Loaded sites", "Total sites", "Sites not loaded"):
                assert label in prov_text, label
            assert "drawn relationships" not in prov_text
            site_counts = page.evaluate(
                f"Object.fromEntries([...document.querySelector({json.dumps(prov_sel)})"
                ".querySelectorAll('dt')].map(t => "
                "[t.textContent, t.nextElementSibling.textContent]))"
            )
            loaded = int(site_counts["Loaded sites"].replace(",", ""))
            observed_sites = '[data-review-section="observed-accesses"] > ul > li'
            assert loaded == page.evaluate(
                f"document.querySelectorAll({json.dumps(observed_sites)}).length"
            )
            assert int(site_counts["Total sites"].replace(",", "")) == loaded + int(
                site_counts["Sites not loaded"].replace(",", "")
            )

            # Clickable source evidence opens SourceExcerpt (<pre> with line numbers).
            src_btn = "#selection-details .inspector-review .inspector-source-trigger"
            page.evaluate(f"document.querySelector({json.dumps(src_btn)}).click()")
            page.wait(
                "document.querySelector('#selection-details .source pre') !== null", timeout=10
            )

            # A1: Switch across Imports, Calls, Structure, Design, Explore keeping runtime -> io!
            endpoints = "#selection-details .inspector-review-endpoints"
            focused_edge = ".react-flow__edge.selected, .react-flow__edge.ak-wb-edge-focused"
            for facet in ("imports", "calls", "structure"):
                page.facet(facet)
                page.wait(
                    f"document.querySelector({json.dumps(endpoints)})"
                    "?.dataset.consumer === 'runtime'",
                    timeout=10,
                )
                assert (
                    page.evaluate(
                        f"document.querySelector({json.dumps(endpoints)})?.dataset.provider"
                    )
                    == "io"
                )
                if facet in ("imports", "calls"):
                    page.wait(
                        "document.querySelectorAll('.react-flow__edge').length === 0"
                        f" || document.querySelectorAll({json.dumps(focused_edge)}).length >= 1",
                        timeout=10,
                    )
                    if page.evaluate("document.querySelectorAll('.react-flow__edge').length > 0"):
                        assert (
                            page.evaluate(
                                f"document.querySelectorAll({json.dumps(focused_edge)}).length"
                            )
                            >= 1
                        )

            page.evaluate("document.getElementById('mode-design').click()")
            page.wait("document.getElementById('mode-design').ariaPressed === 'true'", timeout=15)
            page.wait(
                f"document.querySelector({json.dumps(endpoints)})?.dataset.consumer === 'runtime'",
                timeout=15,
            )
            page.evaluate("document.getElementById('mode-explore').click()")
            page.wait("document.getElementById('mode-explore').ariaPressed === 'true'", timeout=15)
            page.wait(READY, timeout=15)
            viewport = "document.querySelector('.react-flow__viewport')?.style.transform ?? ''"
            # The fixture has a fitted viewport distinct from React Flow's initial transform.
            page.wait(
                f"({viewport}).includes('translate') && "
                f"({viewport}) !== 'translate(0px, 0px) scale(1)'",
                timeout=10,
            )

            # D2: Preserve >= 80% diagram height at 1440x1200 when opening Violations drawer!
            pre_open_height = page.evaluate(
                "document.querySelector('.studio-whiteboard').getBoundingClientRect().height"
            )
            pre_open_vp = page.evaluate(viewport)
            viol_btn = '#verification-summary button[data-verif-action="violations"]'
            measurements = "document.querySelector('.studio-measurements')"
            page.evaluate(f"{measurements}.querySelector('summary').click()")
            page.wait(f"{measurements}.open")
            page.evaluate(f"document.querySelector({json.dumps(viol_btn)}).focus()")
            page.evaluate(f"document.querySelector({json.dumps(viol_btn)}).click()")
            page.wait("document.getElementById('verification').open === true", timeout=15)
            page.wait(
                "document.querySelectorAll('#verification-grouped-findings li').length >= 1",
                timeout=15,
            )

            open_height = page.evaluate(
                "document.querySelector('.studio-whiteboard').getBoundingClientRect().height"
            )
            ratio = open_height / pre_open_height
            assert ratio >= 0.80, (pre_open_height, open_height, ratio)
            assert not page.evaluate(f"{measurements}.open")
            page.evaluate(f"{measurements}.querySelector('summary').click()")
            page.wait(f"{measurements}.open")
            page.evaluate(f"document.querySelector({json.dumps(viol_btn)}).click()")
            page.wait(f"!{measurements}.open")

            # Resize panel via pointer drag and keyboard ArrowUp.
            before_panel_h = page.evaluate(
                "document.querySelector('.verification-panel').getBoundingClientRect().height"
            )
            _drag_handle(page, ".verification-resize-handle", -120)
            after_drag_h = page.evaluate(
                "document.querySelector('.verification-panel').getBoundingClientRect().height"
            )
            assert after_drag_h > before_panel_h + 60, (before_panel_h, after_drag_h)
            page.evaluate("document.querySelector('.verification-resize-handle').focus()")
            page.press("ArrowUp")
            after_key_h = page.evaluate(
                "document.querySelector('.verification-panel').getBoundingClientRect().height"
            )
            assert after_key_h > after_drag_h, (after_drag_h, after_key_h)

            # Cancelling a touch drag must stop later pointer movement from resizing the panel.
            point = page.evaluate(
                "(() => { const r = document.querySelector('.verification-resize-handle')"
                ".getBoundingClientRect(); return {x: r.x + r.width / 2, "
                "y: r.y + r.height / 2}; })()"
            )
            page.send("Input.dispatchTouchEvent", type="touchStart", touchPoints=[point])
            page.send(
                "Input.dispatchTouchEvent",
                type="touchMove",
                touchPoints=[{"x": point["x"], "y": point["y"] - 50}],
            )
            page.wait(
                "document.querySelector('.verification-panel').getBoundingClientRect().height"
                f" > {after_key_h + 20}",
                timeout=5,
            )
            page.send("Input.dispatchTouchEvent", type="touchCancel", touchPoints=[])
            cancelled_h = page.evaluate(
                "document.querySelector('.verification-panel').getBoundingClientRect().height"
            )
            page.send(
                "Input.dispatchMouseEvent", type="mouseMoved", x=point["x"], y=point["y"] + 30
            )
            assert (
                page.evaluate(
                    "document.querySelector('.verification-panel').getBoundingClientRect().height"
                )
                == cancelled_h
            )

            # Expand grouped finding -> SourceExcerpt -> click finding -> highlights edge.
            page.evaluate(
                "document.querySelector("
                "'#verification-grouped-findings button[aria-expanded]').click()"
            )
            page.wait(
                "document.querySelectorAll('.verification-canonical-item').length >= 1",
                timeout=10,
            )
            page.evaluate(
                "document.querySelector("
                "'.verification-canonical-item .inspector-source-trigger').click()"
            )
            page.wait(
                "document.querySelector('.verification-canonical-item .source pre') !== null",
                timeout=10,
            )
            page.evaluate("document.querySelector('.verification-canonical-item button').click()")
            page.wait(
                f"document.querySelector({json.dumps(endpoints)})?.dataset.consumer === 'runtime'",
                timeout=10,
            )

            selected = (
                """document.querySelector('#selection-details [aria-label="Selected finding"]')"""
            )
            page.wait(f"{selected}?.querySelector('.marked') != null", timeout=10)
            assert page.evaluate(f"{selected}.querySelector('strong').innerText") == page.evaluate(
                "document.querySelector('.verification-canonical-item button code').innerText"
            )
            assert page.evaluate(f"{selected}.querySelector('.marked').innerText") == page.evaluate(
                "document.querySelector('.verification-canonical-item .marked').innerText"
            )

            # Close Violations panel -> restores diagram height, focus, and viewport!
            page.evaluate("document.getElementById('verification-close').click()")
            page.wait("document.getElementById('verification').open === false", timeout=10)
            page.wait("document.activeElement?.dataset.verifAction === 'violations'", timeout=10)
            restored_height = page.evaluate(
                "document.querySelector('.studio-whiteboard').getBoundingClientRect().height"
            )
            assert restored_height >= pre_open_height - 2
            assert page.evaluate("document.activeElement?.dataset.verifAction") == "violations"
            assert page.evaluate(viewport) == pre_open_vp
            page.wait(f"{measurements}.open")
            page.evaluate("document.querySelector('[data-verif-action=gaps]').click()")
            page.wait("document.activeElement?.getAttribute('aria-label') === 'Gaps'", timeout=10)
            assert page.evaluate("document.getElementById('verification-verdict').value") == ""
        finally:
            server.shutdown()
            running.result(timeout=5)
