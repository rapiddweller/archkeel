# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Use the published hierarchy to draw compound scopes and named ports."""

import json
import os
import sqlite3
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import pytest
from explorer_support import browser
from studio_dataset import (
    READY,
    _new_studio_store,
    assert_scope_shows_reply_for,
    layered_snapshot,
    open_scope,
    open_studio,
    record_map_replies,
)

from archkeel.explorer.http.server import StudioServer
from archkeel.explorer.query.dispatch import query
from archkeel.explorer.snapshot.store import open_snapshot

# The readable zoom of the map fit (`MapDiagram.tsx`): names stay near 10 px.
READABLE_ZOOM = 0.79

pytestmark = pytest.mark.usefixtures("studio_assets")


@pytest.mark.parametrize(
    ("declared", "labels"),
    [
        ([], None),
        ([], ["Hazel", "Cedar"]),
        (["Hazel", "Cedar"], ["Hazel", "Cedar"]),
        (["Workroom", "Workshop", "Depot", "Street", "Garden"], None),
    ],
    ids=["absent", "named-unranked", "ranked-two", "ranked-five"],
)
def test_compound_diagram_follows_published_layers(
    tmp_path: Path, declared: list[str], labels: list[str] | None, native_schema: str
) -> None:
    """Draw a published layer name as a group. Invent no group for an absent layer and no rank."""
    published = labels or declared
    names = ["Bell", "Latch", "Handle", "Door", "Hinge"][: max(2, len(published))]
    snapshot = tmp_path / "compound.sqlite"
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'part','system',?)",
            [(f"part:{name}", name, json.dumps({"title": name})) for name in ("annex", "tower")],
        )
        if declared:
            db.execute(
                "INSERT INTO declared_layers(seq,part,layers_json,body_json) "
                "VALUES (0,'annex',?,?)",
                (json.dumps(declared), json.dumps({"part": "annex", "layers": declared})),
            )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,part,layer,body) "
            "VALUES (?,?,'component','part:annex','annex',?,?)",
            [
                (
                    f"component:{name}",
                    name,
                    published[i] if published else None,
                    json.dumps({"public": ["Door:open"] if i == 0 else []}),
                )
                for i, name in enumerate(names)
            ],
        )
        db.executemany(
            "INSERT INTO relation(id,source,target,kind,resolution,body) "
            "VALUES (?,?,?,?,'declared',?)",
            [
                (
                    "courier",
                    "part:tower",
                    "part:annex",
                    "interface",
                    '{"id":"courier","title":"Courier"}',
                ),
                (
                    "requires",
                    f"component:{names[1]}",
                    "component:Bell",
                    "requires",
                    '{"through":["Door:open"]}',
                ),
            ],
        )
        db.execute(
            "INSERT INTO system_map_edge(seq,source,target,kind,resolution,count,"
            "aggregate,relation_id,aggregate_id) "
            "VALUES (0,'part:tower','part:annex','interface','declared',1,0,'courier','')"
        )
    with StudioServer(snapshot, tmp_path, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            with browser(tmp_path / "profile") as page:
                record_map_replies(page)
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                courier = "document.querySelector('.react-flow__edge[aria-label*=Courier]')"
                page.facet("interfaces")
                page.wait(courier + " !== null")
                # The old tile drew two port groups, one at each end of the interface. Studio draws
                # one edge that names both ends.
                labels = page.evaluate(
                    "[...document.querySelectorAll('.react-flow__edge[aria-label*=Courier]')]"
                    ".map(edge => edge.getAttribute('aria-label'))"
                )
                assert len(labels) == 1 and "tower" in labels[0] and "annex" in labels[0], labels
                # The interface runs from its source (tower) to its target (annex): the path starts
                # on the tower card and ends on the annex card.
                ends = page.evaluate(
                    """(() => {
                    const path = document.querySelector(
                        '.react-flow__edge[aria-label*=Courier] .react-flow__edge-path');
                    const at = length => {
                        const point = path.getPointAtLength(length);
                        return new DOMPoint(point.x, point.y).matrixTransform(path.getScreenCTM());
                    };
                    const on = (id, point) => {
                        const r = document.querySelector(`[data-id="${id}"].react-flow__node`)
                            .getBoundingClientRect();
                        return point.x >= r.left - 8 && point.x <= r.right + 8
                            && point.y >= r.top - 8 && point.y <= r.bottom + 8;
                    };
                    return {
                        starts_on_tower: on('part:tower', at(0)),
                        ends_on_annex: on('part:annex', at(path.getTotalLength())),
                        // The ends that React Flow got for this edge.
                        source: path.dataset.source,
                        target: path.dataset.target,
                    };
                })()"""
                )
                assert ends == {
                    "starts_on_tower": True,
                    "ends_on_annex": True,
                    "source": "part:tower",
                    "target": "part:annex",
                }, ends
                assert labels[0].index("tower") < labels[0].index("annex"), labels
                page.facet("structure")
                open_scope(page, "part:annex", "annex")
                assert_scope_shows_reply_for(page, "part:annex")
                bell = """document.querySelector('.react-flow__node[data-id="component:Bell"]')"""
                page.wait(bell + " !== null")
                layout = page.evaluate("""(() => {
                    const boxes = [...document.querySelectorAll('.react-flow__node-card')];
                    const frames = [...document.querySelectorAll('.react-flow__node-scopeGroup')];
                    const port = document.querySelector('[data-id="component:Bell"]');
                    return {
                        components: boxes.map(
                            x => x.querySelector('.ak-wb-name').textContent).sort(),
                        layers: frames.map(x => x.querySelector('.ak-wb-name').textContent),
                        ranks: frames.map(x => x.getBoundingClientRect().top),
                        port: port.querySelector('.ak-wb-compartment')?.textContent,
                    };
                })()""")
                assert layout["components"] == sorted(names)
                if declared:
                    assert layout["layers"] == list(reversed(declared))
                else:
                    # No declared order: the published names are drawn without a rank.
                    assert sorted(layout["layers"]) == sorted(set(published))
                assert layout["ranks"] == sorted(layout["ranks"])
                assert layout["port"].startswith(
                    "1 public · 0 direct · 0 subtree · 0 subcomponents"
                )
                assert page.evaluate(bell + ".querySelector('.ak-public-preview').innerText") == (
                    "Door:open"
                )
                page.select_map_card(bell)
                # The inspector closes its sections; innerText skips closed content.
                page.wait("document.querySelector('#selection-details details') !== null")
                page.evaluate(
                    "document.querySelectorAll('#selection-details details')"
                    ".forEach(section => { section.open = true; })"
                )
                page.wait(
                    "document.querySelector('#selection-details').innerText.includes('Door:open')"
                )
        finally:
            server.shutdown()
            running.result(timeout=5)


def test_all_reference_scopes_fit_at_1440_by_900(tmp_path: Path, native_schema: str) -> None:
    """Every scope shows from its start. A real snapshot can replace the generated one.

    Set ARCHKEEL_STUDIO_REFERENCE_SNAPSHOT for it. Without it the test builds a three-layer system
    that is larger than the view, so the test never skips.
    """
    reference = os.getenv("ARCHKEEL_STUDIO_REFERENCE_SNAPSHOT")
    snapshot = (
        Path(reference)
        if reference is not None
        else layered_snapshot(tmp_path, native_schema, ["Top", "Mid", "Low"], 12)
    )
    with open_snapshot(snapshot) as db:
        root = Path(db.execute("SELECT root FROM snapshot_meta WHERE complete=1").fetchone()[0])
        elements = {
            key
            for (key,) in db.execute(
                "SELECT id FROM element WHERE kind IN ('part','layer','component')"
            )
        }
    assert elements
    with StudioServer(snapshot, root, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            with browser(tmp_path / "profile", width=1440, height=900) as page:
                record_map_replies(page)
                open_studio(page, f"http://127.0.0.1:{server.server_port}/")
                zooms = {}

                def check_scope(path: tuple[tuple[str, str], ...], kind: str) -> None:
                    key = path[-1][0] if path else "system"
                    if key in zooms:
                        return
                    if path:
                        page.evaluate("document.getElementById('mode-explore').click()")
                        page.wait(
                            f"{READY} && document.querySelector('#scope-breadcrumbs "
                            "[aria-current]')?.textContent === 'System'"
                        )
                        for item_id, title in path:
                            open_scope(page, item_id, title)
                    page.wait(
                        "document.querySelector('.studio-whiteboard .react-flow__node, "
                        ".ak-wb-stage .ak-wb-state:not([role])') !== null"
                    )
                    result = page.evaluate("""new Promise(resolve => requestAnimationFrame(() =>
                      requestAnimationFrame(() => {
                        const flow = document.querySelector('.studio-whiteboard .react-flow');
                        if (!flow) return resolve({canvas: false});
                        const room = flow.getBoundingClientRect();
                        const viewport = flow.querySelector('.react-flow__viewport');
                        const zoom = new DOMMatrix(getComputedStyle(viewport).transform).a;
                        const boxes = [...flow.querySelectorAll(
                          '.react-flow__node, .react-flow__edge-path')].map(e =>
                            e.getBoundingClientRect());
                        if (!boxes.length) return resolve({canvas: false});
                        const left = Math.min(...boxes.map(r => r.left));
                        const right = Math.max(...boxes.map(r => r.right));
                        const top = Math.min(...boxes.map(r => r.top));
                        const bottom = Math.max(...boxes.map(r => r.bottom));
                        resolve({canvas: true, zoom,
                          // The content begins inside the view. It is whole in the view, or the
                          // zoom is the readable one and the rest is reached by pan and zoom.
                          starts: left >= room.left - 1 && top >= room.top - 1,
                          within: left >= room.left - 1 && right <= room.right + 1 &&
                            top >= room.top - 1 && bottom <= room.bottom + 1,
                          controls: flow.querySelector('.react-flow__controls') !== null});
                      })))""")
                    assert_scope_shows_reply_for(page, key)
                    # The old test read `complete` and the parent of the reply. Studio shows both:
                    # the scope is complete and the breadcrumb ends at the opened scope.
                    assert page.evaluate(READY), key
                    current = page.evaluate(
                        "document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent"
                    )
                    assert current == (path[-1][1] if path else "System"), (key, current)
                    reply = page.evaluate("window.mapReplies.at(-1)")
                    if reply["inside"]:
                        # The scope has content: a canvas must show it. None or an empty one fails.
                        assert result["canvas"], (key, reply)
                        assert result["starts"], (key, result)
                        assert result["within"] or result["zoom"] >= READABLE_ZOOM, (key, result)
                        # What lies outside the view is reached with the zoom and pan controls.
                        assert result["controls"], (key, result)
                        zooms[key] = result["zoom"]
                    else:
                        # A scope with nothing inside says so. It is not counted as a fitted scope.
                        empty = "document.querySelector('.studio-whiteboard .ak-wb-state') !== null"
                        assert page.evaluate(empty), (key, reply)
                        zooms[key] = None
                    args = {
                        "parent": key,
                        "view": "components" if kind in ("system", "part") else "contents",
                    }
                    while True:
                        published = query(snapshot, root, "map", args)
                        for item in (*published["groups"], *published["items"]):
                            if (
                                item["id"] in zooms
                                or item.get("parent") != key
                                or item["kind"] not in ("part", "layer", "component")
                            ):
                                continue
                            name = item.get("display_name", item["name"])
                            check_scope((*path, (item["id"], name)), item["kind"])
                        if published["next_cursor"] is None:
                            break
                        args["cursor"] = published["next_cursor"]

                check_scope((), "system")
                assert elements <= zooms.keys()
                assert len(zooms) > len(elements)
                fitted = [zoom for zoom in zooms.values() if zoom is not None]
                assert fitted, "no scope with content was fitted"
                print(f"Chrome fit: {len(fitted)} scopes, minimum zoom {min(fitted):.1%}")
        finally:
            server.shutdown()
            running.result(timeout=5)
