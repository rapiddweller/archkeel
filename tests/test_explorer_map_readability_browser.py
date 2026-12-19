# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The map keeps its card text readable and its frames apart when the system is large."""

import json
import sqlite3
from pathlib import Path

import pytest
from studio_dataset import (
    _new_studio_store,
    layered_snapshot,
    open_studio,
    studio,
    two_folder_snapshot,
)

from archkeel.explorer.records.rows import record_key

pytestmark = pytest.mark.usefixtures("studio_assets")

# The smallest effective size of a card name, in pixels on the screen. A name is the base size
# times the zoom of the view.
READABLE_PX = 10


@pytest.mark.parametrize("with_gap", [False, True])
def test_discovery_opens_at_system_and_finds_a_language(
    tmp_path: Path, with_gap: bool, native_schema: str
) -> None:
    snapshot = tmp_path / "snapshot.sqlite"
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=False)
        db.executemany(
            "INSERT INTO coverage_part(part,language,files_indexed) VALUES (?,?,?)",
            [("service", "python", 8), ("client", "typescript", 1)],
        )
        files = [("service", "python", f"m{i}", f"src/f{i}.py") for i in range(8)]
        files.append(("client", "typescript", "entry", "web/main.ts"))
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,part,language,path,ownership,body) "
            "VALUES (?,?,'module','system',?,?,?,'unknown','{}')",
            [
                (record_key("module", name, part), name, part, language, path)
                for part, language, name, path in files
            ],
        )
        if with_gap:
            reason = "Missing web project: web/tsconfig.json"
            db.execute("UPDATE verification_summary SET complete=0")
            db.execute(
                "INSERT INTO collection_gap(seq,kind,reason,evidence_json,body_json) "
                "VALUES (0,'project_gap',?,'[]',?)",
                (reason, json.dumps({"reason": reason})),
            )
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        overview = """document.querySelector('[aria-label="System overview"]')"""
        page.wait(f"{overview} !== null")
        page.wait(f"{overview}.querySelectorAll('[data-kind=directory]').length === 2")
        text = page.evaluate(f"{overview}.innerText")
        assert "src" in text and "8 modules" in text
        assert "web" in text and "1 module" in text
        assert "service · Python" in text and "client · TypeScript" in text
        assert "9 indexed modules" in text
        assert not page.evaluate(f"{overview}.querySelector('.react-flow__edge') !== null")
        scan = f"""{overview}.querySelector('[aria-label="Scan coverage"]')"""
        page.evaluate(f"{scan}.querySelector('summary').click()")
        coverage = page.evaluate(f"{scan}.innerText")
        assert "service · Python" in coverage and "Indexed module paths: 8" in coverage
        assert "client · TypeScript" in coverage
        page.evaluate(f"{scan}.querySelector('summary').click()")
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


def test_discovery_draws_directory_imports_and_keeps_internal_evidence(
    tmp_path: Path, native_schema: str
) -> None:
    snapshot = two_folder_snapshot(tmp_path, native_schema)
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        overview = "document.querySelector('.ak-discovery')"
        edges = f"{overview}?.querySelectorAll('.react-flow__edge')"
        page.wait(f"{edges}?.length === 1")
        requests = """performance.getEntriesByType('resource').map(e => new URL(e.name))
            .filter(u => ['/api/v1/map', '/api/v1/children'].includes(u.pathname))
            .map(u => u.searchParams.get('view'))"""
        assert page.evaluate(requests) == ["hierarchy"]
        assert "205 indexed modules" in page.evaluate(f"{overview}.innerText")
        assert "main.py" in page.evaluate(f"{overview}.innerText")
        assert "Partial call coverage" in page.evaluate(f"{overview}.innerText")
        view = page.evaluate(PROBE)
        assert view["fitsWhole"] and view["startsInside"] and view["smallest"] >= READABLE_PX, view
        assert view["cards"] == 3 and view["frames"] == 0, view
        endpoints = """[...document.querySelectorAll('.react-flow__edge path[data-source]')]
            .map(p => [p.dataset.source, p.dataset.target])"""
        imports = page.evaluate(endpoints)
        assert imports == [['["directory","system","api"]', '["directory","system","db"]']]
        evidence = "document.querySelector('.ak-evidence-list')"
        assert page.evaluate(f"{evidence}.querySelectorAll('[data-relation-id]').length") == 1
        page.evaluate(f"{edges}[0].dispatchEvent(new MouseEvent('click', {{bubbles:true}}))")
        page.wait("document.querySelector('.ak-link-preview')?.innerText.includes('3 underlying')")
        page.evaluate("document.querySelector('.ak-link-preview [data-relation-id]').click()")
        page.wait("document.querySelector('#selection-details')?.innerText.includes('import')")
        assert page.evaluate(f"{edges}.length") == 1
        page.facet("calls")
        page.wait(f"{evidence}?.innerText.includes('Calls')")
        assert page.evaluate(endpoints) == []
        page.evaluate(f"{evidence}.querySelector('summary').click()")
        assert "Within api" in page.evaluate(f"{evidence}.innerText")
        page.evaluate(f"{evidence}.querySelector('[data-relation-id]').click()")
        page.wait("document.querySelector('#selection-details')?.innerText.includes('call')")
        page.evaluate(f"{overview}.querySelector('input').focus()")
        page.send("Input.insertText", text="m99.py")
        page.wait(f"{overview}.querySelectorAll('li button').length === 1")
        assert page.evaluate(requests) == ["hierarchy", "components", "components"]
        page.evaluate(f"{overview}.querySelector('li button').click()")
        page.wait("document.querySelector('.ak-focus-card')?.innerText.includes('m99.py')")
        page.click_when_ready('[title="api/m6.py"]')
        page.wait("document.querySelector('.ak-focus-card')?.innerText.includes('m6.py')")
        page.evaluate("history.back()")
        page.wait("document.querySelector('.ak-focus-card')?.innerText.includes('m99.py')")
        page.evaluate("history.forward()")
        page.wait("document.querySelector('.ak-focus-card')?.innerText.includes('m6.py')")
        assert page.evaluate(requests) == ["hierarchy", "components", "components"]
        page.wait("document.querySelectorAll('.react-flow__edge').length === 1")
        assert page.evaluate(endpoints) == [
            ['module@["service","service.m6"]', 'module@["service","service.m7"]']
        ]
        focused = page.evaluate("navigation.currentEntry.index")
        page.evaluate("document.querySelector('.ak-connection-toolbar button').click()")
        page.wait(f"{overview} !== null")
        page.show_module_cards()
        assert page.evaluate(f"{overview} === null")
        assert page.evaluate("document.querySelectorAll('.ak-card-stack li').length") == 205
        page.evaluate("document.querySelector('.ak-scope-views button').click()")
        folder = f"{overview}?.querySelector('[data-kind=directory] button')"
        page.wait(f"!!{folder}")
        page.evaluate(f"{folder}.focus()")
        page.press("Enter")
        page.wait("document.querySelector('#scope-breadcrumbs button') !== null")
        page.evaluate("history.back()")
        page.wait(f"!!{folder}")
        page.evaluate("history.back()")
        page.wait("document.querySelectorAll('.ak-card-stack li').length === 205")
        page.evaluate("history.go(2)")
        page.wait("document.querySelector('#scope-breadcrumbs button') !== null")
        directory = page.evaluate("navigation.currentEntry.index")
        assert directory > focused
        page.evaluate(f"history.go({focused - directory})")
        page.wait("document.querySelector('.ak-focus-card')?.innerText.includes('m6.py')")
        page.wait("document.querySelectorAll('.react-flow__edge').length === 1")
        assert page.evaluate("navigation.currentEntry.index") == focused
        page.evaluate(f"history.go({directory - focused})")
        page.wait("document.querySelector('#scope-breadcrumbs button') !== null")
        page.evaluate("document.querySelector('#scope-breadcrumbs button').click()")
        page.wait(f"{overview}?.innerText.includes('205 indexed modules')")
        page.evaluate("""[...document.querySelectorAll('button')]
            .find(b => b.textContent === 'Atlas').click()""")
        hub = """document.querySelector('svg[aria-label="Import Currents"] [aria-label=api]')"""
        page.wait(f"!!{hub}")
        page.evaluate(f"{hub}.dispatchEvent(new MouseEvent('click', {{bubbles:true}}))")
        page.evaluate("""[...document.querySelectorAll('.atlas button')]
            .find(b => b.textContent.includes('api/m6.py')).click()""")
        page.evaluate("""[...document.querySelectorAll('.atlas button')]
            .find(b => b.textContent.includes('Inspect in Explore')).click()""")
        page.wait("document.querySelector('#selection-details')?.innerText.includes('service.m6')")


@pytest.mark.parametrize("sparse", [False, True])
def test_import_columns_fit_at_readable_zoom(
    tmp_path: Path, sparse: bool, native_schema: str
) -> None:
    folders = ["interfaces", "authoring", "engine", "domains", "randomness", "errors"]
    if sparse:
        folders.extend(f"isolated{i}" for i in range(9))
    snapshot = tmp_path / "snapshot.sqlite"
    files = [(name, f"src/{name}/main.py") for name in folders]
    files += [("native", "src/engine.py"), ("src", "src/__init__.py")]
    pairs = [
        ("interfaces", "authoring"),
        ("authoring", "engine"),
        ("engine", "domains"),
        ("domains", "randomness"),
        ("randomness", "native"),
        ("engine", "errors"),
        ("interfaces", "native"),
    ]
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=False)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,path,language,ownership,body) "
            "VALUES (?,?,'module','system',?,'python','unknown','{}')",
            [(f"module:{name}", name, path) for name, path in files],
        )
        for i, (source, target) in enumerate(pairs[:1] if sparse else pairs):
            source_id, target_id = f"module:{source}", f"module:{target}"
            relation = f"relation:import_site:link-{i}"
            db.execute(
                "INSERT INTO relation(id,source,target,kind,resolution,fact_id,body) "
                "VALUES (?,?,?,'import_site','local',?,?)",
                (
                    relation,
                    source_id,
                    target_id,
                    f"link-{i}",
                    json.dumps({"source_module": source, "target_module": target}),
                ),
            )
            aggregate = json.dumps(
                ["system", "components", "", source_id, target_id, "import_site", "local", False],
                separators=(",", ":"),
            )
            db.execute(
                "INSERT INTO system_map_edge(seq,source,target,kind,resolution,count,"
                "aggregate,relation_id,aggregate_id,origin,target_name) "
                "VALUES (?,?,?,'import_site','local',1,1,?,?,'observed_static',?)",
                (i, source_id, target_id, relation, aggregate, target),
            )
    with studio(tmp_path, snapshot, width=1440, height=900) as (page, url):
        open_studio(page, url)
        page.wait(f"document.querySelectorAll('.react-flow__edge').length === {1 if sparse else 7}")
        page.wait(
            "new Promise(r => requestAnimationFrame(() => requestAnimationFrame(() => r(1))))"
        )
        view = page.evaluate(PROBE)
        assert view["cards"] == len(folders) + 2 and not view["overlaps"], view
        assert view["startsInside"] and view["fitsWhole"], view
        assert view["smallest"] >= 13, view


@pytest.mark.parametrize("count", [12, 72])
def test_flat_discovery_offers_every_module_or_range(
    tmp_path: Path, count: int, native_schema: str
) -> None:
    snapshot = tmp_path / "snapshot.sqlite"
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=False)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,path,language,ownership,body) "
            "VALUES (?,?,'module','system',?,'python','unknown','{}')",
            [(f"module:m{i:02}", f"m{i:02}", f"m{i:02}.py") for i in range(count)],
        )
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        overview = "document.querySelector('.ak-discovery')"
        page.wait(f"{overview}?.querySelector('.ak-wb-card-button') != null")
        assert "Part unpublished" not in page.evaluate(f"{overview}.innerText")
        if count == 12:
            assert page.evaluate(f"{overview}.querySelectorAll('[data-kind=module]').length") == 12
        else:
            ranges = f"{overview}.querySelectorAll('[data-kind=file_group] button')"
            assert page.evaluate(f"{ranges}.length") == 2
            assert page.evaluate(f"[...{ranges}].every(b => b.innerText.includes('36 modules'))")
            page.evaluate(f"{ranges}[1].click()")
            page.wait("document.querySelectorAll('.ak-file-nav button').length === 36")
            assert page.evaluate("""!!document.querySelector('[title="m71.py"]')""")
            page.evaluate("document.querySelector('#scope-breadcrumbs button').click()")
            page.wait(f"{overview} !== null")
        page.show_module_cards()
        assert page.evaluate("document.querySelectorAll('.ak-card-stack li').length") == count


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


def test_a_large_system_map_keeps_card_text_readable_and_frames_apart(
    tmp_path: Path, native_schema: str
) -> None:
    snapshot = layered_snapshot(tmp_path, native_schema, ["Top", "Mid", "Low"], 12)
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


def test_facets_restore_their_own_viewport(tmp_path: Path, native_schema: str) -> None:
    snapshot = layered_snapshot(tmp_path, native_schema, ["Top", "Low"], 3)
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
