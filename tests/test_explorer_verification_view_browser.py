# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The Studio verification view shows the published result: real core, snapshot, query, page.

A shop with proven violations and an unmeasured `eval` shows a FAIL beside an UNKNOWN. A changed
tree makes the same snapshot historical. Not claimed: the diagram highlight (it needs the component
ids of the map and the findings to be equal; the pairs are tested in `tests/ts/verification_model`).
"""

from __future__ import annotations

import json
import sqlite3
from collections.abc import Iterator
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
from pathlib import Path

import pytest
from explorer_support import browser
from shop_system import SHOP_PART
from studio_dataset import READY
from test_explorer_verdict import ENTITIES, EVAL_LINE, Scan, _plants, _scan
from v6_projects import project, rule
from v6_tree import grants, node, provides

from archkeel.cli import core_explorer, core_only
from archkeel.cli.core_arguments import OutputMode, parse
from archkeel.cli.core_explorer_http import _ExplorerServer
from archkeel.cli.core_explorer_identity import current_identity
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
                # The text of a finding: the rationale of its rule, as the frame publishes it.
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
        location = row["locations"][0]
        assert location["path"] == "shop/model/entities.py" and location["line"] == 11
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
                transform = "document.querySelector('.react-flow__viewport').style.transform"
                for facet in ("structure", "imports"):
                    page.facet(facet)
                    page.wait(
                        "document.querySelector('[data-facet=structure]').ariaPressed === 'true'"
                        if facet == "structure"
                        else "document.querySelector('#map-facets select').value === "
                        + json.dumps(facet)
                    )
                    page.wait("new Promise(resolve => setTimeout(() => resolve(true), 500))")
                    before_pan = page.evaluate(transform)
                    point = page.evaluate(
                        "(() => { const r = document.querySelector('.react-flow__pane')"
                        ".getBoundingClientRect(); return {x: r.left + 30, y: r.top + 30}; })()"
                    )
                    page.send("Input.dispatchMouseEvent", type="mouseMoved", **point)
                    page.send(
                        "Input.dispatchMouseEvent",
                        type="mousePressed",
                        **point,
                        button="left",
                        buttons=1,
                        clickCount=1,
                    )
                    moved = {"x": point["x"] + 45, "y": point["y"] + 30}
                    page.send(
                        "Input.dispatchMouseEvent",
                        type="mouseMoved",
                        **moved,
                        button="left",
                        buttons=1,
                    )
                    page.send(
                        "Input.dispatchMouseEvent",
                        type="mouseReleased",
                        **moved,
                        button="left",
                        clickCount=1,
                    )
                    page.wait(f"{transform} !== {before_pan!r}")
                    page.evaluate("document.querySelector('[aria-label=\"Zoom In\"]').click()")
                    page.wait("new Promise(resolve => setTimeout(() => resolve(true), 300))")
                    before = page.evaluate(transform)
                    page.evaluate(
                        "document.querySelector('[data-verif-action=violations]').click()"
                    )
                    page.wait("document.querySelector('#verification').open")
                    page.evaluate("document.querySelector('[aria-label=\"Zoom In\"]').click()")
                    page.wait(f"{transform} !== {before!r}")
                    page.evaluate("document.querySelector('.verification-close-btn').click()")
                    page.wait("!document.querySelector('#verification').open")
                    page.wait(f"{transform} === {before!r}", timeout=5)
                # The violation is an import: the Imports facet draws it, in the fail colour.
                page.facet("imports")
                drawn = "document.querySelectorAll('.react-flow__edge.ak-wb-edge-violation')"
                page.wait(f"{drawn}.length >= 1", timeout=20)
                # The edge is drawn in the fail colour: its stroke is the colour of `--fail`.
                stroke = page.evaluate(
                    "getComputedStyle(document.querySelector("
                    "'.ak-wb-edge-violation .react-flow__edge-path')).stroke"
                )
                fail = page.evaluate(
                    "(() => { const probe = document.createElement('span');"
                    "probe.style.color = 'var(--fail)';"
                    "document.querySelector('.studio-shell').append(probe);"
                    "const color = getComputedStyle(probe).color;"
                    "probe.remove(); return color; })()"
                )
                assert stroke == fail != ""
                edges = ".react-flow__edge[role=button]"
                page.wait(f"document.querySelectorAll('{edges}').length >= 2", timeout=10)
                for index, key, code, number in ((0, "Enter", "Enter", 13), (1, " ", "Space", 32)):
                    page.evaluate(f"document.querySelectorAll('{edges}')[{index}].focus()")
                    for action in ("keyDown", "keyUp"):
                        page.send(
                            "Input.dispatchKeyEvent",
                            type=action,
                            key=key,
                            code=code,
                            windowsVirtualKeyCode=number,
                            nativeVirtualKeyCode=number,
                        )
                    page.wait(
                        f"document.querySelectorAll('{edges}')[{index}]"
                        ".getAttribute('aria-selected') === 'true'",
                        timeout=10,
                    )
                page.wait("!!document.querySelector('[data-verif-action=violations]')", timeout=10)
                before = page.evaluate(
                    "document.querySelector('.studio-whiteboard').getBoundingClientRect().height"
                )
                viewport = page.evaluate(
                    "document.querySelector('.react-flow__viewport').style.transform"
                )
                page.evaluate(
                    "document.querySelector('[data-verif-action=violations]')"
                    ".closest('details').open = true"
                )
                page.evaluate(
                    "document.querySelector('[data-verif-action=violations]').focus(); "
                    "document.activeElement.click()"
                )
                page.wait("document.querySelector('#verification').open", timeout=10)
                after = page.evaluate(
                    "document.querySelector('.studio-whiteboard').getBoundingClientRect().height"
                )
                assert after >= before * 0.8, (before, after)
                page.evaluate("document.querySelector('.verification-close-btn').click()")
                page.wait("!document.querySelector('#verification').open", timeout=10)
                page.wait(
                    "document.activeElement?.dataset.verifAction === 'violations'", timeout=10
                )
                page.wait(
                    "document.querySelector('.react-flow__viewport').style.transform === "
                    f"{viewport!r}",
                    timeout=10,
                )
                page.evaluate("document.querySelector('[data-verif-action=violations]').click()")
                page.wait(f"{PANEL} === 'FAIL'", timeout=15)
                row = (
                    "[...document.querySelectorAll('#verification-findings li')]"
                    ".find(li => li.dataset.rule === 'DEP-MODEL-NO-STORE')"
                )

                def click(label: str) -> None:
                    page.evaluate(
                        f"{row}.querySelectorAll('button').forEach("
                        f"b => b.textContent.startsWith({label!r}) && b.click())"
                    )

                # The dependency: the inspector shows the selected edge between the two components.
                click("Dependency")
                page.wait(
                    "(document.querySelector('#selection-details')?.innerText ?? '')"
                    ".includes('model') && document.querySelector('#selection-details')"
                    ".innerText.includes('store')",
                    timeout=10,
                )
                page.wait(
                    "[...document.querySelectorAll('.react-flow__edge[aria-selected=true]')]"
                    ".some(edge => edge.getAttribute('aria-label')?.includes('model') && "
                    "edge.getAttribute('aria-label')?.includes('store'))",
                    timeout=10,
                )
                # The finding opens the exact source line it cites.
                page.evaluate(f"{row}.querySelector('.inspector-source-trigger').click()")
                page.wait(
                    f"{row}.querySelector('.source pre .marked')?.textContent.startsWith('11:')",
                    timeout=10,
                )
                assert (
                    page.evaluate(f"{row}.querySelector('.source h2').textContent")
                    == location["path"]
                )
                # The source location: the inspector shows the module that holds the import.
                click("Source")
                page.wait(
                    "document.querySelector('#selection-details h2')"
                    "?.textContent.includes('entities')",
                    timeout=10,
                )
                # The component: the scope of `model` opens.
                click("model")
                page.wait(
                    "document.querySelector('#scope-breadcrumbs')?.innerText.endsWith('model')",
                    timeout=10,
                )
            finally:
                server.shutdown()
                running.result(timeout=5)


@pytest.mark.usefixtures("studio_assets")
def test_a_failed_rescan_leaves_the_old_snapshot_historical_and_never_current(
    release_core: Path, tmp_path: Path
) -> None:
    """A good scan, then a broken node file: the rescan is refused; Studio keeps the old one."""
    cache = tmp_path / "cache"
    with _scan(release_core, cache, {}) as scan:
        before = sorted(cache.rglob("*.sqlite3"))
        (scan.root / "shop/.archkeel.json").write_text("{ not json", encoding="utf-8")
        options = parse(["explore", "--config", SHOP_PART, "--root", str(scan.root), "--no-open"])
        launched: list[tuple[object, ...]] = []
        # A nested context: it restores `launch` before the context of `_scan` does.
        with pytest.MonkeyPatch.context() as patch:
            patch.setattr(core_explorer, "launch", lambda *args: launched.append(args) or 0)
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


@pytest.mark.usefixtures("studio_assets")
def test_an_unknown_run_never_shows_a_pass_and_names_what_is_missing(
    release_core: Path, tmp_path: Path
) -> None:
    """Replaces: no box, cell or edge of an UNKNOWN run shows PASS (the retired page)."""
    # A module that cannot be read: every rule is undecided, none passes and none fails.
    project_root = _clean_project(tmp_path / "p", "def broken(:\n")
    with _explore_scan(release_core, tmp_path / "cache", project_root) as scan:
        server = _ExplorerServer(scan.snapshot, scan.root, 0, fingerprint=scan.fingerprint)
        with server, ThreadPoolExecutor() as pool, browser(tmp_path / "profile") as page:
            running = pool.submit(server.serve_forever)
            try:
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait(READY, 60)
                page.evaluate("document.getElementById('studio-more').open = true")
                page.evaluate("document.getElementById('verification').open = true")
                page.wait(f"{PANEL} === 'UNKNOWN'", timeout=15)
                assert not page.evaluate("document.querySelector('[data-status=\"PASS\"]')")
                assert page.evaluate(
                    "document.getElementById('verification-status').innerText.startsWith('UNKNOWN')"
                )
                assert (
                    page.evaluate("document.querySelectorAll('#verification-unknown li').length")
                    >= 1
                )
                assert (
                    page.evaluate("document.querySelectorAll('#verification-gaps li').length") >= 1
                )
                assert (
                    page.evaluate("document.querySelectorAll('.ak-wb-edge-violation').length") == 0
                )
            finally:
                server.shutdown()
                running.result(timeout=5)


def _clean_project(root: Path, extra: str = "") -> Path:
    """Two components with one granted edge and two rules that both pass: a run with only PASS.

    `extra` is added to module `b`: a line that cannot be read leaves every rule undecided.
    """
    files = {
        "src/app/__init__.py": "",
        "src/app/a/__init__.py": "from app.b import value\n",
        "src/app/b/__init__.py": f"value = 1\n{extra}",
    }
    provided = {"b": {"value": "app.b:value"}}
    grant = grants([{"component": "b", "rationale": "A reads the value of B."}], provided)
    nodes = {
        "src/app/a": node("a", requires=grant),
        "src/app/b": node("b", provides=provides(provided["b"])),
    }
    rules = [
        rule("ASSIGNMENT", "complete_assignment", source="app", rationale="Every module is owned."),
        rule("REQUIRES", "complete_requires", rationale="Every dependency is granted."),
    ]
    return project(root, "python", files, rules=rules, nodes=nodes)


@contextmanager
def _explore_scan(core: Path, cache: Path, root: Path) -> Iterator[Scan]:
    """Publish the snapshot of a project as `archkeel explore` does."""
    launched: list[tuple[object, ...]] = []
    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(core_only, "locate_core", lambda: core)
        patch.setenv("XDG_CACHE_HOME", str(cache))
        patch.setattr(core_explorer, "launch", lambda *args: launched.append(args) or 0)
        core_only._explore(parse(["explore", "--root", str(root), "--no-open"]), OutputMode.TEXT)
        _, _, found, binary, scan, verified = launched[0]
        path, _ = core_explorer._prepare_snapshot(found, binary, scan, observed=not verified)
        yield Scan(
            root.resolve(),
            path,
            lambda: current_identity(found, binary),
            lambda later: core_explorer._prepare_snapshot(
                found, binary, scan, observed=not verified, lease=later
            ),
        )


def _open_rules(scan: Scan, tmp_path: Path) -> list[dict]:
    """The rules list of the panel: id, verdict, rationale text and premise lines of each item."""
    server = _ExplorerServer(scan.snapshot, scan.root, 0, fingerprint=scan.fingerprint)
    with server, ThreadPoolExecutor() as pool, browser(tmp_path / "profile") as page:
        running = pool.submit(server.serve_forever)
        try:
            page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
            page.wait(READY, 60)
            page.evaluate("document.getElementById('studio-more').open = true")
            page.evaluate("document.getElementById('verification').open = true")
            page.wait("document.querySelectorAll('#verification-rules li').length > 0", timeout=15)
            return page.evaluate(
                "[...document.querySelectorAll('#verification-rules li')].map(li => ({"
                "id: li.dataset.rule, verdict: li.dataset.verdict,"
                "text: li.querySelector('details').textContent,"
                "premises: [...li.querySelectorAll('[data-premise]')].map(p => p.textContent)}))"
            )
        finally:
            server.shutdown()
            running.result(timeout=5)


@pytest.mark.usefixtures("studio_assets")
def test_a_clean_run_lists_every_passed_rule_with_its_rationale(
    release_core: Path, tmp_path: Path
) -> None:
    with _explore_scan(release_core, tmp_path / "cache", _clean_project(tmp_path / "p")) as scan:
        stated = {
            row["id"]: row["rationale"] for row in scan.ask("verification")["verification"]["rules"]
        }
        shown = _open_rules(scan, tmp_path)
    assert stated["ASSIGNMENT"] and stated["REQUIRES"]
    assert [row["id"] for row in shown] == sorted(stated)
    assert {row["verdict"] for row in shown} == {"PASS"}
    for row in shown:
        # A built-in rule states no rationale: the panel says so and invents none.
        text = stated[row["id"]] or "none published for this rule"
        assert f"Rationale: {text}" in row["text"], row


@pytest.mark.usefixtures("studio_assets")
def test_a_rule_under_a_premise_shows_its_premise_beside_the_verdict(
    release_core: Path, tmp_path: Path
) -> None:
    """No fixture carries the human evidence of an approval, so the premise is written into the
    stored frame of a real clean scan: the panel is tested on the published words, not on a core."""
    with _explore_scan(release_core, tmp_path / "cache", _clean_project(tmp_path / "p")) as scan:
        connection = sqlite3.connect(scan.snapshot)
        document = json.loads(connection.execute("SELECT document FROM frame").fetchone()[0])
        published = document["verification"]
        published["premises"] = [
            {
                "rule": "REQUIRES",
                "kind": "window_approval",
                "subject": "app.a:run",
                "premise_id": "P-REVIEWED",
                "decided_by": "architect",
                "authored_by": "agent",
                "approved_by": "Reviewer",
            }
        ]
        published["rules"] = [
            row | ({"status": "CONDITIONAL_PASS"} if row["id"] == "REQUIRES" else {})
            for row in published["rules"]
        ]
        connection.execute("UPDATE frame SET document = ?", (json.dumps(document),))
        connection.commit()
        connection.close()
        shown = {row["id"]: row for row in _open_rules(scan, tmp_path)}
    assert shown["REQUIRES"]["verdict"] == "CONDITIONAL_PASS"
    assert shown["ASSIGNMENT"]["verdict"] == "PASS" and not shown["ASSIGNMENT"]["premises"]
    [premise] = shown["REQUIRES"]["premises"]
    assert "P-REVIEWED" in premise and "app.a:run" in premise and "approved by Reviewer" in premise
