# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The map keeps its card text readable and its frames apart when the system is large."""

from pathlib import Path

import pytest
from studio_dataset import open_studio, publish, studio, topology

pytestmark = pytest.mark.usefixtures("studio_assets")

# The smallest effective size of a card name, in pixels on the screen. A name is the base size
# times the zoom of the view.
READABLE_PX = 10


@pytest.mark.parametrize("with_gap", [False, True])
def test_flat_discovery_opens_at_system_and_finds_a_language(
    tmp_path: Path, with_gap: bool
) -> None:
    snapshot = publish(
        tmp_path,
        {
            "version": 1,
            "observed_only": True,
            "complete": not with_gap,
            "gaps": ["Missing web project: web/tsconfig.json"] if with_gap else [],
            "components": [],
            "modules": [],
            "edges": [],
            "explorer": [
                {
                    "part": "service",
                    "language": "python",
                    "files": [{"module": f"m{i}", "path": f"src/f{i}.py"} for i in range(8)],
                },
                {
                    "part": "client",
                    "language": "typescript",
                    "files": [{"module": "entry", "path": "web/main.ts"}],
                },
            ],
        },
        verified=False,
    )
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        overview = """document.querySelector('[aria-label="System overview"]')"""
        page.wait(f"{overview} !== null")
        text = page.evaluate(f"{overview}.innerText")
        assert "service" in text and "Python" in text and "Indexed module paths: 8" in text
        assert "client" in text and "TypeScript" in text
        groups = f"{overview}.querySelectorAll('summary strong')"
        assert page.evaluate(f"Array.from({groups}, node => node.textContent)") == [
            "Part · client",
            "Part · service",
        ]
        if with_gap:
            assert "Incomplete scope" in text
            gaps = f"""{overview}.querySelector('[aria-label="Coverage gaps"]')"""
            page.evaluate(f"{gaps}.querySelector('summary').click()")
            page.wait(f"{gaps}.innerText.includes('Missing web project: web/tsconfig.json')")
        else:
            assert "Coverage unknown" in text
        assert page.evaluate("document.querySelector('.ak-focus-card') === null")
        page.evaluate(f"{overview}.querySelector('input').focus()")
        page.send("Input.insertText", text="tYpE")
        page.wait(f"{overview}.querySelector('[role=status]') !== null")
        page.send("Input.insertText", text="Script")
        page.wait(f"{overview}.querySelectorAll('li button').length === 1")
        page.evaluate(f"{overview}.querySelector('li button').click()")
        page.wait("document.querySelector('.ak-focus-card')?.innerText.includes('main.ts')")
        page.evaluate("document.querySelector('.ak-connection-toolbar button').click()")
        page.wait(f"{overview} !== null")


PROBE = """(() => {
  const scale = new DOMMatrix(getComputedStyle(
    document.querySelector('.studio-whiteboard .react-flow__viewport')).transform).a;
  const names = [...document.querySelectorAll('.studio-whiteboard .ak-wb-name')];
  const frames = [...document.querySelectorAll('.studio-whiteboard .react-flow__node-scopeGroup')]
    .map(node => ({ id: node.dataset.id, ...node.getBoundingClientRect().toJSON() }));
  const overlaps = [];
  for (let i = 0; i < frames.length; i++) for (let j = i + 1; j < frames.length; j++) {
    const a = frames[i], b = frames[j];
    const w = Math.min(a.right, b.right) - Math.max(a.left, b.left);
    const h = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
    if (w > 2 && h > 2) overlaps.push([a.id, b.id]);
  }
  // Nothing is cut off from the start: the content begins inside the view. What lies beyond the
  // right or the bottom edge is reached by pan, zoom or the minimap.
  const flow = document.querySelector('.studio-whiteboard .react-flow').getBoundingClientRect();
  const nodes = [...document.querySelectorAll('.studio-whiteboard .react-flow__node')]
    .map(node => node.getBoundingClientRect());
  const startsInside = nodes.length > 0
    && Math.min(...nodes.map(r => r.left)) >= flow.left - 1
    && Math.min(...nodes.map(r => r.top)) >= flow.top - 1;
  const fitsWhole = nodes.length > 0
    && Math.max(...nodes.map(r => r.right)) <= flow.right + 1
    && Math.max(...nodes.map(r => r.bottom)) <= flow.bottom + 1;
  return {
    startsInside, fitsWhole,
    scale, cards: names.length, frames: frames.length, overlaps,
    smallest: Math.min(...names.map(n => parseFloat(getComputedStyle(n).fontSize) * scale)),
  };
})()"""


def test_a_large_system_map_keeps_card_text_readable_and_frames_apart(tmp_path: Path) -> None:
    snapshot = publish(tmp_path, topology(["Top", "Mid", "Low"], 12))
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        part = "document.querySelector('[data-id=\"part:main\"] .ak-wb-card-button')"
        page.wait(part + " !== null")
        page.evaluate(part + ".focus()")
        page.press("Enter")
        page.wait("document.querySelectorAll('.studio-whiteboard .ak-wb-name').length > 20")
        page.wait("new Promise(resolve => setTimeout(() => resolve(true), 1500))")
        view = page.evaluate(PROBE)
        print("VIEW", view, flush=True)
        assert view["frames"] >= 3 and view["cards"] >= 3, view
        assert page.evaluate(
            "[...document.querySelectorAll('.ak-wb-group')].every(g => "
            "getComputedStyle(g).backgroundColor !== 'rgba(0, 0, 0, 0)')"
        )
        assert view["overlaps"] == [], view
        assert view["smallest"] >= READABLE_PX, view
        # The scope is larger than the view at the readable zoom. The view starts at its top-left.
        assert not view["fitsWhole"], view
        assert view["startsInside"], view


def test_facets_restore_their_own_viewport(tmp_path: Path) -> None:
    snapshot = publish(tmp_path, topology(["Top", "Low"], 3))
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        page.wait("document.querySelector('[data-id=\"part:main\"] .ak-wb-card-button') !== null")
        page.evaluate(
            "document.querySelector('[data-id=\"part:main\"] .ak-wb-card-button')"
            ".dispatchEvent(new MouseEvent('dblclick', {bubbles: true}))"
        )
        page.wait("document.querySelectorAll('.studio-whiteboard .ak-wb-name').length >= 6")
        page.facet("structure")
        page.wait("document.querySelector('#map-facets select').value === 'structure'")
        page.wait("new Promise(resolve => setTimeout(() => resolve(true), 500))")
        zoom = (
            "new DOMMatrix(getComputedStyle("
            "document.querySelector('.react-flow__viewport')).transform).a"
        )
        initial = page.evaluate(zoom)
        page.evaluate("document.querySelector('[aria-label=\"Zoom In\"]').click()")
        page.wait(f"{zoom} > {initial} + 0.01")
        structure = page.evaluate(zoom)
        page.facet("declared")
        page.wait("document.querySelector('#map-facets select')?.value === 'declared'")
        page.wait(f"Math.abs({zoom} - {structure}) > 0.01")
        declared_initial = page.evaluate(zoom)
        assert declared_initial >= 0.8
        page.evaluate("document.querySelector('[aria-label=\"Zoom In\"]').click()")
        page.wait(f"{zoom} > {declared_initial} + 0.01")
        declared = page.evaluate(zoom)
        edges = "[...document.querySelectorAll('.react-flow__edge')].map(e => e.dataset.id).sort()"
        page.wait(f"{edges}.length > 0")
        drawn = page.evaluate(edges)
        items = "document.querySelector('.ak-scope-views button:last-child')"
        page.evaluate(f"{items}.click()")
        page.wait("document.querySelector('.ak-inventory') !== null")
        assert page.evaluate("document.querySelector('.ak-wb-stage') === null")
        page.evaluate("document.querySelector('.ak-scope-views button:first-child').click()")
        page.wait("document.querySelector('.ak-inventory') === null")
        page.wait(f"Math.abs({zoom} - {declared}) < 0.001")
        assert page.evaluate(edges) == drawn
        page.facet("structure")
        page.wait(f"Math.abs({zoom} - {structure}) < 0.001")
        page.facet("declared")
        page.wait(f"Math.abs({zoom} - {declared}) < 0.001")
