"""Check the measured diagram and its published declarations in Chrome."""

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
from studio_dataset import READY, open_studio, publish, show_measured_fixture, studio, topology

from archkeel.cli import core_explorer_http


@pytest.mark.usefixtures("studio_assets")
def test_whiteboard_keyboard_opens_component(tmp_path: Path) -> None:
    snapshot = publish(tmp_path, topology(["Edge", "Core"], 2, part=False))
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        page.wait("document.querySelectorAll('.ak-wb-card').length === 4")
        page.evaluate("new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))")
        name = page.evaluate(
            """(() => { const node = document.querySelector('.ak-wb-card-button');
            node.focus(); return node.querySelector('.ak-wb-name').textContent; })()"""
        )
        page.press(" ")
        page.wait(
            f"document.querySelector('#selection-details h2')?.textContent === {json.dumps(name)}",
            timeout=5,
        )
        assert page.evaluate("document.activeElement?.classList.contains('ak-wb-card-button')")
        page.press("Enter")
        page.wait(
            f"document.querySelector('#scope-breadcrumbs').innerText.endsWith({json.dumps(name)})",
            timeout=3,
        )


@pytest.mark.usefixtures("studio_assets")
def test_whiteboard_scope_waits_for_layout(tmp_path: Path) -> None:
    snapshot = publish(tmp_path, topology(["Edge", "Core"], 2, part=False))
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
        assert (
            page.evaluate("document.querySelector('.studio-whiteboard [role=status]').textContent")
            == "Arranging the diagram…"
        )
        assert page.evaluate("!document.querySelector('.studio-whiteboard .react-flow')")
        page.evaluate("window.finishLayout()")
        page.wait("document.querySelectorAll('.ak-wb-card').length === 4", timeout=5)


@pytest.mark.usefixtures("studio_assets")
def test_whiteboard_relation_list_marks_not_drawn(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    snapshot = publish(tmp_path, topology(["Edge", "Core"], 2, part=False))
    query = core_explorer_http.query

    def boundary(*args, **kwargs):
        response = query(*args, **kwargs)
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
        page.evaluate("document.querySelector('.ak-wb-outside summary').click()")
        summary = page.evaluate("document.querySelector('.ak-wb-summary').innerText")
        assert "Outside scope · 1" in summary and "Boundary" in summary
        assert "1 underlying relations not drawn" in summary
        assert "1 drawn" in page.evaluate("document.querySelector('.ak-wb-page-count').innerText")


@pytest.mark.usefixtures("studio_assets")
def test_whiteboard_layout_failure_can_retry(tmp_path: Path) -> None:
    snapshot = publish(tmp_path, topology(["Edge", "Core"], 2, part=False))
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
        page.wait("!!document.querySelector('.studio-whiteboard [role=alert]')", timeout=5)
        notice = page.evaluate("document.querySelector('.studio-whiteboard').innerText")
        assert "layout failed" in notice
        page.evaluate("document.getElementById('mode-explore').click()")
        page.wait(READY, timeout=5)
        page.wait("document.querySelectorAll('.ak-wb-card').length === 4", timeout=5)


@pytest.mark.usefixtures("studio_assets")
def test_target_bundle_does_not_duplicate_elk() -> None:
    root = Path(__file__).resolve().parents[1]
    elk = root / "native/report/assets/explorer/elkjs-0.12.0.bundled.js"
    bundle = root / "src/archkeel/cli/assets/explorer-app.js"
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


@pytest.mark.usefixtures("studio_assets")
def test_whiteboard_diagram_uses_published_components(tmp_path: Path) -> None:
    data = topology(["Edge", "Core"], 2, part=False, planned=True)
    snapshot = publish(tmp_path, data)
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        page.wait("document.querySelectorAll('.ak-wb-card').length === 4")
        assert page.evaluate("document.querySelectorAll('.ak-wb-planned').length") == 4
        page.wait("document.querySelectorAll('.react-flow__edge').length === 2")
        assert page.evaluate("document.getElementById('mode-explore').ariaPressed") == "true"


@pytest.mark.usefixtures("studio_assets")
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
            show_measured_fixture(page)
            page.send(
                "Emulation.setDeviceMetricsOverride",
                width=1440,
                height=900,
                deviceScaleFactor=1,
                mobile=False,
            )
            page.send(
                "Page.addScriptToEvaluateOnNewDocument",
                source="""const originalFetch = window.fetch;
                  window.fetch = async (...args) => {
                    const response = await originalFetch(...args);
                    if (!String(args[0]).includes('/api/v1/map')) return response;
                    const body = await response.clone().json();
                    const item = body.declared_uml?.entities?.find(
                      entity => entity.id === 'null-visibility-attribute');
                    if (item) item.visibility = null;
                    return new Response(JSON.stringify(body), {
                      status: response.status, headers: response.headers
                    });
                  };""",
            )
            page.send("Page.navigate", url=result["url"])
            page.wait(READY, timeout=10)
            scene = page.evaluate(
                "fetch('/api/v1/map?parent=system&view=components').then(r => r.json())"
            )
            assert scene.get("declared_uml"), scene
            page.wait("!!document.querySelector('[aria-label=\"Declared UML views\"]')", timeout=10)
            page.wait("!!document.querySelector('.react-flow__node-card')", timeout=10)
            page.evaluate(
                "document.querySelector('.react-flow__node-card')"
                ".dispatchEvent(new MouseEvent('dblclick', {bubbles:true}))"
            )
            page.wait("!!document.querySelector('[data-id=\"component:billing\"]')", timeout=10)
            page.wait("!!document.querySelector('[data-id=\"component:orders\"]')", timeout=10)
            page.wait("document.querySelectorAll('.react-flow__edge').length > 0", timeout=10)
            dependency = page.evaluate(
                """(() => {
                    const edge = [...document.querySelectorAll('.react-flow__edge')].find(
                        e => e.getAttribute('aria-label')?.includes('orders')
                            && e.getAttribute('aria-label')?.includes('billing'));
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
            page.wait(
                "!!document.querySelector('[data-id=\"thing-gateway-reference\"].react-flow__edge')",
                timeout=10,
            )
            dependency = page.evaluate(
                """(() => {
                    const edge = document.querySelector(
                        '[data-id="thing-gateway-reference"].react-flow__edge');
                    const path = edge?.querySelector('.react-flow__edge-path');
                    return path && {label: edge.getAttribute('aria-label'),
                        marker: path.getAttribute('marker-end'),
                        dash: getComputedStyle(path).strokeDasharray};
                })()"""
            )
            assert dependency["label"] == "Edge from thing to gateway"
            assert "-dependency" in dependency["marker"]
            assert dependency["dash"] == "6px, 4px"
            page.evaluate("document.querySelector('.ak-wb-uml-omitted summary').click()")
            omitted = page.evaluate("document.querySelector('.ak-wb-uml-omitted').innerText")
            assert "shop.submit" in omitted and "shop.audit" in omitted
            assert "submit → audit · calls" in omitted
            assert '"default_known": true' in omitted and '"provenance"' in omitted
            page.screenshot(root / "test-artifacts" / "uml-not-drawn.png")
            page.evaluate("document.querySelector('.ak-wb-uml-omitted summary').click()")
            text = page.evaluate("document.querySelector('.ak-wb-stage').innerText")
            assert "«class»" in text and "Thing" in text and "Operations" in text
            assert "realizes" in text
            page.evaluate('document.querySelector("[data-id=thing] .ak-wb-uml-member").focus()')
            assert page.evaluate("document.activeElement?.classList.contains('ak-wb-uml-member')")
            page.press(" ")
            metadata = page.evaluate("document.querySelector('.ak-wb-uml-selection').innerText")
            assert "shop.Thing" in metadata and '"provenance"' in metadata
            assert page.evaluate("document.querySelector('.ak-wb-uml-selection').checkVisibility()")
            # The entity is one Workspace selection: the Inspector shows it, the board marks it.
            assert page.evaluate(
                "document.querySelector('.ak-wb-uml-selection')"
                ".closest('#selection-details') !== null"
            )
            assert page.evaluate(
                "document.querySelector('[data-id=thing]').classList.contains('selected')"
            )
            member_labels = page.evaluate(
                """[...document.querySelectorAll('[data-id="thing"] .ak-wb-uml-member')]
                    .map(button => button.innerText)"""
            )
            assert "+ label: str" in member_labels
            assert any("visibility: null null_visibility: str" in label for label in member_labels)
            assert any(
                "visibility not declared missing_visibility: str" in label
                for label in member_labels
            )
            # Closing the Inspector entity clears the selection on the board too.
            page.evaluate("document.querySelector('.ak-wb-uml-selection button').click()")
            assert page.evaluate("document.querySelector('.ak-wb-uml-selection') === null")
            assert not page.evaluate(
                "document.querySelector('[data-id=thing]').classList.contains('selected')"
            )
            realization = '[data-id="realization"].react-flow__edge'
            page.wait(f"!!document.querySelector('{realization}')", timeout=10)
            realization = page.evaluate(
                """(() => {
                    const edge = document.querySelector('[data-id="realization"].react-flow__edge');
                    const path = edge?.querySelector('.react-flow__edge-path');
                    const marker = document.querySelector('marker[id$="-realization"] path');
                    return path && marker && {label: edge.getAttribute('aria-label'),
                        marker: path.getAttribute('marker-end'),
                        dash: getComputedStyle(path).strokeDasharray,
                        shape: marker.getAttribute('d'), fill: marker.getAttribute('fill')};
                })()"""
            )
            assert realization["label"] == "Edge from thing to gateway"
            assert "-realization" in realization["marker"]
            assert realization["dash"] == "6px, 4px"
            assert realization["shape"].replace(" ", "") == "M00L126L012Z"
            assert realization["fill"] in ("var(--surface-0, #0f1014)", "#192735")
            page.screenshot(root / "test-artifacts" / "uml-interfaces.png")
            page.evaluate(
                'document.querySelector(\'[aria-label="Declared UML views"] '
                "button:nth-of-type(3)').click()"
            )
            page.wait("!!document.querySelector('[data-id=\"thing\"]')", timeout=10)
            page.wait("!document.querySelector('[data-id=\"gateway\"]')", timeout=10)
            text = page.evaluate("document.querySelector('.ak-wb-stage').innerText")
            assert "amount: decimal.Decimal" in text
            assert "unknown: null" in text
            assert "Color" in text and "RED" in text and "BLUE" in text
            assert "declared relationships not drawn" in page.evaluate(
                "document.querySelector('.ak-wb-uml-omitted').innerText"
            )
            assert page.evaluate(
                "!document.querySelector('[data-id=\"realization\"].react-flow__edge')"
            )
            page.screenshot(root / "test-artifacts" / "uml-classes.png")
            page.evaluate("document.querySelector('.ak-wb-uml-omitted summary').click()")
            omitted = page.evaluate("document.querySelector('.ak-wb-uml-omitted').innerText")
            assert "enum_literal" not in omitted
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
@pytest.mark.usefixtures("studio_assets")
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
            show_measured_fixture(page)
            page.send("Page.navigate", url=result["url"])
            page.wait(READY, timeout=10)
            if uml is None:
                page.wait("document.querySelector('.ak-wb-card') !== null", timeout=10)
                assert page.evaluate(
                    """!document.querySelector('[aria-label="Declared UML views"]')"""
                )
                assert page.evaluate(
                    """fetch('/api/v1/map?parent=system&view=components')
                    .then(r => r.json()).then(r => r.declared_uml == null)"""
                )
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


@pytest.mark.usefixtures("studio_assets")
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
            show_measured_fixture(page)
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
            page.evaluate("document.querySelector('.ak-wb-uml-omitted summary').click()")
            text = page.evaluate("document.querySelector('.ak-wb-uml-omitted').innerText")
            assert "shop.submit" in text and "shop.audit" in text
            assert "shop.Gateway" in text and "shop.Thing" in text
            assert "submit → audit · calls" in text
            assert "thing → gateway · realizes" in text
    finally:
        if process.poll() is None:
            process.terminate()
        process.communicate(timeout=10)
