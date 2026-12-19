# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Compare the two published verification frames without deciding what a missing finding means."""

import json
import sqlite3
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
from pathlib import Path

import pytest
from explorer_support import browser
from test_explorer_verification_view_browser import _clean_project, _explore_scan

from archkeel.exchange.store_schema import CURRENT_STORE_FORMAT
from archkeel.explorer.http.server import _ExplorerServer
from archkeel.explorer.query.comparison import compare_verification
from archkeel.explorer.query.dispatch import query
from archkeel.explorer.query.projections import ProjectionCache
from archkeel.explorer.snapshot.runs import attach_rescan


def test_compare_real_rescan_in_both_directions(release_core: Path, tmp_path: Path) -> None:
    root = _clean_project(tmp_path / "p")
    with _explore_scan(release_core, tmp_path / "cache", root) as scan, ExitStack() as lease:
        assert scan.rescan
        before = scan.ask("verification")["verification"]
        path = root / "src/app/a/.archkeel.json"
        path.write_text(json.dumps(json.loads(path.read_text()) | {"requires": []}))
        second, _ = scan.rescan(lease)
        after = query(second, root, "verification", {})["verification"]
        assert before["status"] == "PASS" and after["status"] == "FAIL"
        assert before["revision"] != after["revision"]
        cache = ProjectionCache()
        delta = compare_verification(second, scan.snapshot, cache=cache)
        assert delta["snapshot"] == second.stem and delta["previous_snapshot"] == scan.snapshot.stem
        assert delta["status"] == "available"
        for summary, frame in [(delta["previous"], before), (delta["current"], after)]:
            for field in ("revision", "status", "scope", "counts", "findings_count", "gaps_count"):
                assert summary[field] == frame[field]
        assert delta["newly_reported"]["count"] == len(after["findings"]) > 0
        assert delta["newly_reported"]["examples"][0]["id"] == after["findings"][0]["id"]
        assert delta["no_longer_reported"]["count"] == delta["persisting"]["count"] == 0
        reverse = compare_verification(scan.snapshot, second, cache=cache)
        assert reverse["no_longer_reported"] == delta["newly_reported"]
        assert reverse["newly_reported"]["count"] == 0


def _snapshot(path: Path, schema: str, ids: list[str | None], **fields: object) -> Path:
    standard_findings = [
        {
            "id": name,
            "rule": "REQUIRES",
            "source": "a",
            "target": "b",
            "status": "FAIL",
            "locations": [{"path": "app.py", "line": i + 1}],
        }
        for i, name in enumerate(ids)
    ]
    scope = fields.get("scope", "complete")
    mode = fields.get("mode", "verification")
    revision = fields.get("revision", {"contract_revision": path.stem})
    findings = fields.get("findings", standard_findings)
    gaps = fields.get("gaps", [])
    counts = fields.get("counts", {"FAIL": 1, "PASS": 0, "CONDITIONAL_PASS": 0, "UNKNOWN": 0})
    coverage = fields.get(
        "coverage",
        [
            {
                "part": "app",
                "states": dict.fromkeys(("source", "windows", "source_calls"), "complete"),
            }
        ],
    )
    with sqlite3.connect(path) as db:
        db.executescript(schema)
        db.execute(
            "INSERT INTO snapshot_meta(format_version,layer,artifact_kind,evidence_key,"
            "decision_key,root,contract_revision,complete) "
            "VALUES (?,'base',?,'source','policy',?,?,1)",
            (CURRENT_STORE_FORMAT, mode, str(path.parent), revision.get("contract_revision")),
        )
        db.execute(
            "INSERT INTO verification_summary"
            "(kind,mode,status,exit_code,scope,rules_violated,unknown_rules,findings_count,gaps_count,"
            "count_fail,count_pass,count_conditional_pass,count_unknown,verdict_view_json) "
            "VALUES ('current',?,'FAIL',1,?,1,0,?,?,?,?,?,?,?)",
            (
                mode,
                scope,
                fields.get("findings_count", len(ids)),
                fields.get("gaps_count", 0),
                *(counts.get(name, -1) for name in ("FAIL", "PASS", "CONDITIONAL_PASS", "UNKNOWN")),
                json.dumps({"published": {"gaps": gaps, "coverage": coverage}}),
            ),
        )
        db.executemany(
            "INSERT INTO violation(id,rule,finding_id,status,body_json) VALUES (?,?,?,?,?)",
            [
                (
                    f"{index:08d}",
                    item.get("rule", "REQUIRES"),
                    item.get("id"),
                    "FAIL",
                    json.dumps(item),
                )
                for index, item in enumerate(findings)
            ],
        )
    return path


def test_identify_by_published_id_even_after_reordering_and_coverage_loss(
    tmp_path: Path, native_schema: str
) -> None:
    old = _snapshot(tmp_path / "before.sqlite", native_schema, ["keep", "gone"])
    new = _snapshot(
        tmp_path / "after.sqlite",
        native_schema,
        ["new", "keep"],
        scope="incomplete",
        gaps_count=1,
        gaps=[{"id": "missing"}],
    )
    result = compare_verification(new, old)
    assert result["coverage_changed"] is True
    assert result["previous"]["gaps_count"] == 0 and result["current"]["gaps_count"] == 1
    assert result["persisting"]["examples"][0]["id"] == "keep"
    assert result["persisting"]["examples"][0]["location"] == {"path": "app.py", "line": 2}
    assert result["newly_reported"]["examples"][0]["id"] == "new"
    assert result["no_longer_reported"]["examples"][0]["id"] == "gone"
    assert "does not prove" in result["caution"]


def test_limit_examples_not_counts_and_keep_unknown_coverage(
    tmp_path: Path, native_schema: str
) -> None:
    old = _snapshot(tmp_path / "before.sqlite", native_schema, ["keep"])
    ids = ["keep", *(f"item-{i}" for i in range(1200))]
    new = _snapshot(
        tmp_path / "after.sqlite", native_schema, ids, coverage=[{"part": "app", "states": None}]
    )
    result = compare_verification(new, old)
    assert result["coverage_changed"] is None
    assert result["newly_reported"]["count"] == 1200
    assert 0 < len(result["newly_reported"]["examples"]) < 1200
    assert result["newly_reported"]["truncated"] is True
    assert len(json.dumps(result).encode()) <= 16 * 1024


@pytest.mark.parametrize(
    ("ids", "fields"),
    [
        (["x", "x"], {}),
        ([None], {}),
        ([" "], {}),
        (["x"], {"revision": {"contract_digest": "old"}}),
        (["x"], {"findings_count": 4}),
        (["x"], {"counts": {"FAIL": 1}}),
        (["x"], {"gaps_count": 1}),
        (["x"], {"findings": [{"id": "x"}]}),
        (["x"], {"mode": "discovery"}),
        (["x"], {"mode": "target"}),
    ],
)
def test_unreliable_identity_or_incomplete_rows_give_no_delta(
    tmp_path: Path, native_schema: str, ids: list[str | None], fields: dict[str, object]
) -> None:
    current = _snapshot(tmp_path / "current.sqlite", native_schema, ["a"])
    previous = _snapshot(tmp_path / "old.sqlite", native_schema, ids, **fields)
    for result in (
        compare_verification(current, previous),
        compare_verification(previous, current),
    ):
        assert result["status"] == "not_available" and result["reason"]
        assert "newly_reported" not in result and "no_longer_reported" not in result


def test_missing_previous_run_and_mixed_artifacts(tmp_path: Path, native_schema: str) -> None:
    current = _snapshot(tmp_path / "current.sqlite", native_schema, ["a"])
    first = compare_verification(current, None)
    assert first["status"] == "not_available" and first["previous_snapshot"] is None
    for kind in ("discovery", "target"):
        other = _snapshot(tmp_path / f"{kind}.sqlite", native_schema, [], mode=kind)
        assert compare_verification(other, current)["status"] == "not_available"


def test_oversize_example_cannot_hide_counts_or_other_groups(
    tmp_path: Path, native_schema: str
) -> None:
    old = _snapshot(tmp_path / "old.sqlite", native_schema, ["persist"])
    current = _snapshot(tmp_path / "new.sqlite", native_schema, ["persist", "x" * 20000])
    delta = compare_verification(current, old)
    assert delta["newly_reported"] == {"count": 1, "examples": [], "truncated": True}
    assert delta["persisting"]["examples"][0]["id"] == "persist"
    assert len(json.dumps(delta).encode()) <= 16 * 1024


def test_stream_change_with_equal_scope_and_gap_counts(tmp_path: Path, native_schema: str) -> None:
    old = _snapshot(tmp_path / "old.sqlite", native_schema, ["persist"])
    current = _snapshot(
        tmp_path / "new.sqlite",
        native_schema,
        ["persist"],
        coverage=[
            {
                "part": "app",
                "states": {"source": "partial", "windows": "complete", "source_calls": "complete"},
            }
        ],
    )
    delta = compare_verification(current, old)
    assert delta["coverage_changed"] is True
    assert delta["current"]["coverage"][0]["states"]["source"] == "partial"
    assert delta["previous"]["coverage"][0]["states"]["source"] == "complete"


@pytest.mark.usefixtures("studio_assets")
def test_panel_keeps_the_older_result_separate_when_a_grant_returns(
    release_core: Path, tmp_path: Path
) -> None:
    root = _clean_project(tmp_path / "p")
    path = root / "src/app/a/.archkeel.json"
    granted = path.read_text()
    path.write_text(json.dumps(json.loads(granted) | {"requires": []}))
    with _explore_scan(release_core, tmp_path / "cache", root) as scan, ExitStack() as lease:
        assert scan.rescan
        server = _ExplorerServer(scan.snapshot, scan.root, 0, fingerprint=scan.fingerprint)
        with server, ThreadPoolExecutor() as pool, browser(tmp_path / "profile") as page:
            attach_rescan(server, scan.rescan, lease)
            path.write_text(granted)
            server.state.run_rescan()
            running = pool.submit(server.serve_forever)
            try:
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait("document.getElementById('verification-previous') !== null", 15)
                page.evaluate("document.getElementById('verification').open = true")
                comparison = "document.getElementById('verification-comparison')"
                page.wait(
                    f"!!{comparison}?.querySelector('[data-change=no_longer_reported] li')", 10
                )
                details = f"{comparison}.querySelector('[data-change=no_longer_reported]')"
                page.evaluate(f"{details}.querySelector('summary').click()")
                text = page.evaluate(f"{comparison}.innerText")
                assert "REQUIRES" in text and "does not prove" in text
                assert "No longer reported" in text and "Newly reported" in text
                assert "FAIL" in page.evaluate(
                    "document.getElementById('verification-previous').textContent"
                )
                assert (
                    page.evaluate("document.getElementById('verification-status').dataset.status")
                    == "PASS"
                )
            finally:
                server.shutdown()
                running.result(timeout=5)
