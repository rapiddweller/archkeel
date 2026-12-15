# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Follow a directed import into the relationship inspector on the Studio server."""

from pathlib import Path

import pytest
from studio_dataset import open_studio, publish, studio, topology
from test_explorer_atlas import atlas_snapshot
from test_explorer_verdict import Scan
from test_explorer_verdict import broken as broken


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
