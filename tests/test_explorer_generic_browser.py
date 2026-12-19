# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""One Studio code path draws any published dataset, whatever its layers and size."""

import json
import sqlite3
from collections.abc import Sequence
from pathlib import Path

import pytest
from explorer_support import Browser
from studio_dataset import _new_studio_store, layered_snapshot, open_scope, open_studio, studio

pytestmark = pytest.mark.usefixtures("studio_assets")

READABLE_ZOOM = 0.79  # The fit floor of MapDiagram.tsx, with a margin for rounding.
DATASETS = {
    "two-layers": dict(layers=["Hazel", "Cedar"], per_layer=3),
    "five-layers": dict(layers=["Workroom", "Workshop", "Depot", "Street", "Garden"], per_layer=2),
    "no-layers-no-contract": dict(layers=[], per_layer=6, requires=False),
    "eighty-components": dict(layers=["Roof", "Wall", "Floor", "Cellar"], per_layer=20),
}

REACT_GEOMETRY = """(relations => {
  const flow = document.querySelector('.studio-whiteboard .react-flow');
  const viewport = flow.querySelector('.react-flow__viewport');
  const room = flow.getBoundingClientRect();
  const frame = viewport.getBoundingClientRect();
  const zoom = new DOMMatrix(getComputedStyle(viewport).transform).a;
  const rel = (r) => {
    const round = n => Math.round(n * 100) / 100;
    return {left: round((r.left - frame.left) / zoom), right: round((r.right - frame.left) / zoom),
      top: round((r.top - frame.top) / zoom), bottom: round((r.bottom - frame.top) / zoom)};
  };
  const boxes = selector => [...flow.querySelectorAll(selector)];
  const tiles = boxes('.react-flow__node-card').map(
    node => ({id: node.dataset.id, ...rel(node.getBoundingClientRect())}));
  const groups = boxes('.react-flow__node-scopeGroup');
  const frames = groups.map(node => ({id: node.dataset.id, ...rel(node.getBoundingClientRect())}));
  const edges = boxes('.react-flow__edge').map(node => {
    // A bundle ID identifies a drawn line between groups, not a published relation.
    const relation = relations[node.dataset.id];
    const path = node.querySelector('.react-flow__edge-path');
    const start = path.getPointAtLength(0);
    const end = path.getPointAtLength(path.getTotalLength());
    return {from: relation?.source, to: relation?.target,
      start: [start.x, start.y], end: [end.x, end.y],
      path: path.getAttribute('d'), hasMarker: path.hasAttribute('marker-end'),
      bounds: rel(path.getBoundingClientRect())};
  });
  const labels = boxes('.ak-wb-name').map(
    (node) => ({text: node.textContent.trim(),
      cut: node.scrollWidth > node.clientWidth + 1, ...rel(node.getBoundingClientRect())}));
  const borders = groups.map(node => getComputedStyle(node).borderTopWidth);
  const within = boxes('.react-flow__node, .react-flow__edge-path').every(node => {
    const rect = node.getBoundingClientRect();
    return rect.left >= room.left - 1 && rect.right <= room.right + 1
      && rect.top >= room.top - 1 && rect.bottom <= room.bottom + 1;
  });
  const groupOpeners = groups.filter(node => node.querySelector('.ak-card-open')).length;
  return {zoom, tiles, frames, edges, labels, borders, within, groupOpeners,
    layers: groups.map(node => node.querySelector('.ak-wb-name').textContent)};
})"""


def overlap(a: dict, b: dict) -> bool:
    return (
        a["left"] < b["right"] - 1
        and b["left"] < a["right"] - 1
        and (a["top"] < b["bottom"] - 1 and b["top"] < a["bottom"] - 1)
    )


def distance_to_border(point: Sequence[float], box: dict) -> float:
    x, y = point
    outside_x = max(box["left"] - x, 0, x - box["right"])
    outside_y = max(box["top"] - y, 0, y - box["bottom"])
    if outside_x or outside_y:
        return (outside_x**2 + outside_y**2) ** 0.5
    return min(x - box["left"], box["right"] - x, y - box["top"], box["bottom"] - y)


def measure_diagram(page: Browser, parent: str) -> dict:
    published = page.evaluate(
        "fetch('/api/v1/map?' + new URLSearchParams("
        f"{{parent: {json.dumps(parent)}, view: 'components', limit: '200'}}))"
        ".then(r => r.json())"
    )
    relations = {edge["id"]: edge for edge in published["edges"]}
    page.wait("!!document.querySelector('.studio-whiteboard .react-flow__node')")
    page.evaluate("new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))")
    return page.evaluate(f"{REACT_GEOMETRY}({json.dumps(relations)})")


def measure(tmp_path: Path, native_schema: str, name: str, facet: str | None = None) -> dict:
    snapshot = layered_snapshot(tmp_path, native_schema, **DATASETS[name])
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        open_scope(page, "part:main", "main")
        if facet:
            page.facet(facet)
        return measure_diagram(page, "part:main")


@pytest.mark.parametrize("name", DATASETS)
def test_any_dataset_fits_without_overlap_or_cut_labels(
    tmp_path: Path, name: str, native_schema: str
) -> None:
    result = measure(tmp_path, native_schema, name)
    # A fit stops at the readable zoom; what lies outside is reached with pan and zoom.
    assert result["within"] or result["zoom"] >= READABLE_ZOOM, result["zoom"]
    for index, tile in enumerate(result["tiles"]):
        assert not any(overlap(tile, other) for other in result["tiles"][index + 1 :]), tile["id"]
    assert [label["text"] for label in result["labels"] if label["cut"]] == []
    widths = {round(frame["right"] - frame["left"]) for frame in result["frames"]}
    assert len(widths) <= 1, widths  # every band is as wide as its container
    # A border would shift the children of a group away from the layout coordinates.
    assert set(result["borders"]) <= {"0px"}
    assert sorted(result["layers"]) == sorted(DATASETS[name]["layers"])


def test_eighty_components_collapse_into_bands(tmp_path: Path, native_schema: str) -> None:
    result = measure(tmp_path, native_schema, "eighty-components")
    assert len(result["frames"]) == 4
    assert result["tiles"] == []
    # A layer is a visual band, not a scope: it offers no Open button (#2533).
    assert result["groupOpeners"] == 0
    assert result["within"] or result["zoom"] >= READABLE_ZOOM, result["zoom"]


@pytest.mark.parametrize("name", ["two-layers", "five-layers"])
def test_arrowheads_end_on_the_tile_border(tmp_path: Path, name: str, native_schema: str) -> None:
    result = measure(tmp_path, native_schema, name, "declared")
    boxes = {tile["id"]: tile for tile in result["tiles"]}
    assert result["edges"]
    for edge in result["edges"]:
        assert edge["hasMarker"], edge
        assert distance_to_border(edge["end"], boxes[edge["to"]]) <= 1, edge
        assert distance_to_border(edge["start"], boxes[edge["from"]]) <= 1, edge


def test_coordinates_are_the_same_in_two_runs(tmp_path: Path, native_schema: str) -> None:
    (tmp_path / "a").mkdir()
    (tmp_path / "b").mkdir()
    first = measure(tmp_path / "a", native_schema, "five-layers", "declared")
    second = measure(tmp_path / "b", native_schema, "five-layers", "declared")
    assert first["edges"]
    assert json.dumps(first, sort_keys=True) == json.dumps(second, sort_keys=True)


def test_outside_scope_opens_with_a_mouse(tmp_path: Path, native_schema: str) -> None:
    snapshot = layered_snapshot(tmp_path, native_schema, ["Hazel"], 1)
    with sqlite3.connect(snapshot) as db:
        db.execute(
            "INSERT INTO element(id,name,kind,parent,body) "
            "VALUES ('part:other','other','part','system','{}')"
        )
        db.execute(
            "INSERT INTO element(id,name,kind,parent,part,body) "
            "VALUES ('component:outside','outside','component','part:other','other','{}')"
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,body) "
            "VALUES ('outside','component:hazel-0','component:outside','requires','declared',?)",
            ('{"origin":"declared","through":[]}',),
        )
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        open_scope(page, "part:main", "main")
        page.facet("declared")
        page.evaluate("document.querySelector('.ak-structure-details').open = true")
        point = page.evaluate("""(() => {
          const r = document.querySelector('.ak-wb-outside summary').getBoundingClientRect();
          return {x: r.x + r.width / 2, y: r.y + r.height / 2};
        })()""")
        for kind in ("mouseMoved", "mousePressed", "mouseReleased"):
            page.send("Input.dispatchMouseEvent", type=kind, **point, button="left", clickCount=1)
        assert page.evaluate("document.querySelector('.ak-wb-outside').open")


def test_interface_route_clears_cards_and_port_badges(tmp_path: Path, native_schema: str) -> None:
    snapshot = tmp_path / "snapshot.sqlite"
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'part','system','{}')",
            [(f"part:{name}", name) for name in ("left", "middle", "right")],
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,body) "
            "VALUES ('link','part:right','part:left','interface','declared','{}')"
        )
        db.execute(
            "INSERT INTO system_map_edge(seq,source,target,kind,resolution,count,aggregate,"
            "relation_id,aggregate_id) VALUES (0,'part:right','part:left','interface',"
            "'declared',1,0,'link','')"
        )
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        page.facet("interfaces")
        page.wait("document.querySelector('.react-flow__edge-path') !== null")
        result = measure_diagram(page, "system")
        [edge] = result["edges"]
        boxes = {tile["id"]: tile for tile in result["tiles"]}
        assert edge["hasMarker"]
        assert (edge["from"], edge["to"]) == ("part:right", "part:left")
        assert distance_to_border(edge["end"], boxes[edge["to"]]) <= 1
        assert distance_to_border(edge["start"], boxes[edge["from"]]) <= 1
        middle = boxes["part:middle"]
        clearance = {
            "left": middle["left"] - 8,
            "right": middle["right"] + 8,
            "top": middle["top"] - 8,
            "bottom": middle["bottom"] + 8,
        }
        assert not overlap(edge["bounds"], clearance)


def _bundle_snapshot(root: Path, native_schema: str, pairs: list[tuple[str, str]]) -> Path:
    snapshot = root / "snapshot.sqlite"
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, native_schema, root, verified=True)
        db.execute(
            "INSERT INTO element(id,name,kind,parent,body) "
            "VALUES ('part:main','main','part','system','{}')"
        )
        db.execute(
            "INSERT INTO declared_layers(seq,part,layers_json,body_json) VALUES (0,'main',?,?)",
            ('["Hazel","Cedar"]', '{"part":"main","layers":["Hazel","Cedar"]}'),
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,part,layer,body) "
            "VALUES (?,?,'component','part:main','main',?,'{}')",
            [
                (f"component:{layer.lower()}-{i}", f"{layer.lower()}-{i}", layer)
                for layer in ("Hazel", "Cedar")
                for i in range(21)
            ],
        )
        db.executemany(
            "INSERT INTO relation(id,source,target,kind,resolution,body) "
            "VALUES (?,?,?,'requires','declared',?)",
            [
                (
                    f"req-{i}",
                    f"component:{source}",
                    f"component:{target}",
                    '{"origin":"declared","through":[]}',
                )
                for i, (source, target) in enumerate(pairs)
            ],
        )
    return snapshot


def test_collapsed_layer_bundle_keeps_every_published_relation(
    tmp_path: Path, native_schema: str
) -> None:
    snapshot = _bundle_snapshot(
        tmp_path, native_schema, [(f"cedar-{i}", f"hazel-{i}") for i in range(21)]
    )
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        open_scope(page, "part:main", "main")
        page.facet("declared")
        edge = "document.querySelector('.react-flow__edge')"
        page.wait(edge + " !== null", timeout=5)
        assert page.evaluate("document.querySelectorAll('.react-flow__edge').length") == 1
        assert "21" in page.evaluate(edge + ".textContent")
        page.evaluate(edge + ".dispatchEvent(new MouseEvent('click', {bubbles: true}))")
        page.inspect_line()
        heading = "document.querySelector('#selection-details h2')?.textContent"
        page.wait(f"{heading} === 'Cedar → Hazel'", timeout=5)
        details = "document.getElementById('selection-details').innerText"
        # EdgeBundle keeps the published component relations behind the single layer edge.
        expected = [f"cedar-{index}" for index in range(21)]
        names = f"({details}.match(/\\bcedar-\\d+\\b/g) ?? [])"
        page.wait(f"new Set({names}).size === 21", timeout=5)
        assert set(page.evaluate(names)) == set(expected)
        assert "hazel-0" in page.evaluate(details)


def test_opposite_layer_bundles_have_separate_paths_and_selections(
    tmp_path: Path, native_schema: str
) -> None:
    snapshot = _bundle_snapshot(
        tmp_path,
        native_schema,
        [
            ("hazel-0", "cedar-0"),
            ("hazel-1", "cedar-1"),
            ("cedar-1", "hazel-1"),
            ("cedar-2", "hazel-2"),
        ],
    )
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        open_scope(page, "part:main", "main")
        page.facet("declared")
        edges = "document.querySelectorAll('.react-flow__edge')"
        page.wait(edges + ".length === 2", timeout=5)
        points = page.evaluate(f"""[...{edges}].map(edge => {{
          const path = edge.querySelector('.react-flow__edge-path');
          const middle = path.getPointAtLength(path.getTotalLength() / 2);
          return [middle.x, middle.y];
        }})""")
        assert points[0] != points[1]
        details = "document.getElementById('selection-details').innerText"
        heading = "document.querySelector('#selection-details h2')?.textContent"
        headings = set()
        # Each direction has its own EdgeBundle and retains only its own relation rows.
        for index in range(2):
            edge = f"{edges}[{index}]"
            page.evaluate(f"{edge}.dispatchEvent(new MouseEvent('click', {{bubbles: true}}))")
            page.wait(f"{edge}.classList.contains('ak-wb-edge-focused')", timeout=5)
            page.inspect_line()
            page.wait(f"{details}.includes('hazel-1') && {details}.includes('cedar-1')", timeout=5)
            text = page.evaluate(details)
            direction = page.evaluate(heading)
            assert ("hazel-0" in text) == ("cedar-0" in text) == (direction == "Hazel → Cedar")
            assert ("hazel-2" in text) == ("cedar-2" in text) == (direction == "Cedar → Hazel")
            headings.add(direction)
        assert headings == {"Hazel → Cedar", "Cedar → Hazel"}
