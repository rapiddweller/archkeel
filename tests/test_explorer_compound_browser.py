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

from archkeel.cli.core_explorer_http import _ExplorerServer
from archkeel.explorer_queries import populate
from archkeel.explorer_store import SnapshotIdentity, open_snapshot, publish_snapshot


@pytest.mark.parametrize(
    "layers",
    [[], ["Hazel", "Cedar"], ["Workroom", "Workshop", "Depot", "Street", "Garden"]],
)
def test_compound_diagram_follows_published_layers(tmp_path: Path, layers: list[str]) -> None:
    """Render two, five, and zero layer underlays without fixture-specific layout."""
    snapshot = tmp_path / "compound.sqlite"
    names = ["Bell", "Latch", "Handle", "Door", "Hinge"][: max(2, len(layers))]
    topology = {
        "version": 1,
        "system_parts": [{"id": name, "title": name} for name in ("annex", "tower")],
        "layers": [{"part": "annex", "layers": layers}] if layers else [],
        "components": [
            {
                "id": name,
                "name": name,
                "part": "annex",
                "parent": None,
                "layer": layers[i] if layers else "unpublished",
                "public": ["Door:open"] if i == 0 else [],
            }
            for i, name in enumerate(names)
        ],
        "requires": [{"source": names[1], "target": "Bell", "through": ["Door:open"]}],
        "interfaces": [{"id": "courier", "title": "Courier", "source": "tower", "target": "annex"}],
        "modules": [],
        "edges": [],
    }

    def build(db: sqlite3.Connection) -> None:
        populate(db, topology, tmp_path)
        db.execute("CREATE TABLE frame(document TEXT NOT NULL)")
        db.execute("INSERT INTO frame VALUES (?)", (json.dumps({"topology": topology}),))

    publish_snapshot(snapshot, SnapshotIdentity("rev", "contract", "tree"), build, "UNKNOWN")
    with _ExplorerServer(snapshot, tmp_path, None, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            with browser(tmp_path / "profile") as page:
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait("document.querySelector('#notice').dataset.scopeState === 'complete'")
                assert (
                    page.evaluate("document.querySelectorAll('.tile-part .map-port-group').length")
                    == 2
                )
                page.evaluate(
                    """document.querySelector('.map-plane [data-element="part:annex"]')
                    .dispatchEvent(new MouseEvent('dblclick',{bubbles:true}))"""
                )
                page.wait(
                    "document.querySelector('.map-scope-underlay h2')?.textContent === 'annex'"
                )
                layout = page.evaluate("""(() => {
                    const scene = document.querySelector('.map-scope-underlay');
                    const boxes = [...scene.querySelectorAll('[data-uml-kind=component]')];
                    const frames = [...document.querySelectorAll('.map-group.layer')];
                    const port = document.querySelector('.map-port-group');
                    return {
                        components: boxes.map(x => x.querySelector('.uml-name').textContent).sort(),
                        layers: frames.map(x => x.getAttribute('aria-label')),
                        ranks: frames.map(x => x.getBoundingClientRect().top),
                        port: port.textContent,
                    };
                })()""")
                assert layout["components"] == sorted(names)
                assert layout["layers"] == list(reversed(layers))
                assert layout["ranks"] == sorted(layout["ranks"])
                assert layout["port"] == "1 public"
                assert page.evaluate(
                    "!document.querySelector('.map-plane').textContent.includes('Door:open')"
                )
                page.evaluate("document.querySelector('.map-port-group').click()")
                page.wait("document.querySelector('#details button').textContent === 'Door:open'")
        finally:
            server.shutdown()
            running.result(timeout=5)


def test_all_reference_scopes_fit_at_1440_by_900(tmp_path: Path) -> None:
    """Set ARCHKEEL_STUDIO_REFERENCE_SNAPSHOT to test a real published snapshot."""
    reference = os.getenv("ARCHKEEL_STUDIO_REFERENCE_SNAPSHOT")
    if reference is None:
        pytest.skip("Set ARCHKEEL_STUDIO_REFERENCE_SNAPSHOT to the reference snapshot")
    snapshot = Path(reference)
    with open_snapshot(snapshot) as db:
        root = Path(db.execute("SELECT root FROM analysis").fetchone()[0])
        elements = db.execute(
            "SELECT id,kind,name FROM element "
            "WHERE kind IN ('part','layer','component') ORDER BY id"
        ).fetchall()
    assert elements
    with _ExplorerServer(snapshot, root, None, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            with browser(tmp_path / "profile", width=1440, height=900) as page:
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait("document.querySelector('#notice').dataset.scopeState === 'complete'")
                page.evaluate("""Promise.all([
                    import('/explorer-navigation.js'), import('/explorer-map-view.js'),
                    import('/explorer-map-layout.js'),
                ]).then(([{createNavigation}, {mapView}, {inspector}]) => {
                    const done = async () => {};
                    const {showScope} = createNavigation({open:done, select:done, showEvidence:done,
                        showAggregates:done, showRelationList:done, drawArrows:done}, done);
                    window.fitScope = async (item) => {
                        if (mapView.response?.parent !== item.id) inspector(true);
                        await showScope([item]);
                        await new Promise(r => requestAnimationFrame(r));
                        const plane = document.querySelector('.map-plane');
                        const viewport = document.querySelector('#viewport');
                        const room = viewport.getBoundingClientRect();
                        const b = plane.getBoundingClientRect();
                        const status = document.getElementById('notice').dataset.scopeState;
                        return {
                            parent: mapView.response?.parent,
                            zoom: parseFloat(plane.style.zoom),
                            within: b.left >= room.left - 1 && b.right <= room.right + 1
                                && b.top >= room.top - 1 && b.bottom <= room.bottom + 1,
                            bounded: plane.offsetWidth <= 2 * room.width
                                && plane.offsetHeight <= 2 * room.height,
                            layers: mapView.response?.groups.filter(g => g.kind === 'layer'),
                            complete: status === 'complete',
                        };
                    };
                })""")
                queue = [dict(id=key, kind=kind, name=name) for key, kind, name in elements]
                queue.insert(0, {"id": "system", "kind": "system", "name": "System"})
                seen = set()
                minimum_zoom = float("inf")
                for item in queue:
                    if item["id"] in seen:
                        continue
                    seen.add(item["id"])
                    result = page.evaluate(f"window.fitScope({json.dumps(item)})")
                    assert result["complete"] and result["parent"] == item["id"], (item, result)
                    assert result["zoom"] >= 0.70 and result["within"] and result["bounded"], (
                        item,
                        result,
                    )
                    minimum_zoom = min(minimum_zoom, result["zoom"])
                    queue.extend(result["layers"])
                assert len(seen) > len(elements)
                print(f"Chrome fit passed for {len(seen)} scopes; minimum zoom {minimum_zoom:.1%}")
        finally:
            server.shutdown()
            running.result(timeout=5)
