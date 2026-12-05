"""Check the Target diagram in Chrome."""

import json
import os
import shutil
import subprocess
import sys
from pathlib import Path
from queue import Queue
from threading import Thread

import pytest
from explorer_support import browser
from studio_dataset import as_target, open_studio, publish, studio, topology

from archkeel.cli import core_explorer_http


def test_target_keyboard_opens_component(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    snapshot = publish(tmp_path, topology(["Edge", "Core"], 2, part=False))
    monkeypatch.setattr(core_explorer_http, "query", as_target("sha256:12345678"))
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        page.wait("document.querySelectorAll('.flow-component').length === 4")
        page.evaluate("new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))")
        name = page.evaluate(
            """(() => { const node = document.querySelector('.react-flow__node-component');
            node.focus(); return node.querySelector('.uml-name').textContent; })()"""
        )
        page.press(" ")
        page.wait(
            f"document.querySelector('#details h2')?.textContent === {json.dumps(name)}",
            timeout=5,
        )
        page.press("Enter")
        page.wait(
            f"document.querySelector('#breadcrumbs').innerText.endsWith({json.dumps(name)})",
            timeout=3,
        )


def test_target_scope_waits_for_layout(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    snapshot = publish(tmp_path, topology(["Edge", "Core"], 2, part=False))
    monkeypatch.setattr(core_explorer_http, "query", as_target("sha256:12345678"))
    with studio(tmp_path, snapshot) as (page, url):
        page.send(
            "Page.addScriptToEvaluateOnNewDocument",
            source="""Object.defineProperty(window, 'ArchkeelReportPlacement', {
              configurable: true, set(value) {
                const layout = value.layout;
                value.layout = graph => new Promise((resolve, reject) => {
                  window.finishLayout = () => layout(graph).then(resolve, reject);
                });
                Object.defineProperty(window, 'ArchkeelReportPlacement', {value});
              }
            });""",
        )
        page.send("Page.navigate", url=url)
        page.wait("typeof window.finishLayout === 'function'", timeout=5)
        assert page.evaluate("document.querySelector('#notice').dataset.scopeState") == "loading"
        page.evaluate("window.finishLayout()")
        page.wait("document.querySelector('#notice').dataset.scopeState === 'complete'", timeout=5)


def test_target_scope_ignores_a_late_reply_from_an_older_scope(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    snapshot = publish(tmp_path, topology(["Edge", "Core"], 2, part=False))
    monkeypatch.setattr(core_explorer_http, "query", as_target("sha256:12345678"))
    with studio(tmp_path, snapshot) as (page, url):
        page.send(
            "Page.addScriptToEvaluateOnNewDocument",
            source="""(() => {
              const fetchPage = window.fetch;
              window.fetch = async (input, ...options) => {
                const url = new URL(input, location.href);
                const parent = url.searchParams.get('parent');
                if (url.pathname === '/api/v1/map' && parent === window.heldScope) {
                  await new Promise(resolve => { window.releaseScope = resolve; });
                  const response = await fetchPage(input, ...options);
                  window.heldScopeSettled = true;
                  return response;
                }
                return fetchPage(input, ...options);
              };
            })()""",
        )
        page.send("Page.navigate", url=url)
        page.wait("document.querySelector('#notice').dataset.scopeState === 'complete'")
        page.evaluate("window.heldScope = 'component:edge-0'")
        page.evaluate("""document.querySelector(
          '.react-flow__node-component[data-id="component:edge-0"]')
          .dispatchEvent(new MouseEvent('dblclick', {bubbles: true}))""")
        page.wait("typeof window.releaseScope === 'function'")
        page.evaluate("""document.querySelector(
          '.react-flow__node-component[data-id="component:core-0"]')
          .dispatchEvent(new MouseEvent('dblclick', {bubbles: true}))""")
        page.wait(
            "document.querySelector('#breadcrumbs strong')?.textContent === 'core-0'"
            " && document.querySelector('#notice').dataset.scopeState === 'complete'"
        )
        page.evaluate("window.releaseScope()")
        page.wait("window.heldScopeSettled === true")
        page.evaluate("new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))")
        assert page.evaluate("document.querySelector('#breadcrumbs strong')?.textContent") == "core-0"


def test_target_scope_error_retry_and_scope_switch(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    snapshot = publish(tmp_path, topology(["Edge", "Core"], 2, part=False))
    monkeypatch.setattr(core_explorer_http, "query", as_target("sha256:12345678"))
    with studio(tmp_path, snapshot) as (page, url):
        page.send(
            "Page.addScriptToEvaluateOnNewDocument",
            source="""(() => {
              const fetchPage = window.fetch;
              window.fetch = async (input, ...options) => {
                const url = new URL(input, location.href);
                const parent = url.searchParams.get('parent');
                if (url.pathname === '/api/v1/map' && parent === window.failedScope
                    && window.failScope) throw new Error('test scope failure');
                if (url.pathname === '/api/v1/map' && parent === window.heldScope) {
                  await new Promise(resolve => { window.releaseScope = resolve; });
                  const response = await fetchPage(input, ...options);
                  window.heldScopeSettled = true;
                  return response;
                }
                return fetchPage(input, ...options);
              };
            })()""",
        )
        page.send("Page.navigate", url=url)
        page.wait("document.querySelector('#notice').dataset.scopeState === 'complete'")
        page.evaluate("window.failedScope = 'component:edge-0'; window.failScope = true")
        page.evaluate("""document.querySelector(
          '.react-flow__node-component[data-id="component:edge-0"]')
          .dispatchEvent(new MouseEvent('dblclick', {bubbles: true}))""")
        page.wait("document.querySelector('#notice').dataset.scopeState === 'partial'")
        assert "test scope failure" in page.evaluate("document.querySelector('#notice').textContent")
        page.evaluate("window.failScope = false; document.querySelector('#notice button').click()")
        page.wait(
            "document.querySelector('#breadcrumbs strong')?.textContent === 'edge-0'"
            " && document.querySelector('#notice').dataset.scopeState === 'complete'"
        )

        page.evaluate("document.getElementById('map').click()")
        page.wait("document.querySelector('#breadcrumbs strong')?.textContent === 'System'")
        page.evaluate("window.heldScope = 'component:core-0'")
        page.evaluate("""document.querySelector(
          '.react-flow__node-component[data-id="component:core-0"]')
          .dispatchEvent(new MouseEvent('dblclick', {bubbles: true}))""")
        page.wait("typeof window.releaseScope === 'function'")
        page.evaluate("document.getElementById('map').click()")
        page.wait(
            "document.querySelector('#breadcrumbs strong')?.textContent === 'System'"
            " && document.querySelector('#notice').dataset.scopeState === 'complete'"
        )
        page.evaluate("window.releaseScope()")
        page.wait("window.heldScopeSettled === true")
        page.evaluate("new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))")
        assert page.evaluate("document.querySelectorAll('.flow-component').length") == 4
        assert page.evaluate("document.querySelector('#breadcrumbs strong')?.textContent") == "System"


def test_target_relation_list_marks_not_drawn(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    snapshot = publish(tmp_path, topology(["Edge", "Core"], 2, part=False))
    target_query = as_target("sha256:12345678")

    def boundary(*args, **kwargs):
        response = target_query(*args, **kwargs)
        if args[2] == "map" and response["edges"]:
            edge = response["edges"][0]
            edge["scope_class"] = "boundary"
            edge["drawn"] = False
            response["scope_counts"]["internal"]["drawn"] -= 1
            response["scope_counts"]["internal"]["underlying"] -= 1
            response["scope_counts"]["boundary"] = {"drawn": 0, "underlying": 1, "not_drawn": 1}
        return response

    monkeypatch.setattr(core_explorer_http, "query", boundary)
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        page.wait("document.querySelectorAll('.react-flow__edge').length === 1")
        page.evaluate("document.querySelector('.map-summary').click()")
        details = page.evaluate("document.querySelector('#details').innerText").lower()
        assert "outside scope" in details and "not drawn" in details
        assert "1 shown records" in details


def test_target_layout_failure_can_retry(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    snapshot = publish(tmp_path, topology(["Edge", "Core"], 2, part=False))
    monkeypatch.setattr(core_explorer_http, "query", as_target("sha256:12345678"))
    with studio(tmp_path, snapshot) as (page, url):
        page.send(
            "Page.addScriptToEvaluateOnNewDocument",
            source="""Object.defineProperty(window, 'ArchkeelReportPlacement', {
              configurable: true, set(value) {
                const layout = value.layout;
                let first = true;
                value.layout = graph => {
                  if (first) {
                    first = false; return Promise.reject(new Error('test layout failure'));
                  }
                  return layout(graph);
                };
                Object.defineProperty(window, 'ArchkeelReportPlacement', {value});
              }
            });""",
        )
        page.send("Page.navigate", url=url)
        page.wait("document.querySelector('#notice')?.dataset.scopeState === 'partial'", timeout=5)
        assert "test layout failure" in page.evaluate("document.querySelector('#notice').innerText")
        page.evaluate("document.querySelector('#notice button').click()")
        page.wait("document.querySelector('#notice')?.dataset.scopeState === 'complete'", timeout=5)
        page.wait("document.querySelectorAll('.flow-component').length === 4", timeout=5)


def test_target_bundle_does_not_duplicate_elk() -> None:
    root = Path(__file__).resolve().parents[1]
    elk = root / "native/report/assets/explorer/elkjs-0.12.0.bundled.js"
    bundle = root / "src/archkeel/cli/assets/explorer-react-flow.js"
    assert b"org.eclipse.elk" in elk.read_bytes()
    assert b"org.eclipse.elk" not in bundle.read_bytes()


def test_offline_report_still_opens(tmp_path: Path, release_core: Path) -> None:
    root = Path(__file__).resolve().parents[1]
    output = tmp_path / "report.html"
    result = subprocess.run(
        [
            sys.executable,
            "-m",
            "archkeel.cli",
            "report",
            "--root",
            str(root / "fixtures/T-typescript-open-contract"),
            "--config",
            "archkeel.toml",
            "--output",
            str(output),
            "--summary",
        ],
        capture_output=True,
        text=True,
        timeout=30,
        check=False,
    )
    assert result.returncode == 0, result.stderr
    with browser(tmp_path / "chrome") as page:
        page.send("Network.enable")
        page.send("Network.setBlockedURLs", urls=["http://*", "https://*"])
        page.send("Page.navigate", url=output.as_uri())
        page.wait("document.querySelector('#flow')?.dataset.layoutState === 'ready'", timeout=10)


def test_target_diagram_uses_published_components(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    data = topology(["Edge", "Core"], 2, part=False, planned=True)
    snapshot = publish(tmp_path, data)
    monkeypatch.setattr(core_explorer_http, "query", as_target("sha256:12345678"))
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        page.wait("document.querySelectorAll('.flow-component').length === 4")
        assert page.evaluate("document.querySelectorAll('.flow-component.planned').length") == 4
        page.wait("document.querySelectorAll('.react-flow__edge').length === 2")
        assert page.evaluate(
            "document.querySelector('#artifact-banner').innerText"
            ".includes('no source verification')"
        )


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
            page.wait(
                "document.querySelector('#notice')?.dataset.scopeState === 'complete'", timeout=10
            )
            page.wait("!!document.querySelector('.flow-component')", timeout=10)
            page.evaluate(
                "document.querySelector('.react-flow__node-component')"
                ".dispatchEvent(new MouseEvent('dblclick', {bubbles:true}))"
            )
            page.wait("document.querySelectorAll('.flow-component').length >= 2")
            text = page.evaluate("document.body.innerText")
            assert "no source verification" in text
            assert "PASS" not in text and "FAIL" not in text
            if name == "target-shop":
                assert all(item in text for item in ("cli", "render", "store", "model"))
                assert page.evaluate("document.querySelectorAll('.react-flow__edge').length") > 0
                store = page.evaluate(
                    "document.querySelector('[data-id=\"component:store\"]').innerText"
                )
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
                    assert label == f"Edge from {edge['source']} to {edge['target']}"
                assert page.evaluate(
                    "[...document.querySelectorAll('.react-flow__edge-path')]"
                    ".every(e => getComputedStyle(e).strokeDasharray !== 'none')"
                )
                assert page.evaluate("document.querySelectorAll('marker .arrow').length > 0")
                assert page.evaluate(
                    "document.querySelectorAll('marker .arrowclosed').length === 0"
                )
                assert "Published names" in store and "shop.store:save" in store
                assert "○" not in store
                page.evaluate(
                    "new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))"
                )
                before = page.evaluate(
                    """(() => { const n = document.querySelector('.react-flow__node-component');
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
                page.wait(
                    f"document.querySelector('[data-id=\"{before['id']}\"]').style.transform"
                    f" !== {json.dumps(before['transform'])}",
                    timeout=5,
                )
                moved = page.evaluate(
                    f"document.querySelector('[data-id=\"{before['id']}\"]').style.transform"
                )
                page.evaluate("document.querySelector('[data-facet=\"structure\"]').click()")
                page.wait(
                    f"document.querySelector('[data-id=\"{before['id']}\"]')?.style.transform"
                    f" === {json.dumps(moved)}",
                    timeout=5,
                )
                page.evaluate("document.querySelector('[data-facet=\"declared\"]').click()")
                page.wait("document.querySelectorAll('.react-flow__edge').length > 0", timeout=5)
            else:
                assert "planned" in text
            page.screenshot(root / "test-artifacts" / f"react-{name}.png")
    finally:
        if process.poll() is None:
            process.terminate()
        process.communicate(timeout=10)


def test_declared_uml_in_chrome(tmp_path: Path, release_core: Path) -> None:
    root = Path(__file__).resolve().parents[1]
    project = Path(shutil.copytree(root / "fixtures" / "target-uml", tmp_path / "target-uml"))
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
            page.wait(
                "document.querySelector('#notice')?.dataset.scopeState === 'complete'", timeout=10
            )
            scene = page.evaluate(
                "fetch('/api/v1/map?parent=system&view=components').then(r => r.json())"
            )
            assert scene.get("declared_uml"), scene
            page.wait("!!document.querySelector('[aria-label=\"Declared UML views\"]')", timeout=10)
            page.evaluate(
                "document.querySelector('.react-flow__node-component')"
                ".dispatchEvent(new MouseEvent('dblclick', {bubbles:true}))"
            )
            page.wait("!!document.querySelector('[data-id=\"component:billing\"]')", timeout=10)
            page.wait("!!document.querySelector('[data-id=\"component:orders\"]')", timeout=10)
            page.wait("document.querySelectorAll('.react-flow__edge').length > 0", timeout=10)
            dependency = page.evaluate(
                """(() => {
                    const edge = [...document.querySelectorAll('.react-flow__edge')].find(
                        e => e.getAttribute('aria-label') ===
                        'Edge from component:orders to component:billing');
                    const path = edge?.querySelector('.react-flow__edge-path');
                    return path && {marker: path.getAttribute('marker-end'),
                        dash: getComputedStyle(path).strokeDasharray};
                })()"""
            )
            assert dependency and "arrowclosed" not in dependency["marker"]
            assert "arrow" in dependency["marker"] and dependency["dash"] != "none"
            page.screenshot(root / "test-artifacts" / "uml-components.png")
            page.evaluate(
                'document.querySelector(\'[aria-label="Declared UML views"] '
                "button:nth-of-type(2)').click()"
            )
            page.wait("!!document.querySelector('[data-id=\"gateway\"]')", timeout=10)
            page.evaluate("document.querySelector('.flow-omitted summary').click()")
            omitted = page.evaluate("document.querySelector('.flow-omitted').innerText")
            assert "shop.submit" in omitted and "shop.audit" in omitted
            assert "submit → audit · calls" in omitted
            assert '"default_known": true' in omitted and '"provenance"' in omitted
            page.screenshot(root / "test-artifacts" / "uml-not-drawn.png")
            page.evaluate("document.querySelector('.flow-omitted summary').click()")
            text = page.evaluate("document.querySelector('.flow-stage').innerText")
            assert "shop.Gateway.accept" in text and "item: shop.Thing" in text
            assert "signature not declared" in text
            assert "keyword_only" in text and "default known: true" in text
            assert "kind: positional; default: null; default known: false" in text
            assert "kind: not declared; default: not declared; default known: not declared" in text
            assert "Provenance: design.md" in text
            assert "item: type not declared" in text and "return: null" in text
            assert "return not declared" in text
            assert "signature: null" in text and "signature not declared" in text
            assert "realizes" in text
            realization = page.evaluate(
                """(() => {
                    const edge = document.querySelector('[data-id="realization"].react-flow__edge');
                    const path = edge?.querySelector('.react-flow__edge-path');
                    const marker = document.querySelector('#uml-realization path');
                    return path && marker && {label: edge.getAttribute('aria-label'),
                        marker: path.getAttribute('marker-end'),
                        dash: getComputedStyle(path).strokeDasharray,
                        shape: marker.getAttribute('d'), fill: marker.getAttribute('fill')};
                })()"""
            )
            assert realization == {
                "label": "Edge from thing to gateway",
                "marker": "url('#uml-realization')",
                "dash": "6px, 4px",
                "shape": "M 0 0 L 12 6 L 0 12 Z",
                "fill": "var(--surface-0, #0f1014)",
            }
            page.screenshot(root / "test-artifacts" / "uml-interfaces.png")
            page.evaluate(
                'document.querySelector(\'[aria-label="Declared UML views"] '
                "button:nth-of-type(3)').click()"
            )
            page.wait("!!document.querySelector('[data-id=\"thing\"]')", timeout=10)
            page.wait("!document.querySelector('[data-id=\"gateway\"]')", timeout=10)
            text = page.evaluate("document.querySelector('.flow-stage').innerText")
            assert "shop.Thing.amount" in text and "decimal.Decimal" in text
            assert "shop.Thing.unknown: null" in text
            assert "declared relationships not drawn" in text
            assert page.evaluate(
                "!document.querySelector('[data-id=\"realization\"].react-flow__edge')"
            )
            page.screenshot(root / "test-artifacts" / "uml-classes.png")
            page.evaluate("document.querySelector('.flow-omitted summary').click()")
            omitted = page.evaluate("document.querySelector('.flow-omitted').innerText")
            assert "thing → gateway · realizes" in omitted
            assert "submit → thing · references" in omitted
            assert "submit → audit · calls" in omitted
            assert "shop.submit" in omitted and "shop.audit" in omitted
    finally:
        if process.poll() is None:
            process.terminate()
        process.communicate(timeout=10)


@pytest.mark.parametrize(
    "uml",
    [
        None,
        {"schema_version": "1.3.0"},
        {"schema_version": "1.3.0", "entities": []},
        {"schema_version": "1.3.0", "relationships": []},
        {"schema_version": "1.3.0", "entities": [], "relationships": []},
    ],
)
def test_missing_uml_information_in_chrome(
    tmp_path: Path, release_core: Path, uml: dict | None
) -> None:
    root = Path(__file__).resolve().parents[1]
    project = Path(shutil.copytree(root / "fixtures" / "target-uml", tmp_path / "project"))
    node_path = project / ".archkeel.json"
    node = json.loads(node_path.read_text())
    node["declarations"] = {} if uml is None else {"uml": uml}
    node_path.write_text(json.dumps(node))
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
            page.wait(
                "document.querySelector('#notice')?.dataset.scopeState === 'complete'", timeout=10
            )
            if uml is None:
                page.wait("document.body.innerText.includes('UML not declared')", timeout=10)
            else:
                page.wait(
                    "!!document.querySelector('[aria-label=\"Declared UML views\"]')", timeout=10
                )
                page.evaluate(
                    'document.querySelector(\'[aria-label="Declared UML views"] '
                    "button:nth-of-type(2)').click()"
                )
                expected = (
                    "entities not declared" if "entities" not in uml else "No declared interfaces"
                )
                page.wait(f"document.body.innerText.includes({json.dumps(expected)})", timeout=10)
                expected = (
                    "relationships not declared"
                    if "relationships" not in uml
                    else "0 declared relationships"
                )
                assert expected in page.evaluate("document.body.innerText")
    finally:
        if process.poll() is None:
            process.terminate()
        process.communicate(timeout=10)


def test_layout_failure_keeps_uml_declarations(tmp_path: Path, release_core: Path) -> None:
    root = Path(__file__).resolve().parents[1]
    project = Path(shutil.copytree(root / "fixtures" / "target-uml", tmp_path / "project"))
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
            page.send(
                "Page.addScriptToEvaluateOnNewDocument",
                source="""Object.defineProperty(window, 'ArchkeelReportPlacement', {
                  configurable: true, set(value) {
                    const layout = value.layout;
                    value.layout = graph => graph.id === 'declared-uml'
                      ? Promise.reject(new Error('test layout failure')) : layout(graph);
                    Object.defineProperty(window, 'ArchkeelReportPlacement', {value});
                  }
                });""",
            )
            page.send("Page.navigate", url=result["url"])
            page.wait("!!document.querySelector('[aria-label=\"Declared UML views\"]')", timeout=10)
            page.evaluate(
                'document.querySelector(\'[aria-label="Declared UML views"] '
                "button:nth-of-type(2)').click()"
            )
            page.wait(
                "document.body.innerText.includes('The declared UML layout failed.')", timeout=10
            )
            assert "No declared interfaces available" not in page.evaluate(
                "document.body.innerText"
            )
            page.evaluate("document.querySelector('.flow-omitted summary').click()")
            text = page.evaluate("document.querySelector('.flow-omitted').innerText")
            assert "shop.submit" in text and "shop.audit" in text
            assert "shop.Gateway" in text and "shop.Thing" in text
            assert "submit → audit · calls" in text
            assert "thing → gateway · realizes" in text
    finally:
        if process.poll() is None:
            process.terminate()
        process.communicate(timeout=10)
