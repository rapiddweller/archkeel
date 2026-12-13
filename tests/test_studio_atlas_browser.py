# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Exercise the Atlas views against the Studio HTTP server."""

import os
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import pytest
from explorer_support import chrome
from test_explorer_atlas import atlas_snapshot

from archkeel.cli.core_explorer_http import _ExplorerServer
from archkeel.explorer_queries import query

playwright = pytest.importorskip("playwright.sync_api")


@pytest.mark.usefixtures("studio_assets")
def test_studio_atlas(tmp_path: Path) -> None:
    snapshot = atlas_snapshot(tmp_path, 12)
    with _ExplorerServer(snapshot, tmp_path, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            with playwright.sync_playwright() as driver:
                browser = driver.chromium.launch(executable_path=chrome())
                page = browser.new_page(viewport={"width": 1440, "height": 900})
                page.set_default_timeout(5000)
                requests = []
                errors: list[str] = []
                page.on("pageerror", lambda error: errors.append(str(error)))
                page.on(
                    "console", lambda msg: errors.append(msg.text) if msg.type == "error" else None
                )
                page.on("request", lambda r: requests.append(r.url))
                page.goto(f"http://127.0.0.1:{server.server_port}/")
                page.get_by_role("button", name="Atlas", exact=True).click()
                panel = page.get_by_label("Atlas inspector", exact=True)
                for theme in ("dark", "light"):
                    if theme == "light":
                        page.get_by_text("More", exact=True).click()
                        page.get_by_label("Switch to light theme").click()
                    assert page.locator(".studio-shell").get_attribute("data-theme") == theme
                    for mode in ("Currents", "Skyline", "Fingerprint"):
                        page.get_by_role("button", name=mode, exact=True).click()
                        chart = page.locator(".atlas svg")
                        chart.wait_for()
                        if folder := os.getenv("ATLAS_SCREENSHOTS"):
                            page.screenshot(path=Path(folder) / f"{mode.lower()}-{theme}.png")
                        if mode == "Currents":
                            chart.get_by_label("flat-1", exact=True).click()
                            assert panel.locator("h2").inner_text() == "flat-1"
                            page.get_by_text("Isolate", exact=True).click()
                            assert chart.locator("path").count() == 4
                            page.get_by_text("All routes", exact=True).click()
                            assert chart.locator("path").count() == 11
                        else:
                            page.get_by_role("button", name="Gaps", exact=True).click()
                            assert chart.locator('[fill="var(--unknown)"]').count() == 1
                            page.get_by_role("button", name="Windows", exact=True).click()
                            if mode == "Skyline":
                                chart.get_by_label("src/m1.py", exact=True).click()
                                assert panel.locator("code").inner_text() == "src/m1.py"
                                assert "Window lines: 7" in panel.inner_text()
                            else:
                                assert not errors
                                clusters = chart.get_by_role("button")
                                assert chart.locator("circle > title").count() == 144
                                assert clusters.evaluate_all("""
groups => groups.every((group, i) => {
    const circle = group.querySelector('circle');
    const matrix = group.transform.baseVal.consolidate().matrix;
    return groups.slice(0, i).every(other => {
        const otherCircle = other.querySelector('circle');
        const otherMatrix = other.transform.baseVal.consolidate().matrix;
        return Math.hypot(matrix.e - otherMatrix.e, matrix.f - otherMatrix.f) >=
            circle.r.baseVal.value + otherCircle.r.baseVal.value;
    });
})""")
                                assert clusters.evaluate_all("""groups => groups.every(group => {
                                    const rect = group.querySelector('rect');
                                    const pill = rect?.getBoundingClientRect();
                                    if (!pill || group.querySelector('text')?.textContent !==
                                        group.getAttribute('aria-label')) return false;
                                    const dots = group.querySelectorAll('circle');
                                    return [...dots].slice(1).every(dot => {
                                        const box = dot.getBoundingClientRect();
                                        return box.right <= pill.left || box.left >= pill.right ||
                                            box.top >= pill.bottom || box.bottom <= pill.top;
                                    });
                                })""")
                                chart.get_by_label("flat-0", exact=True).click()
                                assert panel.locator("h2").inner_text() == "flat-0"
                                chart.locator("circle").filter(has_text="src/m1.py ·").click()
                                assert panel.locator("code").inner_text() == "src/m1.py"
                                page.get_by_text("Labels", exact=True).click()
                                assert chart.locator("text").count() == 0
                                page.get_by_text("Labels", exact=True).click()
                    page.get_by_role("button", name="Strata", exact=True).click()
                    canvas = page.locator(".atlas canvas")
                    original = canvas.screenshot()
                    if folder:
                        page.screenshot(path=Path(folder) / f"strata-{theme}.png")
                    attention = page.get_by_text("Only what needs attention")
                    attention.click()
                    assert attention.get_attribute("aria-pressed") == "true"
                    assert canvas.screenshot() != original
                    attention.click()
                    box = canvas.bounding_box()
                    x, y = box["x"] + box["width"] / 2, box["y"] + box["height"] / 2
                    page.mouse.move(x, y)
                    page.mouse.down()
                    page.mouse.move(x + 393, y + 40, steps=12)
                    page.mouse.up()
                    rotated = canvas.screenshot()
                    assert rotated != original
                    page.mouse.move(x, y)
                    page.mouse.wheel(0, -120)
                    assert canvas.screenshot() != rotated
                    attention.click()
                    # The fixture has one gap. Pick its roof independent of font and page layout.
                    roof = canvas.evaluate("""c => {
                        const rgb = parseInt(getComputedStyle(c).getPropertyValue('--unknown')
                            .trim().slice(1), 16);
                        const ctx = c.getContext('2d');
                        const pixels = ctx.getImageData(0, 0, c.width, c.height).data;
                        let x = 0, y = 0, n = 0;
                        for (let i = 0; i < pixels.length; i += 4) {
                            if (pixels[i+3] === 255 &&
                                (pixels[i]<<16 | pixels[i+1]<<8 | pixels[i+2]) === rgb) {
                                x += i/4 % c.width;
                                y += Math.floor(i/4/c.width);
                                n++;
                            }
                        }
                        if (n) return {x: x/n/devicePixelRatio, y: y/n/devicePixelRatio};
                    }""")
                    assert roof
                    canvas.click(position=roof)
                    assert panel.locator("code").inner_text() == "src/m2.py", roof
                    assert "1 gap" in panel.inner_text()
                    focused = canvas.screenshot()
                    page.keyboard.down("Shift")
                    page.mouse.move(x, y)
                    page.mouse.down()
                    page.mouse.move(x - 75, y)
                    page.mouse.up()
                    page.keyboard.up("Shift")
                    assert canvas.screenshot() != focused
                    assert panel.locator("code").inner_text() == "src/m2.py"
                    attention.click()
                    panel.get_by_label("Component").select_option("component:flat-1")
                    panel.get_by_role("button", name="src/m1.py").click()
                    page.get_by_text("Reset view").click()
                    assert canvas.screenshot() == original
                    labels = page.get_by_text("Labels", exact=True)
                    labels.click()
                    assert canvas.screenshot() != original
                    labels.click()
                    assert canvas.screenshot() == original
                assert not errors
                assert sum("/api/v1/atlas" in url for url in requests) == 1
                page.get_by_text("← Back to Explore").click()
                reply = query(snapshot, tmp_path, "atlas", {})
                for invalid in ({"snapshot": "other"}, {"modules": [{"id": "broken"}]}):
                    page.route(
                        "**/api/v1/atlas*",
                        lambda route, *, body=reply | invalid: route.fulfill(json=body),
                        times=1,
                    )
                    page.get_by_role("button", name="Atlas", exact=True).click()
                    page.get_by_text("Cannot read this snapshot. Refresh Studio.").wait_for()
                    assert page.locator(".atlas svg").count() == 0
                    page.get_by_text("← Back to Explore").click()
                browser.close()
        finally:
            server.shutdown()
            running.result(timeout=5)
