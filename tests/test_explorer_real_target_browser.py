"""Check real Target records in Design and the retained diagram renderer."""

import json
import os
import shutil
import subprocess
import sys
from pathlib import Path
from queue import Queue
from threading import Thread

import pytest
from explorer_support import BrowserError, browser
from studio_dataset import READY, show_measured_fixture

pytestmark = pytest.mark.usefixtures("studio_assets")


@pytest.mark.parametrize("name", ["target-shop", "target-empty"])
def test_real_target_in_chrome(tmp_path: Path, release_core: Path, name: str) -> None:
    root = Path(__file__).resolve().parents[1]
    project = Path(shutil.copytree(root / "fixtures" / name, tmp_path / name))
    process = subprocess.Popen(
        [
            sys.executable,
            "-m",
            "archkeel.cli",
            "studio",
            "--target",
            "--root",
            str(project),
            "--no-open",
            "--json",
        ],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        env=os.environ | {"XDG_CACHE_HOME": str(tmp_path / "cache")},
    )
    try:
        assert process.stdout is not None
        lines: Queue[str] = Queue()
        Thread(target=lambda: lines.put(process.stdout.readline()), daemon=True).start()
        result = json.loads(lines.get(timeout=30))
        assert result["outcome"] == "completed", result
        with browser(tmp_path / "chrome") as page:
            page.send("Page.navigate", url=result["url"])
            page.wait(READY, timeout=10)
            assert page.evaluate("document.getElementById('mode-design').ariaPressed") == "true"
            assert page.evaluate("document.getElementById('mode-explore').disabled")
            footer = page.evaluate("document.querySelector('.studio-footer').innerText")
            assert "No verification" in footer
            assert not page.evaluate("document.querySelector('.studio-whiteboard .ak-wb')")
            page.wait("!document.querySelector('.studio-export').disabled")
            show_measured_fixture(page)
            page.send("Page.reload")
            page.wait(READY, timeout=10)
            page.wait("!!document.querySelector('.ak-wb-card')", timeout=10)
            page.evaluate(
                "document.querySelector('.react-flow__node-card')"
                ".dispatchEvent(new MouseEvent('dblclick', {bubbles:true}))"
            )
            page.wait("document.querySelectorAll('.ak-wb-card').length >= 2")
            text = page.evaluate("document.body.innerText")
            assert "Verification · snapshot " in text
            assert "PASS" not in text and "FAIL" not in text
            if name == "target-shop":
                page.facet("declared")
                assert all(item in text for item in ("cli", "render", "store", "model"))
                page.wait("document.querySelectorAll('.react-flow__edge').length > 0", timeout=10)
                edges = page.evaluate(
                    """[...document.querySelectorAll('.react-flow__edge')].map(e =>
                    [e.dataset.id, e.getAttribute('aria-label')])"""
                )
                scene = page.evaluate(
                    "fetch('/api/v1/map?parent=component%3Aapp&view=contents&limit=200')"
                    ".then(r => r.json())"
                )
                published = {edge["id"]: edge for edge in scene["edges"]}
                for edge_id, label in edges:
                    edge = published[edge_id]
                    assert edge["drawn"] and edge["kind"] == "requires"
                    assert label.startswith("Permitted dependency")
                    for endpoint in ("source_name", "target_name"):
                        if edge.get(endpoint):
                            assert edge[endpoint] in label
                assert page.evaluate(
                    "[...document.querySelectorAll('.react-flow__edge-path')]"
                    ".every(e => getComputedStyle(e).strokeDasharray !== 'none')"
                )
                assert page.evaluate("document.querySelectorAll('marker .arrow').length > 0")
                assert page.evaluate(
                    "document.querySelectorAll('marker .arrowclosed').length === 0"
                )
                page.evaluate(
                    "document.querySelector('[data-id=\"component:store\"] button').focus()"
                )
                assert "1 public" in page.evaluate(
                    "document.querySelector('[data-id=\"component:store\"]').innerText"
                )
                page.select_map_card(
                    "document.querySelector('[data-id=\"component:store\"] button')"
                )
                surface = (
                    "[...document.querySelectorAll('.inspector summary')]"
                    ".find(s => s.textContent === 'Declared public surface (1)')"
                )
                page.wait(f"!!{surface}")
                page.evaluate(f"{surface}.click()")
                page.wait(
                    "document.querySelector('#selection-details').innerText"
                    ".includes('shop.store:save')"
                )
                store = page.evaluate("document.querySelector('#selection-details').innerText")
                assert "Declared public surface" in store and "○" not in store
                page.evaluate(
                    "new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))"
                )
                before = page.evaluate(
                    """(() => { const n = document.querySelector('.react-flow__node-card');
                    const r = n.getBoundingClientRect(); return {id: n.dataset.id,
                    transform: n.style.transform,
                    x: r.x + r.width / 2, y: r.y + r.height / 2}; })()"""
                )
                page.send(
                    "Input.dispatchMouseEvent", type="mouseMoved", x=before["x"], y=before["y"]
                )
                page.send(
                    "Input.dispatchMouseEvent",
                    type="mousePressed",
                    x=before["x"],
                    y=before["y"],
                    button="left",
                    buttons=1,
                    clickCount=1,
                )
                page.send(
                    "Input.dispatchMouseEvent",
                    type="mouseMoved",
                    x=before["x"] + 20,
                    y=before["y"] + 15,
                    button="left",
                    buttons=1,
                )
                page.send(
                    "Input.dispatchMouseEvent",
                    type="mouseMoved",
                    x=before["x"] + 45,
                    y=before["y"] + 35,
                    button="left",
                    buttons=1,
                )
                page.send(
                    "Input.dispatchMouseEvent",
                    type="mouseReleased",
                    x=before["x"] + 45,
                    y=before["y"] + 35,
                    button="left",
                    buttons=0,
                    clickCount=1,
                )
                try:
                    page.wait(
                        f"document.querySelector('[data-id=\"{before['id']}\"]').style.transform"
                        f" !== {json.dumps(before['transform'])}",
                        timeout=5,
                    )
                except BrowserError as error:
                    held = page.evaluate(
                        f"document.querySelector('[data-id=\"{before['id']}\"]').style.transform"
                    )
                    raise AssertionError(
                        f"{before['id']} did not move: still {held} (before {before['transform']})"
                    ) from error
                # MapDiagram saves a child node's position relative to its parent layer group;
                # ELK may move an unmoved parent layer when edges disappear in `structure` facet.
                rel_expr = (
                    "(() => {"
                    " const parse = s => {"
                    "   const m = /translate\\(([^p]+)px,\\s*([^p]+)px\\)/.exec(s || '');"
                    "   return m ? [parseFloat(m[1]), parseFloat(m[2])] : null; };"
                    f" const n = document.querySelector('[data-id={json.dumps(before['id'])}]');"
                    " if (!n) return null;"
                    " const p = parse(n.style.transform); if (!p) return null;"
                    ' const g = [...document.querySelectorAll(".react-flow__node")]'
                    '.find(el => el.dataset.id === \'["layer","component:app","Core"]\');'
                    " const gp = g ? parse(g.style.transform) : null;"
                    " const rx = gp ? +(p[0] - gp[0]).toFixed(4) : +p[0].toFixed(4);"
                    " const ry = gp ? +(p[1] - gp[1]).toFixed(4) : +p[1].toFixed(4);"
                    " return `${rx},${ry}`;"
                    "})()"
                )
                moved = page.evaluate(rel_expr)
                page.facet("structure")
                try:
                    page.wait(
                        f"{rel_expr} === {json.dumps(moved)}",
                        # A state wait: the layout runs again after the change; a host may be slow.
                        timeout=30,
                    )
                except BrowserError as error:
                    held = page.evaluate(
                        "[...document.querySelectorAll('.react-flow__node')]"
                        ".map(n => [n.dataset.id, n.style.transform])"
                    )
                    raise AssertionError(
                        f"{before['id']} should keep relative {moved} after the facet change;"
                        f" before the drag it was {before['transform']}; the nodes now are {held}"
                    ) from error
                page.facet("declared")
                page.wait("document.querySelectorAll('.react-flow__edge').length > 0", timeout=5)
            else:
                assert "planned" in text.lower()
            page.screenshot(root / "test-artifacts" / f"react-{name}.png")
    finally:
        if process.poll() is None:
            process.terminate()
        process.communicate(timeout=10)
