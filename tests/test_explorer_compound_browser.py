# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Use the published hierarchy to draw compound scopes and named ports."""

import json
import sqlite3
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import pytest
from explorer_support import browser

from archkeel.cli.core_explorer_http import _ExplorerServer
from archkeel.explorer_queries import populate
from archkeel.explorer_store import SnapshotIdentity, publish_snapshot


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
                assert page.evaluate("document.querySelectorAll('.map-port-interface').length") == 2
                assert page.evaluate("document.querySelectorAll('.map-part-underlay').length") == 2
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
                    const port = document.querySelector('.map-port-public');
                    const route = document.querySelector('[data-named-port=true] path[marker-end]');
                    const end = route.getPointAtLength(route.getTotalLength())
                        .matrixTransform(route.getScreenCTM());
                    const target = port.getBoundingClientRect();
                    return {
                        components: boxes.map(x => x.querySelector('.uml-name').textContent).sort(),
                        layers: frames.map(x => x.querySelector('strong').textContent),
                        ranks: frames.map(x => x.getBoundingClientRect().top),
                        port: port.textContent,
                        portDistance: Math.hypot(
                            end.x - target.left, end.y - target.y - target.height / 2),
                        portRoutes: [...document.querySelectorAll('[data-named-port=true]')].length,
                        graphEndpoints: [...document.querySelectorAll('.map-edges [data-map-edge]')]
                            .map(x => x.getAttribute('aria-label')),
                    };
                })()""")
                assert layout["components"] == sorted(names)
                assert layout["layers"] == layers
                assert layout["ranks"] == sorted(layout["ranks"], reverse=True)
                assert layout["port"] == "Door:open"
                assert layout["portDistance"] < 10
                assert layout["portRoutes"] == 1
                assert len(layout["graphEndpoints"]) == 1
        finally:
            server.shutdown()
            running.result(timeout=5)
