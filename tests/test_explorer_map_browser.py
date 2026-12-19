# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Exercise the progressive map through the localhost browser entry point."""

import hashlib
import json
import sqlite3
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import pytest
from explorer_support import browser
from studio_dataset import READY, _new_studio_store

from archkeel.explorer.http.server import _ExplorerServer
from archkeel.explorer.records.locations import location_reference

pytestmark = pytest.mark.usefixtures("studio_assets")


def _root_edges(db: sqlite3.Connection, rows: list[tuple[str, str, str, str, str, int]]) -> None:
    db.executemany(
        "INSERT INTO system_map_edge(seq,source,target,kind,resolution,count,aggregate,"
        "relation_id,aggregate_id) VALUES (?,?,?,?,?,?,1,?,?)",
        [
            (
                seq,
                source,
                target,
                kind,
                resolution,
                count,
                relation,
                json.dumps(
                    ["system", "components", "", source, target, kind, resolution, False],
                    separators=(",", ":"),
                ),
            )
            for seq, (source, target, relation, kind, resolution, count) in enumerate(rows)
        ],
    )


def _map_nodes(
    db: sqlite3.Connection, components: list[tuple[str, str]], modules: list[tuple[str, str, str]]
) -> None:
    db.executemany(
        "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'component','system','{}')",
        [(f"component:{key}", name) for key, name in components],
    )
    db.executemany(
        "INSERT INTO element(id,name,kind,parent,path,body) VALUES (?,?,'module',?,?,'{}')",
        [(f"module:{name}", name, f"component:{owner}", file) for name, file, owner in modules],
    )


def published_import_fixture(
    root: Path, schema: str, *, model: bool = False, sites: int = 1
) -> Path:
    source = "use b;\n"
    (root / "a.rs").write_text(source)
    (root / "b.rs").write_text("")
    snapshot = root / "imports.sqlite"
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, schema, root, verified=True)
        db.execute("UPDATE verification_summary SET complete=0")
        _map_nodes(db, [("a", "A"), ("b", "B")], [("app.a", "a.rs", "a"), ("app.b", "b.rs", "b")])
        db.execute(
            "INSERT INTO source_file(file_id,path,digest) VALUES (1,'a.rs',?)",
            (hashlib.sha256(source.encode()).hexdigest(),),
        )
        db.execute(
            "INSERT INTO location(loc_id,ref_id,file_id,line) VALUES (1,?,1,1)",
            (location_reference("a.rs", 1),),
        )
        db.executemany(
            "INSERT INTO relation(id,source,target,kind,resolution,fact_id,loc_id,evidence_count,"
            "source_name,target_name,body) "
            "VALUES (?,'module:app.a','module:app.b','import_site','local',"
            "?,1,1,'app.a','app.b',?)",
            [(f"site:{i}", f"I{i}", '{"evidence_class":"FACT"}') for i in range(1, sites + 1)],
        )
        db.executemany(
            "INSERT INTO relation_evidence(relation_id,seq,loc_id,evidence_id) VALUES (?,0,1,?)",
            [(f"site:{i}", f"E{i}") for i in range(1, sites + 1)],
        )
        edges = [("component:a", "component:b", "site:1", "import_site", "local", sites)]
        if model:
            db.execute(
                "INSERT INTO relation(id,source,target,kind,resolution,loc_id,evidence_count,"
                "source_name,target_name,body) "
                "VALUES ('model','module:app.a','module:app.b','import','resolved',"
                "1,1,'app.a','app.b',?)",
                ('{"facts":[{"id":"SITE-1"}]}',),
            )
            db.execute(
                "INSERT INTO relation_evidence(relation_id,seq,loc_id,evidence_id) "
                "VALUES ('model',0,1,'M1')"
            )
            edges.append(("component:a", "component:b", "model", "import", "resolved", 1))
        _root_edges(db, edges)
    return snapshot


def test_static_import_remains_reachable_from_a_tile(tmp_path: Path, native_schema: str) -> None:
    snapshot = published_import_fixture(tmp_path, native_schema)
    with _ExplorerServer(snapshot, tmp_path, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            with browser(tmp_path / "profile") as page:
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait(READY)
                tile = "document.querySelector('.react-flow__node[data-id=\"component:a\"] button')"
                page.wait(tile + " !== null")
                page.select_map_card(tile)
                page.wait(
                    "document.querySelector('#selection-details')?.textContent"
                    ".includes('Outgoing Import · observed, static × 1')"
                )
                inspector = "document.querySelector('.inspector')"
                warning = "Unknown: Coverage is incomplete or not published."
                assert page.evaluate(f"{inspector}.textContent").count(warning) == 1
                page.evaluate(
                    f"[...{inspector}.querySelectorAll('summary')]"
                    ".find(s => s.textContent.startsWith('Observed imports')).click()"
                )
                page.evaluate(
                    "[...document.querySelectorAll('.inspector-connections > summary')]"
                    ".find(e => e.textContent.includes('Outgoing Import · observed, static'))"
                    ".click()"
                )
                relation = (
                    "[...document.querySelectorAll('.inspector-relation > summary')]"
                    ".find(row => row.textContent.includes('app.a'))"
                )
                page.wait(relation + " !== undefined")
                page.evaluate(relation + ".click()")
                page.wait(
                    "document.querySelector('#selection-details').textContent.includes('a.rs:1')"
                )
        finally:
            server.shutdown()
            running.result(timeout=5)


def test_overlapping_import_origins_keep_separate_evidence(
    tmp_path: Path, native_schema: str
) -> None:
    snapshot = published_import_fixture(tmp_path, native_schema, model=True, sites=2)
    with _ExplorerServer(snapshot, tmp_path, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            with browser(tmp_path / "profile") as page:
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait(READY)
                tile = "document.querySelector('.react-flow__node[data-id=\"component:a\"] button')"
                page.wait(tile + " !== null")
                page.select_map_card(tile)
                page.wait(
                    "document.querySelector('#selection-details')?.textContent"
                    ".includes('Outgoing Import · observed, static × 2')"
                )
                assert page.evaluate(
                    "document.querySelector('#selection-details').textContent"
                    ".includes('Outgoing Import × 1')"
                )
                page.evaluate(
                    "[...document.querySelectorAll('.inspector-connections > summary')]"
                    ".find(e => e.textContent.includes('Outgoing Import · observed, static'))"
                    ".click()"
                )
                relations = (
                    "[...document.querySelectorAll('.inspector-relation > summary')]"
                    ".filter(row => row.textContent.includes('app.a'))"
                )
                page.wait(relations + ".length === 2")
                page.evaluate(relations + "[0].click()")
                page.wait(
                    "document.querySelector('#selection-details').textContent.includes('a.rs:1')"
                )
        finally:
            server.shutdown()
            running.result(timeout=5)


@pytest.mark.parametrize(("width", "height"), [(1440, 900), (3440, 1440)])
def test_map_keeps_ports_and_keyboard_navigation_available(
    tmp_path: Path, width: int, height: int, native_schema: str
) -> None:
    snapshot = tmp_path / "sample.sqlite"
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=False)
        _map_nodes(
            db,
            [("entry", "Entry"), ("data", "Data")],
            [(f"app.entry.{i}", f"entry{i}.py", "entry") for i in range(40)],
        )
        db.execute(
            "UPDATE element SET body=? WHERE id='component:entry'",
            ('{"public":["app.entry.start"]}',),
        )
        db.execute(
            "INSERT INTO element(id,name,kind,parent,body) "
            "VALUES ('definition:run','app.entry.0.run','function','module:app.entry.0',?)",
            ('{"display_name":"run","module":"app.entry.0"}',),
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,count,body) "
            "VALUES ('entry:import','component:entry','component:data',"
            "'import','resolved',NULL,'{}')"
        )
        db.execute(
            "INSERT INTO system_map_edge(seq,source,target,kind,resolution,count,aggregate,"
            "relation_id,aggregate_id) "
            "VALUES (0,'component:entry','component:data','import','resolved',"
            "1,0,'entry:import','')"
        )
    with _ExplorerServer(snapshot, tmp_path, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            with browser(tmp_path / "profile", width=width, height=height) as page:
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait("document.querySelectorAll('.ak-wb-card').length === 2")
                assert page.evaluate("document.querySelectorAll('.ak-wb-card').length") == 2
                entry = "document.querySelector('[data-id=\"component:entry\"] .ak-wb-card-button')"
                assert "1 observed pub" in page.evaluate(entry + ".textContent")
                assert "app.entry.start" not in page.evaluate(entry + ".textContent")
                page.select_map_card(entry)
                page.wait(
                    "document.querySelector('#selection-details').textContent"
                    ".includes('app.entry.start')"
                )
                page.evaluate(entry + ".focus()")
                page.press("Enter")
                page.wait("document.querySelectorAll('.ak-file-nav button').length === 40")
                page.wait("document.querySelector('.ak-focus-card') !== null")
                assert (
                    page.evaluate("document.querySelectorAll('.react-flow__node-card').length") <= 4
                )
                assert page.evaluate("document.querySelectorAll('.react-flow__edge').length") == 0
                page.show_module_cards()
                page.wait("document.querySelectorAll('.ak-inventory-item').length === 40")
                row = """document.querySelector('li[data-id="module:app.entry.0"]')"""
                module = row + ".querySelector('.ak-inventory-item')"
                page.evaluate(module + ".focus()")
                page.press(" ")
                page.wait(
                    "document.querySelector('#selection-details h2')?.textContent === 'app.entry.0'"
                )
                assert "entry0.py" in page.evaluate(
                    "document.querySelector('#selection-details').innerText"
                )
                assert page.evaluate(module + ".getAttribute('aria-pressed')") == "true"
                # A selected module does not move the scope: the breadcrumb stays on the entry.
                assert (
                    page.evaluate(
                        "document.querySelector('#scope-breadcrumbs [aria-current]').textContent"
                    )
                    == "Entry"
                )
                page.evaluate(row + ".querySelector('.ak-inventory-open').focus()")
                page.press("Enter")
                page.wait("document.querySelector('.ak-wb-card [aria-label$=function]') !== null")
                assert "run" in page.evaluate(
                    "document.querySelector('.studio-whiteboard').innerText"
                )
                page.evaluate("document.querySelector('#scope-breadcrumbs button').click()")
                page.wait(entry + " !== null")
                assert page.evaluate(row + " === null")
        finally:
            server.shutdown()
            running.result(timeout=5)


def test_group_connections_open_all_relations_and_evidence(
    tmp_path: Path, native_schema: str
) -> None:
    snapshot = tmp_path / "relations.sqlite"
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        _map_nodes(
            db,
            [("a", "A"), ("b", "B")],
            [("a.one", "a/one.py", "a"), ("a.two", "a/two.py", "a"), ("b.one", "b/one.py", "b")],
        )
        db.executemany(
            "INSERT INTO relation(id,source,target,kind,resolution,source_name,target_name,body) "
            "VALUES (?,?,'module:b.one','import','resolved',?,'b.one','{}')",
            [("first", "module:a.one", "a.one"), ("second", "module:a.two", "a.two")],
        )
        db.execute("INSERT INTO source_file(file_id,path) VALUES (1,'a/one.py')")
        db.execute(
            "INSERT INTO location(loc_id,ref_id,file_id,line) VALUES (1,?,1,1)",
            (location_reference("a/one.py", 1),),
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,fact_id,loc_id,evidence_count,"
            "source_name,target_name,body) "
            "VALUES ('static-first','module:a.one','module:b.one','import_site','local',"
            "'static-first',1,1,'a.one','b.one',?)",
            ('{"evidence_class":"FACT"}',),
        )
        db.execute(
            "INSERT INTO relation_evidence(relation_id,seq,loc_id,evidence_id) "
            "VALUES ('static-first',0,1,'E1')"
        )
        _root_edges(
            db,
            [
                ("component:a", "component:b", "first", "import", "resolved", 2),
                ("component:a", "component:b", "static-first", "import_site", "local", 1),
            ],
        )
    with _ExplorerServer(snapshot, tmp_path, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            with browser(tmp_path / "profile") as page:
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                tile = "document.querySelector('.react-flow__node[data-id=\"component:a\"] button')"
                page.wait(tile + " !== null")
                page.select_map_card(tile)
                page.wait(
                    "document.querySelector('#selection-details')?.textContent"
                    ".includes('Outgoing Import × 2')"
                )
                groups = "[...document.querySelectorAll('.inspector-connections > summary')]"
                regular = groups + ".find(row => row.textContent.includes('Outgoing Import × 2'))"
                static_title = "Outgoing Import · observed, static"
                static = groups + f".find(row => row.textContent.startsWith('{static_title}'))"
                relation_rows = ".parentElement.querySelectorAll('.inspector-relation > summary')"
                page.evaluate(regular + ".click()")
                relations = regular + relation_rows
                page.wait(relations + ".length === 2")
                assert page.evaluate(
                    f"Array.from({relations}).every(row => row.textContent.includes('b.one'))"
                )
                assert page.evaluate(relations + "[0].querySelector('wbr') !== null")
                text = page.evaluate("document.getElementById('selection-details').textContent")
                assert "a.one" in text and "a.two" in text
                page.evaluate(relations + "[0].click()")
                page.wait(
                    "document.getElementById('selection-details').textContent"
                    ".includes('Dependency evidence')"
                )
                assert "no indexed source location" in page.evaluate(
                    "document.getElementById('selection-details').textContent"
                )
                page.evaluate(static + ".click()")
                static_relations = static + relation_rows
                page.wait(static_relations + ".length > 0")
                assert "b.one" in page.evaluate(static_relations + "[0].textContent")
                page.evaluate(static_relations + "[0].click()")
                page.wait(
                    "document.querySelector('#selection-details').textContent.includes('a/one.py:1')"
                )
        finally:
            server.shutdown()
            running.result(timeout=5)


def test_component_scope_shows_direct_modules_and_keeps_evidence(
    tmp_path: Path, native_schema: str
) -> None:
    snapshot = tmp_path / "groups.sqlite"
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.execute("UPDATE verification_summary SET observed_only=1")
        _map_nodes(
            db,
            [("a", "A")],
            [
                ("a.first.one", "a/first/one.py", "a"),
                ("a.first.two", "a/first/two.py", "a"),
                ("a.second.one", "a/second/one.py", "a"),
                *[(f"a.second.extra{i}", f"a/second/extra{i}.py", "a") for i in range(12)],
            ],
        )
        db.executemany(
            "INSERT INTO relation(id,source,target,kind,resolution,body) "
            "VALUES (?,?,'module:a.second.one','import','resolved','{}')",
            [(name, f"module:a.first.{name}") for name in ("one", "two")],
        )
    with _ExplorerServer(snapshot, tmp_path, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            with browser(tmp_path / "profile") as page:
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                group = """document.querySelector('.react-flow__node[data-id="component:a"]')"""
                page.wait(group + " !== null")
                assert (
                    page.evaluate(
                        'document.querySelector(\'[data-id="component:a"] '
                        ".ak-wb-stereotype').textContent"
                    )
                    == "Package group · language unknown"
                )
                assert "Package group" in page.evaluate(
                    "document.querySelector('.studio-whiteboard').textContent"
                )
                # React Flow fits the view after the first layout, so the node moves for a short
                # time. Click only after its rectangle has stayed the same for 12 frames.
                box = page.wait("""(async () => {
                    const button = document.querySelector('[data-id="component:a"] button');
                    const read = () => JSON.stringify(button.getBoundingClientRect());
                    let last = read();
                    for (let still = 0; still < 12;) {
                        await new Promise(requestAnimationFrame);
                        const now = read();
                        still = now === last ? still + 1 : 0;
                        last = now;
                    }
                    const r = button.getBoundingClientRect();
                    const x = r.x + r.width / 2;
                    const y = r.y + r.height / 2;
                    return button.contains(document.elementFromPoint(x, y)) && {x, y};
                })()""")
                for count in (1, 2):
                    for kind in ("mousePressed", "mouseReleased"):
                        page.send(
                            "Input.dispatchMouseEvent",
                            type=kind,
                            button="left",
                            clickCount=count,
                            **box,
                        )
                page.wait("document.querySelectorAll('.ak-file-nav button').length === 15")
                page.wait("document.querySelectorAll('.react-flow__edge').length === 2")
                page.evaluate("document.querySelector('.react-flow__controls-fitview').click()")
                assert page.evaluate(
                    "new DOMMatrix(getComputedStyle(document.querySelector("
                    "'.react-flow__viewport')).transform).a >= 0.8"
                )
                page.evaluate("""document.querySelector('[title="a/second/extra0.py"]').click()""")
                page.wait(
                    "document.querySelector('.ak-focus-card')?.innerText.includes('extra0.py')"
                )
                assert page.evaluate("document.querySelectorAll('.react-flow__edge').length") == 0
                page.show_module_cards()
                page.wait("document.querySelectorAll('.ak-package-boundary').length === 2")
                assert page.evaluate("document.querySelectorAll('.ak-inventory-item').length") == 15
                page.evaluate("document.querySelector('.ak-scope-views button').click()")
                module = (
                    """document.querySelector('[data-id="module:a.first.one"].react-flow__node')"""
                )
                page.wait(module + " !== null")
                count = page.evaluate("document.querySelectorAll('.react-flow__node-card').length")
                assert count == 3
                assert page.evaluate(
                    "document.querySelectorAll('.react-flow__node-scopeGroup').length === 2"
                )
                page.select_map_card(module)
                page.wait(
                    "document.querySelector('#selection-details h2')?.textContent === 'a.first.one'"
                )
                assert page.evaluate(
                    "document.querySelector('#selection-details').textContent"
                    ".includes('Observed imports')"
                )
        finally:
            server.shutdown()
            running.result(timeout=5)
