# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Regression tests for Studio UX & Human-Agent Collaboration (UX-01 .. UX-05)."""

from __future__ import annotations

import json
import os
import subprocess
import sys
import time
from pathlib import Path
from queue import Queue
from threading import Thread

import pytest
from corpus_support import commit_tree
from explorer_support import Browser, browser
from studio_dataset import READY

from archkeel.exchange.core_contract import apply_edit, read_tree

pytestmark = pytest.mark.usefixtures("studio_assets")


def _write_project(root: Path) -> None:
    (root / "archkeel.toml").write_text(
        '[scan]\nlanguage = "python"\nroots = ["src"]\nnamespace = "demo"\n',
        encoding="utf-8",
    )
    (root / "src").mkdir()
    for rel in ("", "core", "core/engine", "core/store", "web"):
        (root / "src" / rel).mkdir(parents=True, exist_ok=True)
        (root / "src" / rel / "__init__.py").write_text("", encoding="utf-8")
    (root / "src" / "core" / "engine" / "run.py").write_text(
        "def execute(req: str) -> str:\n    return req\n", encoding="utf-8"
    )
    (root / "src" / "core" / "store" / "repo.py").write_text(
        "def save(item: str) -> None:\n    pass\n", encoding="utf-8"
    )
    (root / "src" / "web" / "app.py").write_text(
        "def render() -> str:\n    return 'ok'\n", encoding="utf-8"
    )
    (root / ".archkeel.json").write_text(
        json.dumps(
            {
                "schema": "archkeel-contract-6",
                "id": "demo-app",
                "responsibilities": ["Own the demo system."],
            }
        ),
        encoding="utf-8",
    )
    (root / "src" / "core" / ".archkeel.json").write_text(
        json.dumps(
            {
                "schema": "archkeel-contract-6",
                "id": "core",
                "responsibilities": ["Core domain services."],
            }
        ),
        encoding="utf-8",
    )
    (root / "src" / "core" / "engine" / ".archkeel.json").write_text(
        json.dumps(
            {
                "schema": "archkeel-contract-6",
                "id": "engine",
                "responsibilities": ["Execute requests."],
                "provides": [
                    {
                        "id": "jobs",
                        "operations": [
                            {
                                "name": "submit",
                                "binding": "demo.core.engine.run:execute",
                                "signature": {
                                    "parameters": [{"name": "token", "type": "JobToken"}],
                                    "returns": "JobResult",
                                },
                                "errors": ["JobStatus"],
                            }
                        ],
                    }
                ],
                "types": [
                    {"kind": "opaque", "name": "JobToken"},
                    {
                        "kind": "record",
                        "name": "JobResult",
                        "fields": [{"name": "id", "type": "text"}],
                    },
                    {
                        "kind": "enumeration",
                        "name": "JobStatus",
                        "values": ["Queued", "Failed"],
                    },
                ],
            }
        ),
        encoding="utf-8",
    )
    (root / "src" / "core" / "store" / ".archkeel.json").write_text(
        json.dumps(
            {
                "schema": "archkeel-contract-6",
                "id": "store",
                "responsibilities": ["Persist records."],
            }
        ),
        encoding="utf-8",
    )
    (root / "src" / "web" / ".archkeel.json").write_text(
        json.dumps(
            {
                "schema": "archkeel-contract-6",
                "id": "web",
                "responsibilities": ["Serve UI."],
                "requires": [
                    {
                        "component": "engine",
                        "rationale": "Submit jobs.",
                        "through": ["jobs.submit"],
                    }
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
    assert proc.stdout is not None
    lines: Queue[str] = Queue()
    Thread(target=lambda: lines.put(proc.stdout.readline()), daemon=True).start()
    info = json.loads(lines.get(timeout=60))
    assert "url" in info, info
    return proc, str(info["url"]).rstrip("/")


def _wait_design_nodes(page: Browser, count: int = 1) -> None:
    page.wait(
        f"document.querySelectorAll('.ak-uml-stage .react-flow__node').length >= {count}",
        timeout=30,
    )
    page.evaluate("new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))")


def _drag_mouse(page: Browser, x1: float, y1: float, x2: float, y2: float) -> None:
    page.send("Input.dispatchMouseEvent", type="mouseMoved", x=x1, y=y1)
    page.send(
        "Input.dispatchMouseEvent", type="mousePressed", x=x1, y=y1, button="left", clickCount=1
    )
    for step in range(1, 7):
        t = step / 6
        page.send(
            "Input.dispatchMouseEvent",
            type="mouseMoved",
            x=x1 + (x2 - x1) * t,
            y=y1 + (y2 - y1) * t,
            button="left",
        )
    page.send(
        "Input.dispatchMouseEvent", type="mouseReleased", x=x2, y=y2, button="left", clickCount=1
    )
    page.evaluate("new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))")


def _snapshot_chrome(page: Browser) -> dict[str, object]:
    return page.evaluate(
        """(() => {
          const pick = sel => {
            const r = document.querySelector(sel).getBoundingClientRect();
            return [Math.round(r.x), Math.round(r.y), Math.round(r.width), Math.round(r.height)];
          };
          return {
            header: pick('.studio-top'),
            sub: pick('.studio-sub'),
            tree: pick('#architecture-tree'),
            inspector: pick('#selection-details'),
            tools: pick('.studio-tools'),
            viewport: document.querySelector('.react-flow__viewport').style.transform,
          };
        })()"""
    )


def test_studio_ux_01_to_05_in_chrome(tmp_path: Path, release_core: Path) -> None:
    root = tmp_path / "project"
    root.mkdir()
    _write_project(root)
    commit_tree(root)
    proc, url = _start_studio(root, tmp_path / "cache")
    try:
        with browser(tmp_path / "chrome", width=1440, height=900) as page:
            page.send("Page.navigate", url=url)
            page.wait(READY, timeout=30)

            # Switch to Design mode and inspect System view.
            page.evaluate("document.getElementById('mode-design').click()")
            _wait_design_nodes(page, 2)
            live_state = page.evaluate(
                "document.getElementById('studio-live-refresh')?.dataset.liveState"
            )
            assert live_state == "live"

            # UX-04: Pan transforms React Flow viewport without moving chrome.
            viewport = (
                "document.querySelector('.ak-uml-stage .react-flow__viewport').style.transform"
            )
            page.wait(f"{viewport} !== 'translate(0px, 0px) scale(1)'", timeout=10)
            chrome_before = _snapshot_chrome(page)
            page.evaluate("document.querySelector('[aria-label=Pan]').click()")
            pane = page.evaluate("""(() => {
                const pane = document.querySelector('.ak-uml-stage .react-flow__pane');
                const r = pane.getBoundingClientRect();
                for (let y = r.top + 35; y < r.bottom - 65; y += 23) {
                    for (let x = r.left + 35; x < r.right - 105; x += 23) {
                        if (document.elementFromPoint(x, y) === pane) return { x, y };
                    }
                }
                return null;
            })()""")
            assert pane is not None
            _drag_mouse(page, pane["x"], pane["y"], pane["x"] + 90, pane["y"] + 50)
            chrome_after = _snapshot_chrome(page)
            assert chrome_after["viewport"] != chrome_before["viewport"]
            for part in ("header", "sub", "tree", "inspector", "tools"):
                assert chrome_after[part] == chrome_before[part], (
                    part,
                    chrome_before[part],
                    chrome_after[part],
                )
            page.evaluate("document.querySelector('[aria-label=\"Select\"]').click()")

            page.evaluate("document.getElementById('uml-fit-view').click()")
            page.wait(f"{viewport} === {json.dumps(chrome_before['viewport'])}", timeout=10)

            # UX-03: Drag component card in System view & verify `.archkeel.layout.json`.
            card_sel = '[data-id="component-card:component:web"]'
            card_box = page.evaluate(
                f"""(() => {{
                  const n = document.querySelector({json.dumps(card_sel)});
                  const r = n.getBoundingClientRect();
                  return {{
                    x: r.x + r.width / 2,
                    y: r.y + r.height / 2,
                    transform: n.style.transform,
                  }};
                }})()"""
            )
            _drag_mouse(page, card_box["x"], card_box["y"], card_box["x"] + 80, card_box["y"] + 45)
            dragged_transform = page.evaluate(
                f"document.querySelector({json.dumps(card_sel)}).style.transform"
            )
            assert dragged_transform != card_box["transform"]
            layout_file = root / ".archkeel.layout.json"
            deadline = time.monotonic() + 5
            while not layout_file.is_file() and time.monotonic() < deadline:
                time.sleep(0.1)
            assert layout_file.is_file() and "web" in layout_file.read_text(encoding="utf-8")

            # Drill down into `core` (Components view) and test UX-05 type kind explanations.
            page.evaluate(
                "document.querySelector('[data-component-id=\"component:core\"]').click()"
            )
            page.evaluate(
                "document.querySelector("
                "'[aria-label=\"UML diagrams\"] button:nth-of-type(2)').click()"
            )
            _wait_design_nodes(page, 2)
            # The view before this one can also show two nodes, so wait for the card itself.
            page.wait(
                "document.querySelector('[data-id=\"component-card:component:engine\"]') !== null"
            )
            page.evaluate(
                "document.querySelector('[data-id=\"component-card:component:engine\"]').click()"
            )
            page.wait(
                "document.querySelector('#selection-details').textContent"
                ".includes('Provided interfaces')",
                timeout=10,
            )
            # Click `jobs` interface in Inspector to inspect Opaque / Record / Enumeration help.
            page.evaluate(
                "[...document.querySelectorAll('#selection-details button')]"
                ".find(b => b.textContent.trim() === 'jobs').click()"
            )
            page.wait(
                "document.querySelector('#selection-details').innerText.includes('JobToken')",
                timeout=10,
            )
            inspector_text = page.evaluate("document.querySelector('#selection-details').innerText")
            assert "Opaque" in inspector_text
            assert "hidden across component boundaries" in inspector_text
            assert "Record" in inspector_text
            assert "named fields are part of the public boundary" in inspector_text
            assert "Enumeration" in inspector_text
            assert "Closed finite set of named variants" in inspector_text
            assert page.evaluate("document.querySelectorAll('.di-kind-tooltip').length") == 3

            page.evaluate("document.getElementById('studio-tab-edit').click()")
            page.wait("document.getElementById('ce-type-kind-help') !== null", timeout=10)
            assert "hidden across component boundaries" in page.evaluate(
                "document.getElementById('ce-type-kind-help').textContent"
            )
            page.evaluate("document.getElementById('studio-tab-inspector').click()")

            # UX-02 + UX-01: Live refresh adds `worker` without losing context/viewport.
            vp_sel = ".react-flow__viewport"
            vp_before = page.evaluate(f"document.querySelector('{vp_sel}').style.transform")
            rev = read_tree(root, release_core)["revision"]
            res = apply_edit(
                root,
                release_core,
                rev,
                {
                    "op": "add_component",
                    "directory": "src/core/worker",
                    "id": "worker",
                    "responsibilities": ["Background jobs."],
                },
            )
            assert res.applied
            rev_plan = res.revision
            assert apply_edit(
                root,
                release_core,
                rev_plan,
                {"op": "set_lifecycle", "component": "worker", "lifecycle": "planned"},
            ).applied
            rev_iface = read_tree(root, release_core)["revision"]
            assert apply_edit(
                root,
                release_core,
                rev_iface,
                {
                    "op": "add_interface",
                    "component": "worker",
                    "id": "worker_jobs",
                    "operation": {"name": "enqueue"},
                },
            ).applied
            worker_sel = '[data-id="component-card:component:worker"]'
            page.wait(f"document.querySelector({json.dumps(worker_sel)}) !== null", timeout=10)
            assert page.evaluate(f"document.querySelector('{vp_sel}').style.transform") == vp_before
            assert "core" in page.evaluate("document.getElementById('scope-breadcrumbs').innerText")

            assert page.evaluate(f"document.querySelector('{worker_sel}.ak-change-added') !== null")
            assert "External change" in page.evaluate(
                "document.getElementById('design-activity').innerText"
            )

            page.evaluate(f"document.querySelector({json.dumps(worker_sel)}).click()")
            page.wait(
                "document.querySelector('#selection-details').innerText.includes('worker_jobs')",
                timeout=10,
            )
            page.evaluate(
                "[...document.querySelectorAll('#selection-details button')]"
                ".find(b => b.textContent.trim() === 'worker_jobs').click()"
            )
            page.wait(
                "document.querySelector('#selection-details h2')?.textContent === 'worker_jobs'",
                timeout=10,
            )
            page.send("Page.reload")
            page.wait(f"document.querySelector({json.dumps(worker_sel)}) !== null", timeout=30)
            page.wait(
                "document.querySelector('#selection-details h2')?.textContent === 'worker_jobs'",
                timeout=10,
            )
            assert page.evaluate("document.getElementById('studio-reconcile-notice')") is None

            # UX-01: Remove planned `worker` contract externally -> parent fallback + notice!
            (root / "src" / "core" / "worker" / ".archkeel.json").unlink()
            page.wait("document.getElementById('studio-reconcile-notice') !== null", timeout=10)
            notice = page.evaluate("document.getElementById('studio-reconcile-notice').innerText")
            assert "core" in notice
            assert (
                page.evaluate("document.querySelector('#selection-details h2')?.textContent")
                == "core"
            )

            # UX-02: Unsaved local edit pauses auto-apply and shows banner on external edit.
            page.evaluate("document.getElementById('studio-tab-edit').click()")
            page.wait("document.getElementById('ce-component') !== null", timeout=10)
            page.evaluate(
                """(() => {
                  const sel = document.getElementById('ce-component');
                  sel.value = 'core';
                  sel.dispatchEvent(new Event('change', { bubbles: true }));
                  const inp = document.getElementById('ce-resp-text');
                  const desc = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value');
                  desc.set.call(inp, 'Local unsaved.');
                  inp.dispatchEvent(new Event('input', { bubbles: true }));
                  document.getElementById('ce-resp-add').click();
                })()"""
            )
            page.wait(
                "document.getElementById('studio-live-refresh')"
                ".dataset.liveState === 'paused_dirty'",
                timeout=10,
            )
            rev2 = read_tree(root, release_core)["revision"]
            assert apply_edit(
                root,
                release_core,
                rev2,
                {"op": "add_responsibility", "component": "core", "text": "External while dirty."},
            ).applied
            page.wait("document.getElementById('studio-revision-banner') !== null", timeout=10)
            assert page.evaluate("document.getElementById('ce-pending').innerText").startswith(
                "1 pending"
            )

            # Discard draft, toggle Live Refresh OFF -> external edit waits -> toggle ON -> applies!
            page.evaluate("document.getElementById('studio-tab-changes').click()")
            page.evaluate("document.getElementById('changes-discard').click()")
            page.wait("document.getElementById('studio-revision-banner') === null", timeout=10)
            page.evaluate("document.getElementById('studio-live-refresh').click()")
            live_off = page.evaluate(
                "document.getElementById('studio-live-refresh').dataset.liveState"
            )
            assert live_off == "paused_off"
            rev3 = read_tree(root, release_core)["revision"]
            assert apply_edit(
                root,
                release_core,
                rev3,
                {"op": "add_responsibility", "component": "core", "text": "Waited while paused."},
            ).applied
            page.evaluate("document.getElementById('studio-tab-inspector').click()")
            time.sleep(3.5)
            details = page.evaluate("document.querySelector('#selection-details').innerText")
            assert "Waited while paused." not in details
            page.evaluate("document.getElementById('studio-live-refresh').click()")
            page.wait(
                "document.querySelector('#selection-details').innerText"
                ".includes('Waited while paused.')",
                timeout=10,
            )

            # UX-01: Source rescan keeps Design mode, Components view, `core`, and viewport!
            vp_before_rescan = page.evaluate(f"document.querySelector('{vp_sel}').style.transform")
            page.wait("document.getElementById('studio-rescan-source') !== null", timeout=10)
            page.evaluate("document.getElementById('studio-rescan-source').click()")
            page.wait("document.getElementById('studio-rescan-source') === null", timeout=30)
            assert page.evaluate("document.getElementById('mode-design').ariaPressed") == "true"
            assert "core" in page.evaluate("document.getElementById('scope-breadcrumbs').innerText")
            vp_after_rescan = page.evaluate(f"document.querySelector('{vp_sel}').style.transform")
            assert vp_after_rescan == vp_before_rescan

            # UX-01: Hard reload preserves mode, view, component, and System dragged layout!
            page.send("Page.reload")
            _wait_design_nodes(page, 2)
            assert page.evaluate("document.getElementById('mode-design').ariaPressed") == "true"
            assert "core" in page.evaluate("document.getElementById('scope-breadcrumbs').innerText")
            page.evaluate(
                "document.querySelector("
                "'[aria-label=\"UML diagrams\"] button:nth-of-type(1)').click()"
            )
            _wait_design_nodes(page, 2)
            reloaded_transform = page.evaluate(
                f"document.querySelector({json.dumps(card_sel)}).style.transform"
            )
            assert reloaded_transform == dragged_transform

            # UX-03 + race regression: external contract edit + rapid Auto Arrange -> Rescan source.
            rev4 = read_tree(root, release_core)["revision"]
            assert apply_edit(
                root,
                release_core,
                rev4,
                {"op": "add_responsibility", "component": "core", "text": "Rapid rescan check."},
            ).applied
            page.wait("document.getElementById('studio-rescan-source') !== null", timeout=10)
            page.evaluate(
                "document.getElementById('uml-auto-arrange').click();"
                "document.getElementById('studio-rescan-source').click();"
            )
            page.wait("document.getElementById('studio-rescan-source') === null", timeout=30)
            assert page.evaluate("document.getElementById('mode-design').ariaPressed") == "true"
            assert "web" not in layout_file.read_text(encoding="utf-8")
    finally:
        proc.terminate()
        proc.wait(timeout=10)
