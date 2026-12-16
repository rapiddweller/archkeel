# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Reproducible real-Chrome visual geometry checks for Studio at desktop viewports."""

from __future__ import annotations

import json
import os
import subprocess
import sys
import time
from pathlib import Path

import pytest
from explorer_support import Browser

ROOT = Path(__file__).parents[1]


def _start_target_studio(root: Path, core: Path) -> tuple[subprocess.Popen[str], str]:
    cmd = [
        sys.executable,
        "-m",
        "archkeel.cli",
        "studio",
        "--root",
        str(root),
        "--target",
        # AD-3925: each worker must own the server it terminates.
        "--port",
        "0",
        "--no-open",
        "--json",
    ]
    proc = subprocess.Popen(
        cmd,
        cwd=str(ROOT),
        env={**os.environ, "ARCHKEEL_CORE_BIN": str(core)},
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    assert proc.stdout is not None
    line = proc.stdout.readline()
    assert line, proc.stderr.read() if proc.stderr else ""
    info = json.loads(line)
    assert "url" in info and not info["reused"], info
    return proc, str(info["url"]).rstrip("/")


def _wait_ready(page: Browser) -> None:
    page.wait(
        "(() => {"
        "  const n = document.getElementById('architecture-notice');"
        "  return !!n && n.dataset.scopeState === 'complete'"
        "    && document.querySelectorAll('.react-flow__node').length > 0;"
        "})()",
        timeout=45,
    )
    page.evaluate("new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))")
    time.sleep(0.3)


def _open_component(page: Browser, component_id: str) -> None:
    label = page.evaluate(
        f"(() => {{"
        f"  const el = [...document.querySelectorAll('[data-component-id]')]"
        f"    .find(e => e.dataset.componentId === {json.dumps(component_id)});"
        f"  if (!el) return false;"
        f"  el.scrollIntoView({{block: 'center'}});"
        f"  el.focus();"
        f"  return el.textContent;"
        f"}})()"
    )
    assert label, f"component not found: {component_id}"
    page.press("Enter")
    # An interface scope adds a final breadcrumb after its component.
    page.wait(
        f"{json.dumps([label, label + ' interface'])}.includes("
        "document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent)",
        timeout=45,
    )
    _wait_ready(page)


def _click_uml_view(page: Browser, label: str) -> None:
    ok = page.evaluate(
        f"(() => {{"
        f"  const group = document.querySelector('[aria-label=\"UML diagrams\"]');"
        f"  if (!group) return false;"
        f"  const btn = [...group.querySelectorAll('button')]"
        f"    .find(el => el.textContent && el.textContent.trim() === {json.dumps(label)});"
        f"  if (!btn || btn.disabled) return false;"
        f"  btn.click();"
        f"  return true;"
        f"}})()"
    )
    assert ok, f"UML view button not found or disabled: {label}"
    _wait_ready(page)


@pytest.mark.parametrize(("width", "height"), [(1280, 800), (1440, 900), (1920, 1080)])
@pytest.mark.usefixtures("studio_assets")
def test_studio_target_geometry_has_no_overflow_clipping_or_banner_obstruction(
    tmp_path: Path, release_core: Path, width: int, height: int
) -> None:
    proc, base_url = _start_target_studio(ROOT, release_core)
    try:
        page = Browser(tmp_path / f"chrome-{width}x{height}", width=width, height=height)
        try:
            page.send("Page.navigate", url=base_url)
            _wait_ready(page)

            # 1. Inspector tabs stay on one readable row (no wrap to a second line).
            tab_tops = page.evaluate(
                "[...document.querySelectorAll('.studio-panel-tabs button')]"
                ".filter(b => b.getBoundingClientRect().width > 0)"
                ".map(b => Math.round(b.getBoundingClientRect().top))"
            )
            assert tab_tops and max(tab_tops) - min(tab_tops) <= 2, f"wrapped tabs: {tab_tops}"

            # 2. Native Components view is legible without extreme zoom-out.
            page.evaluate("document.getElementById('tree-toggle').click()")
            page.wait("document.getElementById('architecture-tree').checkVisibility()")
            _open_component(page, "component:native")
            metrics = page.evaluate(
                "(() => {"
                "  const nodes = [...document.querySelectorAll('.react-flow__node')];"
                "  const rects = nodes.map(n => n.getBoundingClientRect());"
                "  const minH = Math.min(...rects.map(r => r.height));"
                "  const minW = Math.min(...rects.map(r => r.width));"
                "  return {count: nodes.length, minH, minW};"
                "})()"
            )
            assert metrics["count"] >= 15, metrics
            assert metrics["minW"] >= 35 and metrics["minH"] >= 18, metrics

            # 3. Eval & Model Interface views: no operation row overflows its card box,
            #    and the capability banner does not overlap diagram nodes.
            for comp_id in ("component:native-eval", "component:native-model"):
                _open_component(page, comp_id)
                _click_uml_view(page, "Interface")
                check = page.evaluate(
                    "(() => {"
                    "  const overflows = [];"
                    "  const cards = document.querySelectorAll("
                    "    '.ak-uml-classifier, .ak-uml-interface-card, .ak-uml-node'"
                    "  );"
                    "  let classifierWidth = 0;"
                    "  for (const card of cards) {"
                    "    const cr = card.getBoundingClientRect();"
                    "    if (cr.width === 0 || cr.height === 0) continue;"
                    "    if (card.classList.contains('ak-uml-classifier')) {"
                    "      classifierWidth = Math.max(classifierWidth, cr.width);"
                    "    }"
                    "    for (const row of card.querySelectorAll('li, code, .ak-uml-op')) {"
                    "      const rr = row.getBoundingClientRect();"
                    "      if (rr.bottom > cr.bottom + 2 || rr.right > cr.right + 2) {"
                    "        overflows.push({"
                    "          text: row.textContent?.trim(),"
                    "          rowBottom: rr.bottom,"
                    "          cardBottom: cr.bottom,"
                    "        });"
                    "      }"
                    "    }"
                    "  }"
                    "  const banner = document.querySelector("
                    "    '.ak-uml-capability-banner, .studio-hold-banner'"
                    "  );"
                    "  let bannerOverlap = false;"
                    "  if (banner) {"
                    "    const br = banner.getBoundingClientRect();"
                    "    for (const node of document.querySelectorAll('.react-flow__node')) {"
                    "      const nr = node.getBoundingClientRect();"
                    "      const hit = nr.width > 0 && nr.left < br.right && nr.right > br.left"
                    "        && nr.top < br.bottom && nr.bottom > br.top;"
                    "      if (hit) bannerOverlap = true;"
                    "    }"
                    "  }"
                    "  return {overflows, bannerOverlap, classifierWidth};"
                    "})()"
                )
                assert check["overflows"] == [], f"{comp_id} overflow: {check['overflows']}"
                assert not check["bannerOverlap"], f"{comp_id} banner overlapped node"
                if width >= 1440:
                    # Native component cards hold 8-16 public operations after the Model/Eval
                    # cleanup (down from 50), so 220px keeps readability without artificial padding.
                    assert check["classifierWidth"] >= 220, (
                        f"{comp_id} classifier too small at {width}x{height}: {check}"
                    )
        finally:
            page.close()
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait(timeout=5)
