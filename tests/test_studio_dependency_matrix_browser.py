# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Follow a directed import into the relationship inspector on the Studio server."""

import sqlite3
from pathlib import Path

import pytest
from studio_dataset import _new_studio_store, flat_snapshot, open_studio, studio
from test_explorer_atlas import atlas_snapshot
from test_explorer_verdict import Scan
from test_explorer_verdict import broken as broken


def _layered_pair(root: Path, schema: str) -> Path:
    path = root / "matrix.sqlite"
    with sqlite3.connect(path) as db:
        _new_studio_store(db, schema, root, verified=True)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,layer,body) "
            "VALUES (?,?,'component','system',?,'{}')",
            [
                (f"component:{name.lower()}-0", f"{name.lower()}-0", name)
                for name in ("Client", "Service")
            ],
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,body) "
            "VALUES ('grant','component:service-0','component:client-0','requires','declared','{}')"
        )
    return path


def _imports(root: Path, schema: str, counts: list[tuple[int, int]]) -> Path:
    path = flat_snapshot(root, schema, 25, part=False, verified=False)
    with sqlite3.connect(path) as db:
        db.executemany(
            "INSERT INTO relation(id,source,target,kind,resolution,count,body) "
            "VALUES (?,?,'component:flat-0','import','resolved',?,'{}')",
            [(f"i{source}", f"component:flat-{source}", count) for source, count in counts],
        )
    return path


@pytest.mark.usefixtures("studio_assets")
def test_matrix_keeps_an_undecided_grant_without_imports(
    tmp_path: Path, native_schema: str
) -> None:
    path = _layered_pair(tmp_path, native_schema)
    with sqlite3.connect(path) as db:
        db.execute(
            "UPDATE verification_summary SET status='UNKNOWN',exit_code=3,"
            "unknown_rules=1,gaps_count=1"
        )
        db.execute(
            "INSERT INTO access_conformance"
            "(id,rule,source_component,target_component,verdict,evidence_json) "
            "VALUES (1,'REQUIRES','service-0','client-0','undecided','[]')"
        )
    with studio(tmp_path, path) as (page, url):
        open_studio(page, url)
        page.evaluate("document.getElementById('engineering-review').click()")
        page.evaluate("document.querySelector('[data-review-tab=Dependencies]').click()")
        cell = "document.querySelector('.matrix-cell')"
        page.wait(f"{cell} !== null", timeout=5)
        label = page.evaluate(f"{cell}.getAttribute('aria-label')")
        assert "1 undecided" in label and "Import count unavailable" in label
        assert "G?" in page.evaluate(f"{cell}.textContent")


@pytest.mark.usefixtures("studio_assets")
def test_matrix_opens_a_declared_pair_without_an_import_count(
    tmp_path: Path, native_schema: str
) -> None:
    with studio(tmp_path, _layered_pair(tmp_path, native_schema)) as (page, url):
        open_studio(page, url)
        page.evaluate("document.getElementById('engineering-review').click()")
        page.evaluate("document.querySelector('[data-review-tab=Dependencies]').click()")
        cell = "document.querySelector('.matrix-cell')"
        page.wait(f"{cell} !== null", timeout=5)
        label = page.evaluate(f"{cell}.getAttribute('aria-label')")
        assert "service-0 → client-0" in label
        assert "declared grant" in label and "Import count unavailable" in label
        assert "covered" not in label
        page.evaluate(f"{cell}.click()")
        page.wait(
            "!!document.querySelector('.inspector-review-endpoints"
            "[data-consumer=service-0][data-provider=client-0]')",
            timeout=10,
        )


@pytest.mark.usefixtures("studio_assets")
def test_matrix_keeps_direction_units_and_incomplete_scope(
    tmp_path: Path, native_schema: str
) -> None:
    with studio(tmp_path, atlas_snapshot(tmp_path, native_schema)) as (page, url):
        open_studio(page, url)
        page.evaluate("document.getElementById('engineering-review').click()")
        page.evaluate("document.querySelector('[data-review-tab=Dependencies]').click()")
        button = "document.querySelector('.dependency-matrix td button')"
        page.wait(f"{button} !== null", timeout=10)
        label = page.evaluate(f"{button}.getAttribute('aria-label')")
        assert "flat-1 → flat-0" in label
        assert "3 imports" in label and "1 covered" in label and "1 undecided" in label
        assert (
            page.evaluate("document.querySelectorAll('.dependency-matrix td button').length") == 1
        )
        status = page.evaluate("document.querySelector('.dependency-matrix').innerText")
        assert "Partial scope" in status and "Evidence capped" in status


@pytest.mark.usefixtures("studio_assets")
def test_matrix_filters_consumers_and_opens_the_directed_pair_without_verification(
    tmp_path: Path, native_schema: str
) -> None:
    with studio(tmp_path, _imports(tmp_path, native_schema, [(1, 2)])) as (page, url):
        open_studio(page, url)
        page.evaluate("document.getElementById('engineering-review').click()")
        page.evaluate("document.querySelector('[data-review-tab=Dependencies]').click()")
        button = "document.querySelector('.dependency-matrix td button')"
        page.wait(f"{button} !== null", timeout=10)
        assert "covered" not in page.evaluate(f"{button}.getAttribute('aria-label')")
        axis = "document.querySelectorAll('.dependency-matrix th[scope=row]')"
        assert page.evaluate(f"{axis}.length") == 24
        page.evaluate("""document.querySelector('[aria-label="Next Consumers"]').click()""")
        page.wait(f"{axis}.length === 1", timeout=5)
        assert page.evaluate(f"{button} === null")
        page.evaluate("""(() => {
            const field = document.querySelector('.matrix-axis input');
            const desc = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value');
            desc.set.call(field, 'flat-1');
            field.dispatchEvent(new Event('input', { bubbles: true }));
        })()""")
        page.wait(f"{axis}.length === 11 && {button} !== null", timeout=5)
        assert (
            page.evaluate("document.querySelectorAll('.dependency-matrix th[scope=col]').length")
            == 24
        )
        page.evaluate(f"{button}.click()")
        page.wait(
            "document.querySelector('.inspector-review-endpoints"
            "[data-consumer=flat-1][data-provider=flat-0]') !== null",
            timeout=10,
        )


@pytest.mark.usefixtures("studio_assets")
def test_discovery_matrix_opens_visible_module_pairs(tmp_path: Path, native_schema: str) -> None:
    path = flat_snapshot(tmp_path, native_schema, 0, part=False, verified=False)
    with sqlite3.connect(path) as db:
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,path,language,is_test,body) "
            "VALUES (?,?,'module','system',?,'python',?,'{}')",
            [
                (f"module:{name}", name, file, is_test)
                for name, file, is_test in (
                    ("a", "app/a.py", 0),
                    ("b", "lib/b.py", 0),
                    ("t", "tests/t.py", 1),
                )
            ],
        )
        db.executemany(
            "INSERT INTO relation(id,source,target,kind,resolution,fact_id,body) "
            "VALUES (?,?,'module:b','import_site','local',?,'{}')",
            [(f"import:{src}", f"module:{src}", src) for src in ("a", "t")],
        )
    with studio(tmp_path, path) as (page, url):
        open_studio(page, url)
        page.evaluate("document.getElementById('engineering-review').click()")
        page.evaluate("document.querySelector('[data-review-tab=Dependencies]').click()")
        cells = "document.querySelectorAll('.matrix-cell')"
        page.wait(f"{cells}.length === 1", timeout=5)
        page.evaluate(f"{cells}[0].click()")
        panel = """document.querySelector('[aria-label="Module pairs"]')"""
        page.wait(f"{panel}?.innerText.includes('app/a.py → lib/b.py')", timeout=5)
        assert not page.evaluate("document.querySelector('.matrix-flag') !== null")
        page.evaluate(f"{panel}.querySelectorAll('button')[1].click()")
        page.wait("!document.querySelector('.engineering-review').open", timeout=5)


@pytest.mark.usefixtures("studio_assets")
def test_matrix_explains_discovery_without_owned_modules(
    tmp_path: Path, native_schema: str
) -> None:
    path = flat_snapshot(tmp_path, native_schema, 0, part=False, verified=False)
    with sqlite3.connect(path) as db:
        db.execute(
            "INSERT INTO element(id,name,kind,parent,path,body) "
            "VALUES ('module:m','m','module','system','src/m.py','{}')"
        )
    with studio(tmp_path, path) as (page, url):
        open_studio(page, url)
        page.evaluate("document.getElementById('engineering-review').click()")
        page.evaluate("document.querySelector('[data-review-tab=Dependencies]').click()")
        page.wait(
            "document.querySelector('.review-body')?.innerText.includes('No component ownership')",
            timeout=5,
        )
        assert not page.evaluate("document.querySelector('.matrix-grid') !== null")


@pytest.mark.usefixtures("studio_assets")
def test_matrix_keeps_the_published_cycle_direction_and_evidence(broken: Scan) -> None:
    with studio(broken.root, broken.snapshot) as (page, url):
        open_studio(page, url)
        page.evaluate("document.getElementById('engineering-review').click()")
        page.evaluate("document.querySelector('[data-review-tab=Dependencies]').click()")
        path = "document.querySelector('.dependency-matrix .finding-path')"
        page.wait(f"{path} !== null", timeout=7)
        assert page.evaluate(f"[...{path}.querySelectorAll('strong')].map(e => e.textContent)") == [
            "model → store",
            "store → model",
        ]
        assert "shop/model/entities.py:11" in page.evaluate(f"{path}.textContent")
        assert "shop/store/repository.py:11" in page.evaluate(f"{path}.textContent")
        # Clicking a cycle step keeps the originating finding even when pair review excludes it.
        page.evaluate(f"{path}.closest('details').open = true")
        page.evaluate(f"{path}.querySelector('button').click()")
        page.wait("!document.querySelector('.engineering-review').open", timeout=5)
        selected = "document.querySelector('[aria-label=\"Selected finding\"]')"
        page.wait(f"{selected} !== null", timeout=10)
        assert "dependency cycle" in page.evaluate(f"{selected}.innerText")
        page.wait(
            "!!document.querySelector('.inspector-review-endpoints"
            "[data-consumer=model][data-provider=store]')",
            timeout=10,
        )
        # Ordinary matrix-cell navigation stays pair-only with no selected-finding section.
        page.evaluate("document.getElementById('engineering-review').click()")
        page.evaluate("document.querySelector('[data-review-tab=Dependencies]').click()")
        cell = (
            "[...document.querySelectorAll('.matrix-cell')]"
            ".find(b => b.getAttribute('aria-label')?.startsWith('model → store'))"
        )
        page.wait(f"{cell} != null", timeout=7)
        page.evaluate(f"{cell}.click()")
        page.wait("!document.querySelector('.engineering-review').open", timeout=5)
        page.wait(
            "!!document.querySelector('.inspector-review-endpoints"
            "[data-consumer=model][data-provider=store]')",
            timeout=10,
        )
        assert page.evaluate(f"{selected} === null")


@pytest.mark.usefixtures("studio_assets")
def test_matrix_scales_imports_without_internal_counts(tmp_path: Path, native_schema: str) -> None:
    with studio(
        tmp_path,
        _imports(tmp_path, native_schema, [(0, 859), (1, 49), (2, 1)]),
        width=390,
        height=844,
    ) as (page, url):
        open_studio(page, url)
        page.evaluate("document.getElementById('engineering-review').click()")
        page.evaluate("document.querySelector('[data-review-tab=Dependencies]').click()")
        cells = "document.querySelectorAll('.dependency-matrix td button')"
        page.wait(f"{cells}.length === 3", timeout=10)
        assert page.evaluate(
            "document.querySelector('.matrix-grid thead th').offsetHeight"
            " < document.querySelector('.matrix-grid').clientHeight"
        )
        colors = page.evaluate(f"[...{cells}].map(cell => getComputedStyle(cell).backgroundColor)")
        assert len(set(colors)) == 3
        assert "49" in page.evaluate("document.querySelector('.matrix-scale').innerText")
        page.send("Page.bringToFront")
        focused = f"[...{cells}].find(b => b.title.startsWith('flat-1 →'))"
        page.evaluate(f"{focused}.focus()")
        assert page.evaluate(f"document.activeElement === {focused}")
        page.wait(
            "document.querySelector('.matrix-detail').innerText.includes('flat-1 → flat-0')",
            timeout=5,
        )
        assert "49 imports" in page.evaluate("document.querySelector('.matrix-detail').innerText")
        # A pointer preview must return to the focused cell when the pointer leaves.
        point = page.evaluate(
            f"(() => {{ const b = [...{cells}].find(b => b.title.startsWith('flat-2 →'));"
            "const r = b.getBoundingClientRect(); return {x:r.x+r.width/2, y:r.y+r.height/2}; })()"
        )
        page.send("Input.dispatchMouseEvent", type="mouseMoved", **point)
        detail = "document.querySelector('.matrix-detail').innerText"
        page.wait(f"{detail}.includes('flat-2 → flat-0')", timeout=5)
        page.send("Input.dispatchMouseEvent", type="mouseMoved", x=1, y=1)
        page.wait(f"{detail}.includes('flat-1 → flat-0')", timeout=5)
        assert page.evaluate(f"document.activeElement === {focused}")
        assert "49 imports" in page.evaluate(detail)
        page.evaluate("document.activeElement.blur()")
        page.wait(f"!{detail}.includes('49 imports')", timeout=5)
