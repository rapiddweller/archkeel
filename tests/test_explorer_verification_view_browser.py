# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The Studio verification view shows the published result: real core, snapshot, query, page.

A shop with proven violations and an unmeasured `eval` shows a FAIL beside an UNKNOWN. A changed
tree makes the same snapshot historical. Not claimed: the diagram highlight (it needs the component
ids of the map and the findings to be equal; the pairs are tested in `tests/ts/verification_model`).
"""

from __future__ import annotations

from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import pytest
from explorer_support import browser
from shop_system import SHOP_PART
from studio_dataset import READY
from test_explorer_verdict import ENTITIES, EVAL_LINE, _plants, _scan

from archkeel.cli import core_explorer, core_only
from archkeel.cli.core_arguments import OutputMode, parse
from archkeel.cli.core_explorer_http import _ExplorerServer
from archkeel.cli.core_frame import CoreError
from archkeel.cli.core_json import CoreRefused

PANEL = "document.querySelector('#verification-status')?.dataset.status"


@pytest.mark.usefixtures("studio_assets")
def test_the_view_shows_a_fail_beside_an_unknown_and_goes_historical(
    release_core: Path, tmp_path: Path
) -> None:
    files = _plants()
    files[ENTITIES] = files[ENTITIES] + EVAL_LINE
    with _scan(release_core, tmp_path / "cache", files) as scan:
        server = _ExplorerServer(scan.snapshot, scan.root, 0, fingerprint=scan.fingerprint)
        with server, ThreadPoolExecutor() as pool, browser(tmp_path / "profile") as page:
            running = pool.submit(server.serve_forever)
            try:
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait(READY, 60)
                page.evaluate("document.getElementById('studio-more').open = true")
                page.evaluate("document.getElementById('verification').open = true")
                page.wait(f"{PANEL} === 'FAIL'", timeout=15)
                assert (
                    page.evaluate("document.getElementById('verification-kind').dataset.kind")
                    == "current"
                )
                counts = page.evaluate(
                    "[...document.querySelectorAll('#verification-counts li')]"
                    ".map(li => li.dataset.verdict + ':' + li.textContent.split(': ')[1])"
                )
                assert {row.split(":")[0] for row in counts} == {
                    "PASS",
                    "CONDITIONAL_PASS",
                    "UNKNOWN",
                    "FAIL",
                }
                assert int(dict(row.split(":") for row in counts)["FAIL"]) >= 1
                assert int(dict(row.split(":") for row in counts)["UNKNOWN"]) >= 1
                assert (
                    page.evaluate("document.querySelectorAll('#verification-findings li').length")
                    >= 1
                )
                assert (
                    page.evaluate("document.querySelectorAll('#verification-unknown li').length")
                    >= 1
                )
                # The inspector text of a finding: the rationale of its rule, as the frame publishes it.
                shown = page.evaluate(
                    "document.querySelector('#verification-findings details').textContent"
                )
                assert "Rationale: " in shown and "none published for this rule" not in shown
                # A verdict filter keeps the section of that verdict only.
                page.evaluate(
                    "const select = document.getElementById('verification-verdict');"
                    "select.value = 'UNKNOWN';"
                    "select.dispatchEvent(new Event('change', { bubbles: true }))"
                )
                page.wait("document.querySelector('[aria-label=\"Findings\"]').hidden", timeout=5)
                assert not page.evaluate(
                    "document.querySelector('[aria-label=\"Undecided rules\"]').hidden"
                )
                # A changed tree: a new load of the page reads the same snapshot as historical.
                (scan.root / ENTITIES).write_text("# changed after the scan\n", encoding="utf-8")
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait(READY, 60)
                page.evaluate("document.getElementById('studio-more').open = true")
                page.evaluate("document.getElementById('verification').open = true")
                page.wait(
                    "document.getElementById('verification-kind')?.dataset.kind === 'historical'",
                    15,
                )
                assert "not proven" in page.evaluate(
                    "document.getElementById('verification-kind').textContent"
                )
            finally:
                server.shutdown()
                running.result(timeout=5)


@pytest.mark.usefixtures("studio_assets")
def test_a_finding_navigates_to_its_components_and_the_violating_edge_is_drawn(
    release_core: Path, tmp_path: Path
) -> None:
    """Real core: the ids of the finding and the ids of the map are the same elements."""
    with _scan(release_core, tmp_path / "cache", _plants()) as scan:
        findings = scan.ask("verification", limit=50)["verification"]["findings"]
        row = next(finding for finding in findings if finding["rule"] == "DEP-MODEL-NO-STORE")
        assert (row["source_element"], row["target_element"]) == (
            "component:model",
            "component:store",
        )
        assert row["source_module_element"] == "module:shop.model.entities"
        map_ids = {
            item["id"] for item in scan.ask("map", parent="system", view="components")["items"]
        }
        assert {row["source_element"], row["target_element"]} <= map_ids
        server = _ExplorerServer(scan.snapshot, scan.root, 0, fingerprint=scan.fingerprint)
        with server, ThreadPoolExecutor() as pool, browser(tmp_path / "profile") as page:
            running = pool.submit(server.serve_forever)
            try:
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait(READY, 60)
                # The violation is an import: the Imports facet draws it, in the fail colour.
                page.evaluate(
                    "document.querySelector('#map-facets [data-facet=\"imports\"]').click()"
                )
                drawn = "document.querySelectorAll('.react-flow__edge.ak-wb-edge-violation')"
                page.wait(f"{drawn}.length >= 1", timeout=20)
                assert (
                    page.evaluate(
                        "getComputedStyle(document.querySelector("
                        "'.ak-wb-edge-violation .react-flow__edge-path')).strokeWidth"
                    )
                    == "3px"
                )
                page.evaluate("document.getElementById('studio-more').open = true")
                page.evaluate("document.getElementById('verification').open = true")
                page.wait(f"{PANEL} === 'FAIL'", timeout=15)
                page.evaluate(
                    "[...document.querySelectorAll('#verification-findings li')]"
                    ".find(li => li.dataset.rule === 'DEP-MODEL-NO-STORE')"
                    ".querySelector('button').click()"
                )
                page.wait(
                    "document.querySelector('#scope-breadcrumbs')?.innerText.endsWith('model')",
                    timeout=10,
                )
            finally:
                server.shutdown()
                running.result(timeout=5)


@pytest.mark.usefixtures("studio_assets")
def test_a_failed_rescan_leaves_the_old_snapshot_historical_and_never_current(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A good scan, then a broken node file: the rescan is refused; Studio keeps the old one."""
    cache = tmp_path / "cache"
    with _scan(release_core, cache, {}) as scan:
        before = sorted(cache.rglob("*.sqlite3"))
        (scan.root / "shop/.archkeel.json").write_text("{ not json", encoding="utf-8")
        options = parse(["explore", "--config", SHOP_PART, "--root", str(scan.root), "--no-open"])
        launched: list[tuple[object, ...]] = []
        monkeypatch.setattr(core_explorer, "launch", lambda *args: launched.append(args) or 0)
        core_only._explore(options, OutputMode.JSON)
        _, _, project, binary, scan_again, _ = launched[0]
        with pytest.raises((CoreError, CoreRefused)):
            core_explorer._prepare_snapshot(project, binary, scan_again, observed=False)
        assert sorted(cache.rglob("*.sqlite3")) == before, "a refused scan publishes no snapshot"
        server = _ExplorerServer(scan.snapshot, scan.root, 0, fingerprint=scan.fingerprint)
        with server, ThreadPoolExecutor() as pool, browser(tmp_path / "profile") as page:
            running = pool.submit(server.serve_forever)
            try:
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait("document.querySelector('#architecture-notice') !== null", 60)
                page.evaluate("document.getElementById('studio-more')?.setAttribute('open', '')")
                page.evaluate("document.getElementById('verification')?.setAttribute('open', '')")
                page.wait("document.getElementById('verification-kind') !== null", 20)
                kinds = page.evaluate(
                    "[...document.querySelectorAll('[data-kind]')].map(node => node.dataset.kind)"
                )
                assert kinds == ["historical"]
                text = page.evaluate("document.getElementById('verification-kind').textContent")
                assert "not proven to match the tree now" in text
                assert "Current verification" not in page.evaluate("document.body.innerText")
            finally:
                server.shutdown()
                running.result(timeout=5)
