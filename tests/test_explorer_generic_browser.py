# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""One Studio code path draws any published dataset, whatever its layers and size."""

import json
from pathlib import Path

import pytest
from studio_dataset import open_scope, open_studio, publish, studio, topology

DATASETS = {
    "two-layers": dict(layers=["Hazel", "Cedar"], per_layer=3),
    "five-layers": dict(layers=["Workroom", "Workshop", "Depot", "Street", "Garden"], per_layer=2),
    "no-layers-no-contract": dict(layers=[], per_layer=6, requires=False),
    "eighty-components": dict(layers=["Roof", "Wall", "Floor", "Cellar"], per_layer=20),
}

GEOMETRY = """(() => {
  const plane = document.querySelector('.map-plane');
  const room = document.querySelector('#viewport').getBoundingClientRect();
  const frame = plane.getBoundingClientRect();
  const zoom = frame.width / plane.offsetWidth;
  const rel = (node) => {
    const r = node.getBoundingClientRect();
    return {left: (r.left - frame.left) / zoom, right: (r.right - frame.left) / zoom,
      top: (r.top - frame.top) / zoom, bottom: (r.bottom - frame.top) / zoom};
  };
  const boxes = (selector) => [...plane.querySelectorAll(selector)];
  const tiles = boxes('.map-tile').map(
    (node) => ({id: node.querySelector('[data-element]').dataset.element, ...rel(node)}));
  const frames = boxes('.map-group').map((node) => ({id: node.dataset.group, ...rel(node)}));
  const edges = boxes('.map-edge').map((node) => ({
    from: node.dataset.from, to: node.dataset.to,
    line: node.querySelector('.map-edge-line').getAttribute('d'),
    head: node.querySelector('.map-edge-head').getAttribute('d'),
  }));
  const labels = boxes('.uml-name, .map-band-heading strong, .map-band-heading button').map(
    (node) => ({text: node.textContent.trim(),
      cut: node.scrollWidth > node.clientWidth + 1, ...rel(node)}));
  const borders = boxes('.map-group').map((node) => getComputedStyle(node).borderTopWidth);
  const bounds = plane.getBoundingClientRect();
  return {zoom, tiles, frames, edges, labels, borders,
    within: bounds.left >= room.left - 1 && bounds.right <= room.right + 1
      && bounds.top >= room.top - 1 && bounds.bottom <= room.bottom + 1};
})()"""


def overlap(a: dict, b: dict) -> bool:
    return (
        a["left"] < b["right"] - 1
        and b["left"] < a["right"] - 1
        and (a["top"] < b["bottom"] - 1 and b["top"] < a["bottom"] - 1)
    )


def distance_to_border(point: tuple[float, float], box: dict) -> float:
    x, y = point
    outside_x = max(box["left"] - x, 0, x - box["right"])
    outside_y = max(box["top"] - y, 0, y - box["bottom"])
    if outside_x or outside_y:
        return (outside_x**2 + outside_y**2) ** 0.5
    return min(x - box["left"], box["right"] - x, y - box["top"], box["bottom"] - y)


def tip(path: str) -> tuple[float, float]:
    _, x, y, *_ = path.split()
    return float(x), float(y)


def measure(tmp_path: Path, name: str, facet: str | None = None) -> dict:
    data = topology(**DATASETS[name])
    snapshot = publish(tmp_path, data)
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        open_scope(page, "part:main", "main")
        if facet:
            page.evaluate(f"document.querySelector('[data-facet=\"{facet}\"]').click()")
            page.evaluate("new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))")
        return page.evaluate(GEOMETRY)


@pytest.mark.parametrize("name", DATASETS)
def test_any_dataset_fits_without_overlap_or_cut_labels(tmp_path: Path, name: str) -> None:
    result = measure(tmp_path, name)
    assert result["zoom"] >= 0.70 and result["within"], result["zoom"]
    for index, tile in enumerate(result["tiles"]):
        assert not any(overlap(tile, other) for other in result["tiles"][index + 1 :]), tile["id"]
    assert [label["text"] for label in result["labels"] if label["cut"]] == []
    widths = {round(frame["right"] - frame["left"]) for frame in result["frames"]}
    assert len(widths) <= 1, widths  # every band is as wide as its container
    # A border would shift the children of a group away from the layout coordinates.
    assert set(result["borders"]) <= {"0px"}
    headings = [label for label in result["labels"] if label["text"].startswith("LAYER")]
    assert len(headings) == len(DATASETS[name]["layers"])


def test_eighty_components_collapse_into_bands(tmp_path: Path) -> None:
    result = measure(tmp_path, "eighty-components")
    assert len(result["frames"]) == 4
    assert result["tiles"] == []
    assert result["zoom"] >= 0.70 and result["within"]


@pytest.mark.parametrize("name", ["two-layers", "five-layers"])
def test_arrowheads_end_on_the_tile_border(tmp_path: Path, name: str) -> None:
    result = measure(tmp_path, name, "declared")
    boxes = {tile["id"]: tile for tile in result["tiles"]}
    assert result["edges"]
    for edge in result["edges"]:
        assert distance_to_border(tip(edge["head"]), boxes[edge["to"]]) <= 1, edge
        assert distance_to_border(tip(edge["line"]), boxes[edge["from"]]) <= 1, edge


def test_coordinates_are_the_same_in_two_runs(tmp_path: Path) -> None:
    (tmp_path / "a").mkdir()
    (tmp_path / "b").mkdir()
    first = measure(tmp_path / "a", "five-layers", "declared")
    second = measure(tmp_path / "b", "five-layers", "declared")
    assert first["edges"]
    assert json.dumps(first, sort_keys=True) == json.dumps(second, sort_keys=True)


def test_outside_scope_opens_with_a_mouse(tmp_path: Path) -> None:
    data = topology(["Hazel"], 1)
    data["system_parts"].append({"id": "other", "title": "other"})
    data["components"].append({"id": "outside", "name": "outside", "part": "other", "parent": None})
    data["requires"].append({"source": "hazel-0", "target": "outside", "through": []})
    snapshot = publish(tmp_path, data)
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        open_scope(page, "part:main", "main")
        point = page.evaluate("""(() => {
          const r = document.querySelector('.map-outside-panel summary').getBoundingClientRect();
          return {x: r.x + r.width / 2, y: r.y + r.height / 2};
        })()""")
        for kind in ("mouseMoved", "mousePressed", "mouseReleased"):
            page.send("Input.dispatchMouseEvent", type=kind, **point, button="left", clickCount=1)
        assert page.evaluate("document.querySelector('.map-outside-panel details').open")


def test_interface_route_clears_cards_and_port_badges(tmp_path: Path) -> None:
    data = {
        "version": 1,
        "system_parts": [{"id": name, "title": name} for name in ("left", "middle", "right")],
        "components": [],
        "modules": [],
        "edges": [],
        "interfaces": [{"id": "link", "source": "right", "target": "left"}],
    }
    snapshot = publish(tmp_path, data)
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        page.evaluate("document.querySelector('[data-facet=interfaces]').click()")
        result = page.evaluate(GEOMETRY)
        [edge] = result["edges"]
        boxes = {tile["id"]: tile for tile in result["tiles"]}
        assert distance_to_border(tip(edge["head"]), boxes[edge["to"]]) <= 1
        assert distance_to_border(tip(edge["line"]), boxes[edge["from"]]) <= 1
        points = edge["line"].split()
        assert float(points[5]) >= max(box["bottom"] for box in boxes.values()) + 8


def test_folded_layers_share_a_line_without_losing_relations(tmp_path: Path) -> None:
    snapshot = publish(tmp_path, topology(["Hazel", "Cedar"], 6))
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        open_scope(page, "part:main", "main")
        page.evaluate("document.querySelector('[data-facet=declared]').click()")
        assert page.evaluate("document.querySelectorAll('.map-edge').length") == 1
        assert "5 share a line" in page.evaluate("document.querySelector('#notice').innerText")
        page.evaluate(
            "document.querySelector('.map-edge-hit').dispatchEvent(new MouseEvent('click'))"
        )
        assert page.evaluate("document.querySelector('#details').innerText").count("requires") == 6


def test_folded_opposite_relations_use_separate_lanes_and_keep_all_focuses(tmp_path: Path) -> None:
    data = topology(["Hazel", "Cedar"], 6)
    data["requires"] = [
        {"source": "hazel-0", "target": "cedar-0", "through": []},
        {"source": "hazel-1", "target": "cedar-1", "through": []},
        {"source": "cedar-1", "target": "hazel-1", "through": []},
    ]
    snapshot = publish(tmp_path, data)
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        open_scope(page, "part:main", "main")
        page.evaluate("document.querySelector('[data-facet=declared]').click()")
        edges = page.evaluate(GEOMETRY)["edges"]
        assert len(edges) == 2
        page.evaluate("""[...document.querySelectorAll('.tree-select')]
          .find(node => node.dataset.treeNode === 'component:hazel-1').click()""")
        assert page.evaluate("""!document.querySelector(
          '.map-edge[data-from="component:hazel-0"]').classList.contains('dim')""")
        assert tip(edges[0]["head"])[0] != tip(edges[1]["head"])[0]
        page.evaluate("""[...document.querySelectorAll('.tree-select')]
          .find(node => node.dataset.treeNode === 'component:cedar-1').click()""")
        assert page.evaluate("document.querySelectorAll('.map-edge.dim').length") == 0
        page.evaluate("""[...document.querySelectorAll('.tree-select')]
          .find(node => node.dataset.treeNode === 'component:hazel-2').click()""")
        assert page.evaluate("document.querySelectorAll('.map-edge.dim').length") == 2
