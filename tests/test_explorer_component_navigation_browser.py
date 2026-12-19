# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The tree lists components. Modules, operations, data types and source are reachable from one."""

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

CODE = "def run(value):\n    return Result(value)\n\n\nclass Result:\n    pass\n"


def test_module_operation_data_type_and_source_are_reachable_from_a_component(
    tmp_path: Path, native_schema: str
) -> None:
    file = "core/api.py"
    (tmp_path / file).parent.mkdir()
    (tmp_path / file).write_text(CODE)
    snapshot = tmp_path / "navigation.sqlite"
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.execute(
            "INSERT INTO source_file(file_id,path,digest) VALUES (1,?,?)",
            (file, hashlib.sha256(CODE.encode()).hexdigest()),
        )
        db.executemany(
            "INSERT INTO location(loc_id,ref_id,file_id,line) VALUES (?,?,1,?)",
            [(key, location_reference(file, line), line) for key, line in ((1, 1), (2, 5))],
        )
        db.execute(
            "INSERT INTO element(id,name,kind,parent,body) "
            "VALUES ('component:core','Core','component','system',?)",
            ('{"public":["pkg.core.api.run"]}',),
        )
        db.execute(
            "INSERT INTO element(id,name,kind,parent,path,source_loc_id,body) "
            "VALUES ('module:pkg.core.api','pkg.core.api','module','component:core',?,1,'{}')",
            (file,),
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,source_loc_id,body) "
            "VALUES (?,?,?,'module:pkg.core.api',?,?)",
            [
                (
                    "definition:run",
                    "pkg.core.api.run",
                    "function",
                    1,
                    '{"module":"pkg.core.api","display_name":"run"}',
                ),
                (
                    "definition:Result",
                    "pkg.core.api.Result",
                    "class",
                    2,
                    '{"module":"pkg.core.api","display_name":"Result"}',
                ),
            ],
        )
    with _ExplorerServer(snapshot, tmp_path, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            with browser(tmp_path / "profile") as page:
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait(READY)
                card = "document.querySelector('[data-id=\"%s\"] .ak-wb-card-button')"
                item = '[role=treeitem][data-component-id="component:core"]'
                tree = f"document.querySelector('{item}')"
                assert page.wait(tree + " !== null"), "the tree lists the component"
                page.wait((card % "component:core") + " !== null")
                # Component -> module: the scope view of the component draws its modules.
                page.evaluate((card % "component:core") + ".focus()")
                page.press("Enter")
                page.show_module_cards()
                module = """document.querySelector('li[data-id="module:pkg.core.api"]')"""
                page.wait(module + " !== null")
                page.evaluate("document.querySelector('.ak-structure-details summary').click()")
                untargeted = page.evaluate(
                    "[...document.querySelectorAll('.ak-structure-details dt')]"
                    ".find(term => term.textContent === 'Untargeted sites')?.nextElementSibling"
                    "?.textContent"
                )
                assert untargeted == "0"
                page.evaluate(module + ".querySelector('.ak-inventory-item').focus()")
                page.press(" ")
                page.wait(
                    "document.getElementById('selection-details').textContent.includes('api.py')"
                )
                # Module -> operation and data type: the scope view of the module draws both.
                page.evaluate(module + ".querySelector('.ak-inventory-open').focus()")
                page.press("Enter")
                symbol = "document.querySelector('.ak-wb-card [aria-label$=\"%s\"]')"
                page.wait((symbol % "function") + " !== null")
                assert page.evaluate((symbol % "class") + " !== null"), "the data type is drawn"
                # Operation -> source evidence: the Inspector opens the source of the declaration.
                page.evaluate((symbol % "function") + ".click()")
                page.wait(
                    "document.querySelector('#selection-details .source .marked')"
                    "?.innerText.includes('def run')"
                )
                assert (
                    page.evaluate("document.querySelectorAll('#selection-details .source').length")
                    == 1
                )
                excerpt = "document.querySelector('#selection-details .source')?.textContent"
                page.wait(f"{excerpt}.includes('return Result(value)')")
        finally:
            server.shutdown()
            running.result(timeout=5)


def test_module_groups_symbols_and_opens_members_at_their_source(
    tmp_path: Path, native_schema: str
) -> None:
    from studio_dataset import open_studio, studio

    code = "interface Port {\n  send(): void\n}\nconst LIMIT = 7\n"
    (tmp_path / "api.ts").write_text(code)
    snapshot = tmp_path / "snapshot.sqlite"
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.execute(
            "INSERT INTO source_file(file_id,path,digest) VALUES (1,'api.ts',?)",
            (hashlib.sha256(code.encode()).hexdigest(),),
        )
        db.executemany(
            "INSERT INTO location(loc_id,ref_id,file_id,line) VALUES (?,?,1,?)",
            [(line, location_reference("api.ts", line), line) for line in (1, 2, 4)],
        )
        db.execute(
            "INSERT INTO element(id,name,kind,parent,body) "
            "VALUES ('component:api','API','component','system','{}')"
        )
        db.execute(
            "INSERT INTO element(id,name,kind,parent,path,language,body) "
            "VALUES ('module:api','api','module','component:api','api.ts','typescript','{}')"
        )
        for name, kind, owner, line, details in [
            ("Port", "class", "module:api", 1, {"class_kind": "protocol"}),
            ("Port.send", "method", "definition:Port", 2, {"lexical_parent_id": "Port"}),
            ("LIMIT", "constant", "module:api", 4, {}),
        ]:
            db.execute(
                "INSERT INTO element(id,name,kind,parent,language,source_loc_id,body) "
                "VALUES (?,?,?,?, 'typescript',?,?)",
                (
                    f"definition:{name}",
                    f"api.{name}",
                    kind,
                    owner,
                    line,
                    json.dumps({"module": "api", "display_name": name.split(".")[-1], **details}),
                ),
            )
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        for selector in (".ak-card-open", "[data-kind=module] .ak-wb-card-button"):
            page.wait(f"!!document.querySelector('{selector}')")
            page.evaluate(f"document.querySelector('{selector}').click()")
        port = """document.querySelector('[data-id="definition:Port"] .ak-wb-card-button')"""
        page.wait(f"!!{port}")
        assert "«interface»" in page.evaluate(f"{port}.innerText")
        assert "«constant»" in page.evaluate("document.querySelector('.ak-wb').innerText")
        page.evaluate(f"{port}.focus()")
        page.press("Enter")
        page.wait(
            "document.querySelector('#selection-details .marked')"
            "?.innerText.includes('interface Port')"
        )
        page.evaluate(
            """document.querySelector('[data-id="definition:Port"] .ak-member-source').click()"""
        )
        method = """document.querySelector('[data-id="definition:Port.send"] .ak-wb-card-button')"""
        page.wait(f"!!{method}")
        page.evaluate(f"{method}.click()")
        page.wait(
            "document.querySelector('#selection-details .marked')?.innerText.includes('send')"
        )
        assert "LIMIT" not in page.evaluate(
            "document.querySelector('.studio-whiteboard').innerText"
        )
        page.evaluate("document.querySelector('#scope-breadcrumbs button:last-of-type').click()")
        page.wait(f"!!{port}")


def test_mixed_owner_separates_layers_and_files_and_restores_the_route(
    tmp_path: Path, native_schema: str
) -> None:
    from studio_dataset import open_studio, studio

    modules = [
        ("pkg.read", "shell", "pkg/read.py"),
        ("pkg.cli.run", "shell", "pkg/cli/run.py"),
        ("api", "api", "api.py"),
    ]
    for _, _, file in modules:
        path = tmp_path / file
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text("pass\n")
    snapshot = tmp_path / "snapshot.sqlite"
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.execute(
            "INSERT INTO element(id,name,kind,parent,body) "
            "VALUES ('component:shell','Shell','component','system','{}')"
        )
        db.execute(
            "INSERT INTO element(id,name,kind,parent,layer,body) "
            "VALUES ('component:api','API','component','component:shell','presentation','{}')"
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,path,language,body) "
            "VALUES (?,?,'module',?,?,'python','{}')",
            [(f"module:{name}", name, f"component:{owner}", file) for name, owner, file in modules],
        )
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)

        def click(selector: str) -> None:
            button = f"document.querySelector('{selector}')"
            page.wait(f"!!{button}", timeout=10)
            page.evaluate(f"{button}.click()")
            page.wait(READY, timeout=10)

        click(".ak-card-open")
        page.wait("!!document.querySelector('.ak-wb-group-name')", timeout=10)
        assert not page.evaluate("document.querySelector('[data-kind=module]') !== null")
        click(".ak-wb-group-name")
        click(".ak-card-open")
        page.wait("!!document.querySelector('[data-kind=module]')", timeout=10)
        crumbs = "document.querySelector('#scope-breadcrumbs').innerText"
        assert "presentation" in page.evaluate(crumbs)
        click("#scope-breadcrumbs button:nth-of-type(2)")
        click(".ak-levels button:last-child")
        click(".ak-wb-group-name")
        click("[data-kind=module] .ak-wb-card-button")
        page.wait("!!document.querySelector('.studio-leaf-source')", timeout=10)
        assert "cli" in page.evaluate(crumbs)
        click("#scope-breadcrumbs button:nth-of-type(2)")
        page.wait("!!document.querySelector('.ak-wb-group-name')", timeout=10)
        assert page.evaluate("document.querySelectorAll('[data-kind=module]').length") == 2


def test_language_marks_follow_all_descendants_and_system_reads_in_one_row(
    tmp_path: Path, native_schema: str
) -> None:
    from studio_dataset import open_studio, studio

    languages = {"core": "rust", "shell": "python", "ui": "typescript"}
    snapshot = tmp_path / "snapshot.sqlite"
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        for owner, language in languages.items():
            db.execute(
                "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'component','system',?)",
                (
                    f"component:{owner}",
                    owner,
                    json.dumps({"languages": [language], "language_unknown": False}),
                ),
            )
            db.execute(
                "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'component',?,'{}')",
                (f"component:{owner}-child", "Child", f"component:{owner}"),
            )
            db.execute(
                "INSERT INTO element(id,name,kind,parent,path,language,body) "
                "VALUES (?,?,'module',?,?,?,'{}')",
                (f"module:{owner}", owner, f"component:{owner}-child", owner, language),
            )
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        page.wait("document.querySelectorAll('.ak-wb-card').length === 3", timeout=10)
        for owner, language in languages.items():
            card = f"""document.querySelector('[data-id="component:{owner}"]')"""
            assert (
                page.evaluate(f"{card}.querySelector('[data-language]')?.dataset.language")
                == language
            )
            assert "?" not in page.evaluate(f"{card}.innerText")
        page.wait(
            """(() => {
            const boxes = [...document.querySelectorAll('.ak-wb-card')]
                .map(e => e.getBoundingClientRect()).sort((a,b) => a.x-b.x);
            return boxes.every((r,i) => r.y === boxes[0].y && (!i || r.x - boxes[i-1].right >= 24))
        })()""",
            timeout=8,
        )


def test_relationship_without_a_drawable_target_shows_its_evidence(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, native_schema: str
) -> None:
    from studio_dataset import layered_snapshot, open_studio, studio

    from archkeel.explorer.http import server as core_explorer_http

    original = core_explorer_http.query

    def boundary(*args, **kwargs):
        response = original(*args, **kwargs)
        if args[2] == "map" and response["edges"]:
            for edge in response["edges"]:
                edge.update(scope_class="boundary", drawn=False)
            counts = response["scope_counts"]
            counts["internal"] = {"drawn": 0, "underlying": 0, "not_drawn": 0}
            counts["boundary"] = {"drawn": 0, "underlying": 1, "not_drawn": 1}
        return response

    monkeypatch.setattr(core_explorer_http, "query", boundary)
    snapshot = layered_snapshot(tmp_path, native_schema, ["Edge", "Core"], 1, part=False)
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        page.facet("declared")
        page.wait("document.querySelectorAll('.ak-wb-card-button').length === 2")
        page.evaluate("document.querySelector('.ak-evidence-list summary').click()")
        record = "document.querySelector('.ak-evidence-list [data-relation-id]')"
        page.wait(f"!!{record}", timeout=5)
        assert "boundary" in page.evaluate(f"{record}.innerText")
        page.evaluate(f"{record}.click()")
        page.wait("document.querySelector('#selection-details h2') !== null", timeout=5)


def test_component_uses_its_own_card_to_reach_files_and_declarations(
    tmp_path: Path, native_schema: str
) -> None:
    from studio_dataset import open_studio, studio

    code = "from enum import Enum\nclass Status(Enum):\n    OPEN = 1\nLIMIT = 3\n"
    (tmp_path / "order.py").write_text(code)
    snapshot = tmp_path / "snapshot.sqlite"
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.execute(
            "INSERT INTO source_file(file_id,path,digest) VALUES (1,'order.py',?)",
            (hashlib.sha256(code.encode()).hexdigest(),),
        )
        db.executemany(
            "INSERT INTO location(loc_id,ref_id,file_id,line) VALUES (?,?,1,?)",
            [(line, location_reference("order.py", line), line) for line in (2, 4)],
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,layer,body) VALUES (?,?,'component',?,?,'{}')",
            [
                ("component:shop", "Shop", "system", None),
                ("component:catalog", "Catalog", "component:shop", None),
                ("component:web", "Web", "system", "view"),
            ],
        )
        db.execute(
            "INSERT INTO element(id,name,kind,parent,path,language,body) "
            "VALUES ('module:order','order','module','component:shop','order.py','python','{}')"
        )
        for name, kind, line, details in [
            ("Status", "class", 2, {"class_kind": "enum"}),
            ("LIMIT", "constant", 4, {}),
        ]:
            db.execute(
                "INSERT INTO element(id,name,kind,parent,language,source_loc_id,body) "
                "VALUES (?,?,?,'module:order','python',?,?)",
                (
                    f"definition:{name}",
                    f"order.{name}",
                    kind,
                    line,
                    json.dumps({"module": "order", "display_name": name, **details}),
                ),
            )
        for seq, (source, target) in enumerate((("web", "shop"), ("shop", "catalog"))):
            relation = f"req-{seq}"
            db.execute(
                "INSERT INTO relation(id,source,target,kind,resolution,body) "
                "VALUES (?,?,?,'requires','declared',?)",
                (
                    relation,
                    f"component:{source}",
                    f"component:{target}",
                    '{"origin":"declared","through":[]}',
                ),
            )
            db.execute(
                "INSERT INTO system_map_edge(seq,source,target,kind,resolution,count,"
                "aggregate,relation_id,aggregate_id) VALUES (?,?,?,'requires','declared',1,0,?,'')",
                (seq, f"component:{source}", f"component:{target}", relation),
            )
    with studio(tmp_path, snapshot) as (page, url):
        page.send(
            "Page.addScriptToEvaluateOnNewDocument",
            source="""{
              const request = window.fetch;
              window.reviews = 0;
              window.fetch = (input, ...args) => {
                if (String(input).includes("/review?")) window.reviews++;
                return request(input, ...args);
              };
            }""",
        )
        open_studio(page, url)
        owner = """document.querySelector('[data-id="component:shop"] .ak-card-open')"""
        page.wait(f"!!{owner}")
        page.evaluate(f"{owner}.click()")
        # Both maps have the same edges. Only Shop shows Catalog as an openable child.
        child = """document.querySelector('[data-id="component:catalog"] .ak-card-open')"""
        page.wait(
            f"{child} && {owner} && document.querySelectorAll('.react-flow__edge').length === 2",
            timeout=8,
        )
        assert page.evaluate(
            "[...document.querySelectorAll('.react-flow__node')]"
            ".filter(n => n.querySelector('.ak-wb-card[data-kind=component]'))"
            ".map(n => n.dataset.id).sort()"
        ) == ["component:catalog", "component:shop", "component:web"]
        page.evaluate(f"{owner}.click()")
        files = "document.querySelector('.ak-levels button:last-child')"
        page.wait(f"!!{files}", timeout=10)
        page.evaluate(f"{files}.click()")
        module = "document.querySelector('[data-kind=module] .ak-wb-card-button')"
        page.wait(f"!!{module}", timeout=10)
        assert "order.py" in page.evaluate(f"{module}.innerText")
        page.evaluate(f"{module}.click()")
        for kind, declaration in [("enum", "class Status(Enum):"), ("constant", "LIMIT = 3")]:
            card = f"document.querySelector('[data-symbol={kind}] .ak-wb-card-button')"
            page.wait(f"!!{card}", timeout=5)
            page.evaluate(f"{card}.click()")
            page.wait(
                "document.querySelector('#selection-details .source .marked')"
                f"?.innerText.includes('{declaration}')"
            )
        assert page.evaluate("window.reviews") == 0
