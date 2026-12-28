# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A large diagram draws solid, opaque lines, and Design arranges each diagram once."""

import json
from pathlib import Path

import pytest
from corpus_support import commit_tree
from explorer_support import Browser, browser
from studio_dataset import READY
from test_explorer_react_flow import mount_with
from test_studio_ux_context_browser import _start_studio

pytestmark = pytest.mark.usefixtures("studio_assets")

COMPONENTS = 180
GRANTS = 8
VIOLATION = ("part002", "part003")
FULL = (
    "[...document.querySelectorAll('.ak-connection-toolbar button')]"
    ".find(button => button.textContent.startsWith('Full diagram'))"
)
LINES = COMPONENTS * GRANTS - GRANTS * (GRANTS + 1) // 2


def _component(folder: Path, module: str, name: str, requires: list[str]) -> None:
    folder.mkdir(parents=True)
    (folder / "__init__.py").write_text("def serve() -> None: ...\n", encoding="utf-8")
    (folder / ".archkeel.json").write_text(
        json.dumps(
            {
                "schema": "archkeel-contract-6",
                "id": name,
                "responsibilities": [f"Own {name}."],
                "provides": [
                    {"id": "api", "operations": [{"name": "serve", "binding": f"{module}:serve"}]}
                ],
                "requires": [
                    {"component": target, "rationale": f"Use {target}.", "through": ["api.serve"]}
                    for target in requires
                ],
            }
        ),
        encoding="utf-8",
    )


def _write_flat_project(root: Path) -> None:
    """180 sibling components with 1,404 grants. One use breaks its grant."""
    source = root / "src" / "flat"
    source.mkdir(parents=True)
    (source / "__init__.py").write_text("", encoding="utf-8")
    (root / ".archkeel.json").write_text(
        json.dumps(
            {
                "schema": "archkeel-contract-6",
                "id": "flat-app",
                "responsibilities": ["Own the flat system."],
                "rules": [
                    {
                        "kind": "complete_requires",
                        "id": "REQUIRES",
                        "rationale": "A part uses only what it declares.",
                        "provenance": ["README.md"],
                        "decided_by": "architect",
                    }
                ],
            }
        ),
        encoding="utf-8",
    )
    (root / "archkeel.toml").write_text(
        '[scan]\nlanguage = "python"\nroots = ["src"]\nnamespace = "flat"\n', encoding="utf-8"
    )
    (root / "README.md").write_text("# Flat\n", encoding="utf-8")
    names = [f"part{index:03}" for index in range(COMPONENTS)]
    for index, name in enumerate(names):
        _component(source / name, f"flat.{name}", name, names[index + 1 : index + 1 + GRANTS])
    # The one proven violation: a declared consumer uses an operation that its grant does not name.
    (source / VIOLATION[1] / "__init__.py").write_text(
        "def serve() -> None: ...\n\n\ndef hidden() -> None: ...\n", encoding="utf-8"
    )
    (source / VIOLATION[0] / "__init__.py").write_text(
        f"from flat.{VIOLATION[1]} import hidden\n\n\ndef serve() -> None:\n    hidden()\n",
        encoding="utf-8",
    )
    _component(
        source / names[0] / "reader", f"flat.{names[0]}.reader", "reader", ["writer", names[1]]
    )
    _component(source / names[0] / "writer", f"flat.{names[0]}.writer", "writer", [])


def _open_components(page: Browser) -> None:
    """Explore starts at the one system card. Open it to see its 180 components."""
    page.wait("document.querySelectorAll('.react-flow__node').length === 1")
    page.evaluate(
        "document.querySelector('.react-flow__node')"
        ".dispatchEvent(new MouseEvent('dblclick', {bubbles: true}))"
    )
    page.wait(f"{READY} && !!{FULL}")


def _lines(page: Browser, count: int) -> dict[str, list[str]]:
    """The different computed styles of all lines, once the diagram draws `count` lines."""
    page.wait(f"document.querySelectorAll('.react-flow__edge-path').length === {count}")
    return page.evaluate(
        """(() => {
          const styles = [...document.querySelectorAll('.react-flow__edge-path')]
            .map(path => getComputedStyle(path));
          const all = key => [...new Set(styles.map(style => style[key]))];
          return {dash: all('strokeDasharray'), opacity: all('opacity')};
        })()"""
    )


def test_a_large_diagram_draws_solid_opaque_lines(tmp_path: Path, release_core: Path) -> None:
    root = tmp_path / "project"
    _write_flat_project(root)
    commit_tree(root)
    process, url = _start_studio(root, tmp_path / "cache")
    solid = {"dash": ["none"], "opacity": ["1"]}
    legend = "document.querySelector('.ak-uml-legend').innerText"
    try:
        with browser(tmp_path / "chrome", width=1440, height=900) as page:
            page.send("Page.navigate", url=url)
            page.wait(READY)
            _open_components(page)
            count = page.wait("document.querySelectorAll('.react-flow__edge-path').length")
            assert count <= 32
            assert "none" not in _lines(page, count)["dash"]
            page.evaluate(f"{FULL}.click()")
            assert _lines(page, LINES) == solid

            page.evaluate("document.getElementById('mode-design').click()")
            page.wait("!!document.querySelector('.ak-uml-stage .react-flow__edge-path')")
            assert _lines(page, LINES) == solid
            assert "Dependency (drawn solid on a large diagram)" in page.evaluate(legend)

            # The whole diagram is zoomed out: the selected line must still be visible on screen.
            page.evaluate(
                "document.querySelector('.ak-uml-stage .react-flow__edge[role=button]')"
                ".dispatchEvent(new MouseEvent('click', {bubbles: true}))"
            )
            selected = "document.querySelector('.react-flow__edge.selected .react-flow__edge-path')"
            page.wait(f"!!{selected}")
            width = page.evaluate(
                f"parseFloat(getComputedStyle({selected}).strokeWidth) * new DOMMatrix("
                "getComputedStyle(document.querySelector('.react-flow__viewport')).transform).a"
            )
            assert width >= 2, width

            page.evaluate(
                "document.querySelector('[data-id=\"component-card:component:part000\"]')"
                ".dispatchEvent(new MouseEvent('dblclick', {bubbles: true}))"
            )
            page.wait("!!document.querySelector('[data-id=\"component-card:component:reader\"]')")
            page.wait(f"{legend}.includes('Dependency → supplier')")
            count = page.evaluate("document.querySelectorAll('.react-flow__edge-path').length")
            assert 0 < count <= 32
            assert _lines(page, count) == {"dash": ["7px, 5px"], "opacity": ["1"]}
    finally:
        process.terminate()
        process.wait(timeout=10)


def _paint(page: Browser, edge: str) -> dict[str, str]:
    """The own color of a line, its computed stroke and width, and the stroke of its arrow head."""
    return page.evaluate(
        f"""(() => {{
          const path = {edge}.querySelector('.react-flow__edge-path');
          const line = getComputedStyle(path);
          const head = line.markerEnd.match(/#(.*?)["')]+$/)[1];
          return {{own: line.color, line: line.stroke, width: line.strokeWidth,
            head: getComputedStyle(document.getElementById(head).firstElementChild).stroke}};
        }})()"""
    )


def test_a_proven_violation_never_fades(tmp_path: Path, release_core: Path) -> None:
    root = tmp_path / "project"
    _write_flat_project(root)
    commit_tree(root)
    process, url = _start_studio(root, tmp_path / "cache")
    color = """(name => {
      const probe = document.querySelector('.ak-wb').appendChild(document.createElement('i'));
      probe.style.color = `var(${name})`;
      const color = getComputedStyle(probe).color;
      probe.remove();
      return color;
    })"""
    try:
        with browser(tmp_path / "chrome", width=1440, height=900) as page:
            page.send("Page.navigate", url=url)
            page.wait(READY)
            _open_components(page)
            page.evaluate(f"{FULL}.click()")
            page.wait("document.querySelectorAll('.ak-wb-edge-muted').length > 1000")
            violation = (
                "document.querySelector('.react-flow__edge[aria-label*=\"proven violation\"]')"
            )
            page.wait(f"!!{violation}", timeout=20)
            muted = "document.querySelector('.ak-wb-edge-muted')"
            fails = set()
            for _ in ("first theme", "other theme"):
                fail = page.evaluate(f"{color}('--fail')")
                fails.add(fail)
                assert _paint(page, violation) == {
                    "own": fail,
                    "line": fail,
                    "width": "3px",
                    "head": fail,
                }

                # A muted line and its arrow head share one mixed color. The focus restores both.
                quiet = _paint(page, muted)
                assert quiet["line"] == quiet["head"] != quiet["own"]
                page.evaluate(f"{muted}.focus()")
                focused = _paint(page, muted)
                assert focused["line"] == focused["head"] == focused["own"] == quiet["own"]
                page.evaluate(f"{muted}.blur()")
                page.evaluate("document.getElementById('theme').click()")
            assert len(fails) == 2, "each theme has its own fail color"
    finally:
        process.terminate()
        process.wait(timeout=10)


def _arranged(page: Browser, action: str, cards: list[str]) -> list[list[str]]:
    """Run the action, wait until exactly these cards show, and return the cards of each layout."""
    page.evaluate(f"window.arranged = []; {action}")
    drawn = (
        "[...document.querySelectorAll('.react-flow__node')]"
        ".map(node => node.dataset.id.split(':').at(-1)).sort()"
    )
    page.wait(f"{READY} && JSON.stringify({drawn}) === JSON.stringify({json.dumps(cards)})")
    page.evaluate("new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))")
    return page.evaluate("window.arranged")


def test_design_arranges_only_the_scope_that_it_opens(tmp_path: Path, release_core: Path) -> None:
    root = tmp_path / "project"
    _write_flat_project(root)
    commit_tree(root)
    process, url = _start_studio(root, tmp_path / "cache")
    system = [f"part{index:03}" for index in range(COMPONENTS)]
    component = ["part001", "reader", "writer"]
    design = "document.getElementById('mode-design').click()"
    explore = "document.getElementById('mode-explore').click()"
    try:
        with browser(tmp_path / "chrome", width=1440, height=900) as page:
            page.send("Page.navigate", url=url)
            page.wait(READY)
            page.evaluate("performance.clearResourceTimings()")
            mount_with(
                page,
                "real => { window.arranged = []; return graph => { window.arranged.push("
                "graph.children.map(card => card.id.split(':').at(-1)).sort()); "
                "return real(graph); }; }",
            )
            page.wait("window.arranged?.length > 0")
            # Design needs the contract tree. A click before it arrives arranges once more.
            page.wait(
                "performance.getEntriesByType('resource')"
                ".some(entry => new URL(entry.name).pathname === '/api/v1/contract')"
            )
            _open_components(page)
            assert _arranged(page, design, system) == [system]

            # From a component that Explore shows, Design opens that component at once.
            page.evaluate(explore)
            page.wait("!!document.querySelector('.ak-wb .react-flow__node-card')")
            page.evaluate("document.getElementById('tree-toggle').click()")
            page.wait("!!document.querySelector('[data-component-id=\"component:part000\"]')")
            page.evaluate(
                "document.querySelector('[data-component-id=\"component:part000\"]')"
                ".dispatchEvent(new MouseEvent('dblclick', {bubbles: true}))"
            )
            crumb = "document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent"
            page.wait(f"{READY} && {crumb} === 'part000'")
            assert _arranged(page, design, component) == [component]

            # The way back to the system, and the way back to Explore.
            up = "document.querySelector('#scope-breadcrumbs button').click()"
            assert _arranged(page, up, system) == [system]
            page.evaluate(explore)
            page.wait(f"{READY} && !!document.querySelector('.ak-wb .react-flow__node-card')")
            assert page.evaluate("document.getElementById('mode-explore').ariaPressed") == "true"
    finally:
        process.terminate()
        process.wait(timeout=10)


def test_density_boundary_is_32_and_33() -> None:
    """Diagrams are dashed at 32 relations and solid starting at 33 (AD-4560)."""
    import subprocess

    script = (
        "const esbuild = require('./src/studio/node_modules/esbuild');"
        "const vm = require('node:vm');"
        "const built = esbuild.buildSync({stdin: {contents: "
        "`import assert from 'node:assert/strict';"
        "import {isDenseRelationCount} from './src/studio/src/uml/placement.ts';"
        "assert.equal(isDenseRelationCount(32), false);"
        "assert.equal(isDenseRelationCount(33), true);`,"
        "resolveDir: process.cwd(), loader: 'tsx'},"
        "bundle: true, platform: 'node', format: 'cjs', write: false, logLevel: 'silent'});"
        "vm.runInThisContext(built.outputFiles[0].text);"
    )
    subprocess.run(["node", "-e", script], cwd=Path(__file__).resolve().parents[1], check=True)
