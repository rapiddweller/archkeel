# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Follow a directed import into the relationship inspector on the Studio server."""

import json
import sqlite3
from pathlib import Path

import pytest
from studio_dataset import open_studio, publish, studio, topology
from test_explorer_atlas import atlas_snapshot
from test_explorer_review_drilldown import _pub
from test_explorer_verdict import Scan
from test_explorer_verdict import broken as broken

from archkeel.explorer_finding import VerdictRows


@pytest.mark.usefixtures("studio_assets")
def test_matrix_keeps_an_undecided_grant_without_imports(tmp_path: Path) -> None:
    data = topology(["Client", "Service"], 1, part=False)
    access = {
        "source_component": "service-0",
        "target_component": "client-0",
        "verdict": "undecided",
    }
    verdict = VerdictRows(
        "UNKNOWN", 0, 0, 1, "digest", {}, (), (), {}, access_conformance=(access,)
    )

    def frame(db: sqlite3.Connection) -> None:
        db.execute("CREATE TABLE frame(document TEXT NOT NULL)")
        published = {"findings_count": 0, "gaps_count": 1}
        db.execute(
            "INSERT INTO frame VALUES (?)",
            (json.dumps({"topology": data, "verification": published}),),
        )

    with studio(tmp_path, _pub(tmp_path, "access.sqlite", data, verdict, frame)) as (page, url):
        open_studio(page, url)
        page.evaluate("document.getElementById('engineering-review').click()")
        page.evaluate("document.querySelector('[data-review-tab=Dependencies]').click()")
        cell = "document.querySelector('.matrix-cell')"
        page.wait(f"{cell} !== null", timeout=5)
        label = page.evaluate(f"{cell}.getAttribute('aria-label')")
        assert "1 undecided" in label and "Import count unavailable" in label
        assert "G?" in page.evaluate(f"{cell}.textContent")


@pytest.mark.usefixtures("studio_assets")
def test_matrix_opens_a_declared_pair_without_an_import_count(tmp_path: Path) -> None:
    data = topology(["Client", "Service"], 1, part=False)
    with studio(tmp_path, publish(tmp_path, data)) as (page, url):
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
def test_matrix_keeps_direction_units_and_incomplete_scope(tmp_path: Path) -> None:
    with studio(tmp_path, atlas_snapshot(tmp_path)) as (page, url):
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
    tmp_path: Path,
) -> None:
    data = topology([], 25, part=False)
    data["component_edges"] = [
        {"id": "i", "source": "flat-1", "target": "flat-0", "resolution": "resolved", "count": 2}
    ]
    with studio(tmp_path, publish(tmp_path, data, verified=False)) as (page, url):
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
def test_discovery_matrix_opens_visible_module_pairs(tmp_path: Path) -> None:
    data = topology([], 0, part=False)
    data["observed_only"] = True
    data["explorer"] = [
        {
            "language": "python",
            "files": [
                {"module": "a", "path": "app/a.py"},
                {"module": "b", "path": "lib/b.py"},
                {"module": "t", "path": "tests/t.py"},
            ],
            "imports": [
                {
                    "id": source,
                    "source_module": source,
                    "target_module": "b",
                    "resolution": "local",
                    "evidence_ids": [],
                }
                for source in ("a", "t")
            ],
        }
    ]
    with studio(tmp_path, publish(tmp_path, data, verified=False)) as (page, url):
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
def test_matrix_explains_discovery_without_owned_modules(tmp_path: Path) -> None:
    data = topology([], 0, part=False)
    data["modules"] = [{"name": "m", "path": "src/m.py", "component": None}]
    with studio(tmp_path, publish(tmp_path, data, verified=False)) as (page, url):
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


@pytest.mark.usefixtures("studio_assets")
def test_matrix_scales_imports_without_internal_counts(tmp_path: Path) -> None:
    data = topology([], 25, part=False)
    data["component_edges"] = [
        {
            "id": f"i{source}",
            "source": f"flat-{source}",
            "target": "flat-0",
            "resolution": "resolved",
            "count": count,
        }
        for source, count in enumerate([859, 49, 1])
    ]
    with studio(tmp_path, publish(tmp_path, data, verified=False), width=390, height=844) as (
        page,
        url,
    ):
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
