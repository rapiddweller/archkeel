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
import shutil
import sqlite3
from collections.abc import Iterator
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
from pathlib import Path

import pytest
from contract_projects import project, rule
from contract_tree import grants, node, provides
from explorer_support import browser
from shop_system import SHOP_PART
from studio_dataset import READY
from test_explorer_verdict import ENTITIES, EVAL_LINE, Scan, _plants, _scan

from archkeel.cli import core_explorer, core_only
from archkeel.cli.core_arguments import OutputMode, parse
from archkeel.exchange.core_frame import CoreError
from archkeel.exchange.core_json import CoreRefused
from archkeel.exchange.scan import discovery_reason
from archkeel.explorer.http.server import _ExplorerServer
from archkeel.explorer.publish import prepare as publisher
from archkeel.explorer.publish.current_store import check_store_identity

PANEL = "document.querySelector('#verification-status')?.dataset.status"


@pytest.mark.usefixtures("studio_assets")
def test_diagnostic_filter_keeps_importers_on_later_pages(
    tmp_path: Path, native_schema: str
) -> None:
    from studio_dataset import open_studio, studio
    from test_explorer_verdict import _rows, _synthetic
    from test_explorer_verification import _verification_payload, _with_verification_rows

    scan = _synthetic(tmp_path, _rows(tmp_path), native_schema=native_schema)
    gaps = [
        {
            "id": f"gap-{i}",
            "kind": "source_resolution_gap",
            "source": "collection",
            "reason": f"importer-{i}",
            "detail": "pkg/index.js:2:4" if i in (0, 100) else None,
            "rule": None,
            "action": None,
        }
        for i in range(101)
    ]
    payload = _verification_payload(status="UNKNOWN") | {"gaps": gaps, "gaps_count": len(gaps)}
    _with_verification_rows(scan, payload)
    with studio(tmp_path, scan.snapshot) as (page, url):
        open_studio(page, url)
        page.evaluate("document.getElementById('studio-more').open = true")
        page.evaluate("document.getElementById('verification').open = true")
        first = "document.querySelector('[data-gap-id=\"gap-0\"]')"
        page.wait(f"!!{first}?.querySelector('summary')", timeout=10)
        page.evaluate(f"{first}.querySelector('summary').click()")
        page.evaluate(f"{first}.querySelector('button').click()")
        section = """document.querySelector('section[aria-label="Gaps"]')"""
        page.wait(f"{section}.innerText.includes('2 of 2 gap rows loaded')", timeout=5)
        assert page.evaluate(
            "Array.from(document.querySelectorAll('#verification-gaps li'), li => li.dataset.gapId)"
        ) == ["gap-0", "gap-100"]


@pytest.mark.usefixtures("studio_assets")
def test_the_view_shows_a_fail_beside_an_unknown_and_goes_historical(
    release_core: Path, tmp_path: Path
) -> None:
    files = _plants()
    files[ENTITIES] = files[ENTITIES] + EVAL_LINE
    with _scan(release_core, tmp_path / "cache", files) as scan:
        server = _ExplorerServer(
            scan.snapshot, scan.root, 0, fingerprint=scan.fingerprint, core=lambda: release_core
        )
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
        _, _, project, binary, _ = launched[0]
        with pytest.raises((CoreError, CoreRefused)):
            publisher._prepare_snapshot(project, binary, observed=False)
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
                    "[...document.querySelectorAll('#verification-kind[data-kind]')]"
                    ".map(node => node.dataset.kind)"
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
        _, _, found, binary, scan = launched[0]
        path, _ = publisher._prepare_snapshot(
            found, binary, observed=discovery_reason(found, scan) is not None
        )
        yield Scan(
            root.resolve(),
            path,
            lambda: (
                None
                if (s := check_store_identity(path, root.resolve(), binary)) is None
                else s.identity()
            ),
            lambda later: publisher._prepare_snapshot(
                found, binary, observed=discovery_reason(found, scan) is not None, lease=later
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
    """Keep the review evidence separate from the compact premise that Studio displays."""
    with _explore_scan(
        release_core, tmp_path / "cache", _clean_project(tmp_path / "p")
    ) as base_scan:
        editable = tmp_path / "premise-copy.sqlite3"
        shutil.copy2(base_scan.snapshot, editable)
        connection = sqlite3.connect(editable)
        premise = {"kind": "approved_window", "subject": "app.a:run"}
        approval = {
            "premise_id": "P-REVIEWED",
            "decided_by": "architect",
            "authored_by": "agent",
            "approved_by": "Reviewer",
        }
        premise_row = {"rule": "REQUIRES", **premise, **approval}
        evidence = premise | {"approval": approval | {"pattern_id": "PATTERN-1"}}
        connection.execute(
            "INSERT INTO rule_premise VALUES ('REQUIRES', 0, ?, ?, ?)",
            (approval["premise_id"], premise["kind"], json.dumps(evidence)),
        )
        view_raw = connection.execute(
            "SELECT verdict_view_json FROM verification_summary"
        ).fetchone()[0]
        view = json.loads(view_raw)
        pub = view["published"]
        pub["premises"] = [premise_row]
        pub["applied_premises"] = 1
        pub["rules"] = [
            row | ({"status": "CONDITIONAL_PASS"} if row["id"] == "REQUIRES" else {})
            for row in pub["rules"]
        ]
        connection.execute(
            "UPDATE verification_summary SET verdict_view_json=?", (json.dumps(view),)
        )
        connection.execute(
            "UPDATE rule_verdict SET status='CONDITIONAL_PASS', "
            "body_json=json_set(body_json, '$.status', 'CONDITIONAL_PASS') WHERE id='REQUIRES'"
        )
        connection.commit()
        connection.close()
        scan = Scan(base_scan.root, editable, base_scan.fingerprint, base_scan.rescan)
        assert scan.ask("verification")["verification"]["premises"] == [premise_row]
        basis = scan.ask("engineering_review", view="contract", rule="REQUIRES")
        (link,) = [row for row in basis["items"] if row["kind"] == "premise"]
        assert (link["premise"], link["declaration"]) == ("P-REVIEWED", "PATTERN-1")
        shown = {row["id"]: row for row in _open_rules(scan, tmp_path)}
    assert shown["REQUIRES"]["verdict"] == "CONDITIONAL_PASS"
    assert shown["ASSIGNMENT"]["verdict"] == "PASS" and not shown["ASSIGNMENT"]["premises"]
    [text] = shown["REQUIRES"]["premises"]
    assert "P-REVIEWED" in text and "app.a:run" in text and "approved by Reviewer" in text
