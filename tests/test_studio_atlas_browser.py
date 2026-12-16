# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Exercise the Atlas views against the Studio HTTP server."""

import os
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import pytest
from explorer_support import chrome
from studio_dataset import publish, topology
from test_explorer_atlas import atlas_snapshot
from test_studio_token_contrast import TEXT_COLORS, _ratio

from archkeel.explorer.http.server import _Browse, _ExplorerServer
from archkeel.explorer.query.dispatch import query

playwright = pytest.importorskip("playwright.sync_api")


@pytest.mark.usefixtures("studio_assets")
def test_studio_atlas(tmp_path: Path) -> None:
    snapshot = atlas_snapshot(tmp_path, 12)
    with _ExplorerServer(snapshot, tmp_path, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            with playwright.sync_playwright() as driver:
                browser = driver.chromium.launch(executable_path=chrome())
                context = browser.new_context(
                    viewport={"width": 1440, "height": 900}, color_scheme="dark"
                )
                page = context.new_page()
                page.set_default_timeout(5000)
                requests = []
                errors: list[str] = []
                page.on("pageerror", lambda error: errors.append(str(error)))
                page.on(
                    "console", lambda msg: errors.append(msg.text) if msg.type == "error" else None
                )
                page.on("request", lambda r: requests.append(r.url))
                url = f"http://127.0.0.1:{server.server_port}/"
                # A slow map reply is still open when the tree arrives. That must not restart it.
                page.route(
                    "**/api/v1/map*", lambda route: (page.wait_for_timeout(400), route.continue_())
                )
                page.goto(url)
                toggle = page.get_by_role("button", name="Switch to light theme")
                toggle.wait_for()
                page.locator("[data-component-card]").first.wait_for()
                assert sum("/api/v1/map" in url for url in requests) == 1
                page.unroute("**/api/v1/map*")
                assert toggle.locator("svg circle").count() == 1
                toggle.press("Space")
                moon = page.get_by_role("button", name="Switch to dark theme")
                assert moon.evaluate("b => getComputedStyle(b).outlineStyle") != "none"
                other = context.new_page()
                other.goto(url)
                other.get_by_role("button", name="Switch to dark theme").wait_for()
                other.route("**/api/v1/overview*", lambda route: route.fulfill(json={}), times=1)
                other.reload()
                other.get_by_role("alert").wait_for(timeout=5000)
                assert other.locator("main").get_attribute("data-theme") == "light"
                other.get_by_role("button", name="Retry").click()
                other.get_by_role("button", name="Switch to dark theme").wait_for()
                other.close()
                moon.press("Enter")
                page.locator("#studio-more summary").click()
                identifier = page.locator(".studio-more-items span").first
                assert identifier.inner_text().startswith("Snapshot: ")
                identifier.click(click_count=3)
                assert identifier.is_visible()
                assert identifier.inner_text() in page.evaluate("window.getSelection().toString()")
                page.locator(".studio-brand").click()
                assert not identifier.is_visible()
                page.locator("#studio-more summary").click()
                assert page.locator("#studio-more #theme").count() == 0
                page.keyboard.press("Escape")
                assert not page.locator(".studio-more-items").is_visible()
                page.get_by_role("button", name="Atlas", exact=True).click()
                panel = page.get_by_label("Atlas inspector", exact=True)
                for theme in ("dark", "light"):
                    if theme == "light":
                        toggle.click()
                    assert page.locator(".studio-shell").get_attribute("data-theme") == theme
                    page.locator("#studio-more summary").hover()
                    for selector in (".studio-brand span", "#studio-more summary"):
                        colors = page.locator(selector).evaluate(TEXT_COLORS)
                        assert _ratio(*colors) >= 4.5
                    snapshot_id = page.locator(".atlas nav small")
                    assert snapshot_id.evaluate("s => s.scrollWidth <= s.clientWidth")
                    assert snapshot_id.get_attribute("title") == snapshot.stem
                    for mode in ("Currents", "Skyline", "Fingerprint"):
                        page.get_by_role("button", name=mode, exact=True).click()
                        if mode == "Skyline" and theme == "dark":
                            page.locator(".atlas canvas").wait_for()
                            page.locator(".atlas-stage").get_by_text("Overview", exact=True).click()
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
                                assert chart.locator("text").count() > 0
                                assert chart.locator("circle > title").count() == 144
                                chart.locator("circle:has(title)").first.click()
                                selected = chart.locator('circle[aria-current="true"]')
                                path = panel.locator("code").inner_text()
                                assert selected.get_attribute("aria-label") == path
                                color = page.get_by_label("Color by", exact=True)
                                color.select_option(label="Physical lines")
                                assert selected.get_attribute("aria-label") == path
                                limit = page.get_by_role("spinbutton", name="Color limit")
                                limit.fill("83")
                                limit.press("Enter")
                                at_limit = chart.get_by_label("src/m1.py", exact=True)
                                above = chart.get_by_label("src/m2.py", exact=True)
                                assert at_limit.get_attribute("fill") != above.get_attribute("fill")
                                limit.fill("")
                                limit.press("Enter")
                                playwright.expect(limit).to_have_value("500")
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
                    pixels = canvas.evaluate("c => c.toDataURL()")
                    page.locator("#theme").click()
                    page.wait_for_function(
                        "before => document.querySelector('.atlas canvas').toDataURL() !== before",
                        arg=pixels,
                    )
                    page.locator("#theme").click()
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
                page.get_by_text("Inspect in Explore →").click()
                page.locator("#selection-details").get_by_text("m1", exact=True).first.wait_for()
                assert any("/api/v1/search?" in url and "id=" in url for url in requests)
                reply = query(snapshot, tmp_path, "atlas", {})
                name = "interfaces-python-extension"
                reply["components"][0]["label"] = name
                page.route("**/api/v1/atlas*", lambda route: route.fulfill(json=reply), times=1)
                page.get_by_role("button", name="Atlas", exact=True).click()
                label = page.locator(".atlas svg text").filter(has_text=name)
                assert label.evaluate("""e => {
                    const box = e.getBoundingClientRect();
                    const svg = e.ownerSVGElement.getBoundingClientRect();
                    return box.left >= svg.left && box.right <= svg.right;
                }""")
                page.get_by_text("← Back to Explore").click()
                for invalid in (
                    {"snapshot": "other"},
                    {"modules": [{"id": "broken"}]},
                    {"module_imports": [{"source": "missing", "target": "other", "count": 1}]},
                ):
                    page.route(
                        "**/api/v1/atlas*",
                        lambda route, *, body=reply | invalid: route.fulfill(json=body),
                        times=1,
                    )
                    page.get_by_role("button", name="Atlas", exact=True).click()
                    page.get_by_text("Cannot read this snapshot. Refresh Studio.").wait_for()
                    assert page.locator(".atlas svg").count() == 0
                    page.get_by_text("← Back to Explore").click()
                page.set_viewport_size({"width": 1280, "height": 800})
                page.get_by_role("button", name="Design", exact=True).click()
                page.locator("#studio-check-revision").wait_for()
                assert page.locator("#theme").evaluate("""button => {
                    const icon = button.getBoundingClientRect();
                    const more = document.querySelector('#studio-more summary')
                        .getBoundingClientRect();
                    return icon.right < more.left && more.right <= innerWidth &&
                        icon.top < more.bottom && more.top < icon.bottom;
                }""")
                browser.close()
        finally:
            server.shutdown()
            running.result(timeout=5)


@pytest.mark.usefixtures("studio_assets")
def test_discovery_wheel_and_module_focus_share_selection(tmp_path: Path) -> None:
    data = topology([], 0, part=False)
    data["observed_only"] = True
    data["explorer"] = [
        {
            "language": "python",
            "files": [
                {"module": "reader", "path": "io/read.py"},
                {"module": "writer", "path": "io/write.py"},
                {"module": "main", "path": "main.py"},
                {"module": "alone", "path": "alone.py"},
            ],
            "imports": [
                {
                    "id": f"i{i}",
                    "source_module": source,
                    "target_module": target,
                    "resolution": "local",
                    "evidence_ids": [],
                }
                for i, (source, target) in enumerate(
                    [
                        ("reader", "writer"),
                        ("reader", "writer"),
                        ("writer", "main"),
                        ("main", "writer"),
                    ]
                )
            ],
        }
    ]
    snapshot = publish(tmp_path, data, verified=False)
    overview = query(snapshot, tmp_path, "map", {"view": "hierarchy"})
    ids = {card["path"]: card["id"] for card in overview["items"]}
    with _ExplorerServer(snapshot, tmp_path, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            with playwright.sync_playwright() as driver:
                browser = driver.chromium.launch(executable_path=chrome())
                page = browser.new_page()
                page.set_default_timeout(5000)
                page.goto(f"http://127.0.0.1:{server.server_port}/")
                page.get_by_role("button", name="Atlas", exact=True).click()
                panel = page.get_by_label("Atlas inspector", exact=True)
                wheel = page.locator('svg[aria-label="Import Currents"]')
                wheel.get_by_label("alone.py", exact=True).click()
                assert "No recorded routes" in panel.inner_text()
                wheel.get_by_label("io", exact=True).click()
                toggle = page.get_by_role("button", name="Wheel", exact=True)
                assert toggle.get_attribute("aria-pressed") == "true"
                assert "Internal · 2 import records" in panel.inner_text()
                assert "Access records" not in panel.inner_text()
                assert "Part unavailable" not in page.locator(".atlas").inner_text()
                panel.get_by_role("button", name="io/write.py").click()
                links = page.locator('svg[aria-label="Local module imports"]')
                links.get_by_label("io/read.py · 2 import records").wait_for()
                assert panel.locator("code").inner_text() == "io/write.py"
                panel.get_by_text("Explore dependencies in 3D").click()
                assert "Recorded local modules: 2 in · 1 out" in panel.inner_text()
                assert "Imports both ways · 1" in panel.inner_text()
                panel.get_by_role("button", name="↔ main.py").click()
                assert panel.locator("code").inner_text() == "main.py"
                panel.get_by_role("button", name="↔ io/write.py").click()
                height = page.get_by_label("Height", exact=True)
                assert height.locator("option", has_text="Physical lines").is_disabled()
                height.select_option(label="Local consumers")
                page.get_by_role("button", name="Skyline", exact=True).click()
                page.get_by_text("3D district", exact=True).click()
                assert page.locator(".atlas canvas").is_visible()
                assert height.input_value() == "Local consumers"
                reader = panel.get_by_role("button", name="io/read.py", exact=False)
                assert reader.locator("b").inner_text() == "0"
                height.select_option(label="Local dependencies")
                assert reader.locator("b").inner_text() == "1"
                assert panel.locator("code").inner_text() == "io/write.py"
                page.get_by_role("button", name="Currents", exact=True).click()
                toggle.click()
                assert panel.get_by_label("Module group").input_value() == ids["io"]
                for mode in ("Fingerprint", "Skyline", "Strata"):
                    page.get_by_role("button", name=mode, exact=True).click()
                    assert panel.get_by_label("Module group").input_value() == ids["io"]
                    assert panel.locator("code").inner_text() == "io/write.py"
                inbound = panel.locator("section").filter(has_text="Inbound · 2")
                inbound.get_by_role("button", name="io/read.py").click()
                assert panel.locator("code").inner_text() == "io/read.py"
                assert inbound.is_visible()
                panel.get_by_text("Center on selected module").click()
                assert panel.get_by_text("Inbound · 0").is_visible()
                page.go_back()
                inbound.wait_for()
                assert panel.locator("code").inner_text() == "io/read.py"
                page.go_back()
                playwright.expect(panel.locator("code")).to_have_text("io/write.py")
                page.go_back()
                page.get_by_text("3D district", exact=True).wait_for()
                assert height.input_value() == "Local dependencies"
                page.evaluate("history.go(3)")
                panel.get_by_text("Inbound · 0").wait_for()
                assert panel.locator("code").inner_text() == "io/read.py"
                panel.locator("section").filter(has_text="Outbound · 1").get_by_role(
                    "button", name="io/write.py"
                ).click()
                panel.get_by_text("Center on selected module").click()
                page.get_by_role("button", name="Currents", exact=True).click()
                page.get_by_role("button", name="Module focus", exact=True).click()
                links.get_by_label("main.py · 1 import record").last.click()
                toggle.click()
                assert panel.get_by_label("Module group").input_value() == ids["main.py"]
                browser.close()
        finally:
            server.shutdown()
            running.result(timeout=5)


@pytest.mark.usefixtures("studio_assets")
def test_hide_last_consumer_keeps_the_center_and_zero_count(tmp_path: Path) -> None:
    data = topology([], 0, part=False)
    data["observed_only"] = True
    data["explorer"] = [
        {
            "language": "python",
            "files": [
                {"module": "a", "path": "tests/a.py"},
                {"module": "b", "path": "app.py"},
                {"module": "c", "path": "aaa.py"},
            ],
            "imports": [
                {
                    "id": "i1",
                    "source_module": "a",
                    "target_module": "b",
                    "resolution": "local",
                    "evidence_ids": [],
                }
            ],
        }
    ]
    snapshot = publish(tmp_path, data, verified=False)
    with _ExplorerServer(snapshot, tmp_path, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            with playwright.sync_playwright() as driver:
                browser = driver.chromium.launch(executable_path=chrome())
                page = browser.new_page()
                page.set_default_timeout(5000)
                page.goto(f"http://127.0.0.1:{server.server_port}/")
                show_tests = page.get_by_label("Show tests", exact=True)
                playwright.expect(show_tests).not_to_be_checked()
                show_tests.check()
                page.get_by_role("button", name="Atlas", exact=True).click()
                page.get_by_role("button", name="Strata", exact=True).click()
                panel = page.get_by_label("Atlas inspector")
                panel.get_by_label("Module group").select_option(label="app.py · 1")
                page.get_by_label("Height", exact=True).select_option(label="Local consumers")
                inbound = panel.locator("section").filter(has_text="Inbound · 1")
                inbound.get_by_role("button").click()
                show_tests.uncheck()
                playwright.expect(panel.locator("code")).to_have_text("app.py")
                assert panel.locator(".atlas-files b").inner_text() == "0"
                page.go_back()
                playwright.expect(panel.locator("code")).to_have_text("tests/a.py")
                playwright.expect(show_tests).to_be_checked()
                browser.close()
        finally:
            server.shutdown()
            running.result()


@pytest.mark.usefixtures("studio_assets")
def test_cancelled_read_does_not_send_a_second_reply(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    snapshot = atlas_snapshot(tmp_path)
    end_headers = _Browse.end_headers
    attempts = []

    def disconnect(handler: _Browse) -> None:
        if handler.path.startswith("/api/v1/overview"):
            attempts.append(handler.path)
            raise BrokenPipeError
        end_headers(handler)

    monkeypatch.setattr(_Browse, "end_headers", disconnect)
    with _ExplorerServer(snapshot, tmp_path, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            with playwright.sync_playwright() as driver:
                api = driver.request.new_context(base_url=f"http://127.0.0.1:{server.server_port}")
                with pytest.raises(playwright.Error, match="socket hang up"):
                    api.get("/api/v1/overview")
                assert attempts == ["/api/v1/overview"]
                assert api.get("/").ok
        finally:
            server.shutdown()
            running.result(timeout=5)
