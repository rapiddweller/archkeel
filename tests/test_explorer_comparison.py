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
from archkeel.explorer.http.server import StudioServer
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
            "decision_key,root,contract_revision,eval_build,complete) "
            "VALUES (?,'base',?,'source','policy',?,?,?,1)",
            (
                CURRENT_STORE_FORMAT,
                mode,
                str(path.parent),
                revision.get("contract_revision"),
                fields.get("eval_build", "test-engine"),
            ),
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
        elements = fields.get("elements")
        if (
            elements is None
            and findings
            and all(isinstance(f, dict) and f.get("cause") for f in findings)
        ):
            # Default enclosing span for rich fixtures so unrelated tests prove continuity.
            seen_paths = {
                loc["path"]
                for f in findings
                for loc in (f.get("locations") or [])
                if isinstance(loc, dict) and isinstance(loc.get("path"), str) and loc["path"]
            }
            elements = [
                ("function", f"app.billing.pay.total.{p}", p, 1, 200) for p in sorted(seen_paths)
            ]
        if isinstance(elements, list):
            db.executemany(
                "INSERT INTO element(id,name,kind,parent,path,body_end_line,body) "
                "VALUES (?,?,?,?,?,?,?)",
                [
                    (
                        f"el-{i}",
                        name,
                        kind,
                        "mod:billing",
                        None,
                        end,
                        json.dumps(
                            {
                                "declaration_evidence": [
                                    {"path": epath, "line": start, "end_line": end}
                                ]
                            }
                        ),
                    )
                    for i, (kind, name, epath, start, end) in enumerate(elements)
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
        server = StudioServer(scan.snapshot, scan.root, 0, fingerprint=scan.fingerprint)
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


def _rich_finding(
    fid: str,
    line: int,
    *,
    cause: str = "disallowed member read",
    binding: str = "order.count",
    evidence: str | None = None,
    path: str = "billing.py",
    locations: list[dict[str, object]] | None = None,
) -> dict[str, object]:
    return {
        "id": fid,
        "rule": "COMPLETE-REQUIRES",
        "source": "billing",
        "target": "orders",
        "source_component": "billing",
        "target_component": "orders",
        "cause": cause,
        "observed_binding": binding,
        "contract_declaration": "Order.reference",
        "status": "FAIL",
        "evidence": [evidence or f"EV-{fid}"],
        "locations": (
            locations if locations is not None else [{"path": path, "line": line, "column": 4}]
        ),
    }


def test_moved_finding_retains_both_ids_evidence_and_locations(
    tmp_path: Path, native_schema: str
) -> None:
    rev = {"contract_revision": "rev-same"}
    old = _snapshot(
        tmp_path / "before.sqlite",
        native_schema,
        ["old-1"],
        revision=rev,
        findings=[_rich_finding("old-1", 5, evidence="EV-line5")],
    )
    new = _snapshot(
        tmp_path / "after.sqlite",
        native_schema,
        ["new-1"],
        revision=rev,
        findings=[_rich_finding("new-1", 6, evidence="EV-line6")],
    )
    delta = compare_verification(new, old)
    assert delta["status"] == "available"
    assert delta["contract_revision_changed"] is False
    assert delta["coverage_changed"] is False
    assert delta["newly_reported"]["count"] == 1
    assert delta["no_longer_reported"]["count"] == 1
    assert delta["unmatched_new_count"] == 0
    assert delta["unmatched_old_count"] == 0
    assert delta["ambiguous_matches"]["count"] == 0
    assert delta["moved"]["count"] == 1
    item = delta["moved"]["examples"][0]
    assert item["previous_id"] == "old-1" and item["current_id"] == "new-1"
    assert item["previous_evidence"] == ["EV-line5"]
    assert item["current_evidence"] == ["EV-line6"]
    assert item["previous_location"]["line"] == 5
    assert item["current_location"]["line"] == 6


def test_multiplicity_anchor_vs_ambiguity_and_replacement(
    tmp_path: Path, native_schema: str
) -> None:
    rev = {"contract_revision": "rev-same"}
    # Anchored site (line 5 -> line 5 with new ID) + added duplicate (line 10).
    old = _snapshot(
        tmp_path / "old-a.sqlite",
        native_schema,
        ["old-1"],
        revision=rev,
        findings=[_rich_finding("old-1", 5)],
    )
    new_anchored = _snapshot(
        tmp_path / "new-a.sqlite",
        native_schema,
        ["new-1", "new-2"],
        revision=rev,
        findings=[_rich_finding("new-1", 5), _rich_finding("new-2", 10)],
    )
    res_a = compare_verification(new_anchored, old)
    assert res_a["moved"]["count"] == 0
    assert res_a["id_changed"]["count"] == 1
    assert res_a["id_changed"]["examples"][0]["current_id"] == "new-1"
    assert res_a["id_changed"]["examples"][0]["location_changed"] is False
    assert res_a["unmatched_new_count"] == 1
    assert res_a["ambiguous_matches"]["count"] == 0

    # Shifted original + added duplicate without anchor -> ambiguous multiplicity.
    new_shifted = _snapshot(
        tmp_path / "new-s.sqlite",
        native_schema,
        ["new-1", "new-2"],
        revision=rev,
        findings=[_rich_finding("new-1", 6), _rich_finding("new-2", 10)],
    )
    res_s = compare_verification(new_shifted, old)
    assert res_s["moved"]["count"] == 0
    assert res_s["ambiguous_matches"]["count"] == 1
    amb = res_s["ambiguous_matches"]["examples"][0]
    assert amb["reason"] == "ambiguous_multiplicity"
    assert amb["old_count"] == 1 and amb["new_count"] == 2 and amb["extra_new"] == 1

    # Replacement with different binding keeps totals equal but never matches as a move.
    replaced = _snapshot(
        tmp_path / "new-r.sqlite",
        native_schema,
        ["new-r"],
        revision=rev,
        findings=[_rich_finding("new-r", 5, binding="order.secret")],
    )
    res_r = compare_verification(replaced, old)
    assert res_r["moved"]["count"] == 0
    assert res_r["ambiguous_matches"]["count"] == 0
    assert res_r["unmatched_old_count"] == 1 and res_r["unmatched_new_count"] == 1


@pytest.mark.parametrize(
    ("new_fields", "expected_reason"),
    [
        ({"scope": "incomplete", "gaps_count": 1, "gaps": [{"id": "g1"}]}, "coverage_changed"),
        ({"coverage": [{"part": "app", "states": None}]}, "coverage_unknown"),
        ({"revision": {"contract_revision": "rev-other"}}, "contract_revision_changed"),
        ({"findings": [_rich_finding("new-1", 6, locations=[])]}, "missing_location"),
        (
            {"findings": [_rich_finding("new-1", 6) | {"evidence": []}]},
            "missing_evidence",
        ),
    ],
)
def test_uncertainty_prevents_claiming_a_clean_move(
    tmp_path: Path, native_schema: str, new_fields: dict[str, object], expected_reason: str
) -> None:
    base_rev = {"contract_revision": "rev-same"}
    old = _snapshot(
        tmp_path / "old-u.sqlite",
        native_schema,
        ["old-1"],
        revision=base_rev,
        findings=[_rich_finding("old-1", 5)],
    )
    findings = new_fields.pop("findings", [_rich_finding("new-1", 6)])
    revision = new_fields.pop("revision", base_rev)
    new = _snapshot(
        tmp_path / "new-u.sqlite",
        native_schema,
        ["new-1"],
        revision=revision,
        findings=findings,
        **new_fields,
    )
    delta = compare_verification(new, old)
    assert delta["moved"]["count"] == 0
    assert delta["ambiguous_matches"]["count"] == 1
    assert delta["ambiguous_matches"]["examples"][0]["reason"] == expected_reason


def test_comparison_pagination_and_stale_cursor_rejection(
    tmp_path: Path, native_schema: str
) -> None:
    rev = {"contract_revision": "rev-same"}
    old = _snapshot(tmp_path / "old-p.sqlite", native_schema, [], revision=rev, findings=[])
    new_ids = [f"f-{i:02d}" for i in range(12)]
    new = _snapshot(
        tmp_path / "new-p.sqlite",
        native_schema,
        new_ids,
        revision=rev,
        findings=[_rich_finding(fid, i + 1) for i, fid in enumerate(new_ids)],
    )
    seen: list[str] = []
    cursor = ""
    sizes: list[int] = []
    while True:
        page = compare_verification(new, old, group="newly_reported", cursor=cursor, limit=5)
        assert page["status"] == "available" and page["total"] == 12
        sizes.append(len(page["items"]))
        seen.extend(item["id"] for item in page["items"])
        cursor = page["next_cursor"] or ""
        if not cursor:
            break
    assert sizes == [5, 5, 2]
    assert seen == new_ids

    first = compare_verification(new, old, group="newly_reported", limit=5)
    with pytest.raises(ValueError, match="stale or invalid"):
        compare_verification(new, old, group="moved", cursor=first["next_cursor"], limit=5)
    with pytest.raises(ValueError, match="unknown comparison group"):
        compare_verification(new, old, group="bogus")
    with pytest.raises(ValueError, match="limit"):
        compare_verification(new, old, group="newly_reported", limit=True)
    with pytest.raises(ValueError, match="limit"):
        compare_verification(new, old, group="newly_reported", limit=0)
    with pytest.raises(ValueError, match="require group"):
        compare_verification(new, old, cursor="bogus")
    with pytest.raises(ValueError, match="require group"):
        compare_verification(new, old, limit=5)


def test_http_comparison_coerces_decimal_limit_and_rejects_bad_args() -> None:
    from archkeel.explorer.http.server import query_response

    seen: list[tuple[str | None, str, int | None]] = []

    class _Stub:
        def comparison(
            self, group: str | None = None, cursor: str = "", limit: int | None = None
        ) -> dict[str, object]:
            seen.append((group, cursor, limit))
            return {"status": "available"}

    stub = _Stub()
    assert query_response(stub, "comparison", {"group": "moved", "limit": "5"}) == {  # type: ignore[arg-type]
        "status": "available"
    }
    assert seen == [("moved", "", 5)]
    with pytest.raises(ValueError, match="limit must be an integer"):
        query_response(stub, "comparison", {"group": "moved", "limit": "five"})  # type: ignore[arg-type]
    with pytest.raises(ValueError, match="unsupported comparison arguments"):
        query_response(stub, "comparison", {"bogus": "1"})  # type: ignore[arg-type]


def test_multilocation_and_typed_key_discrimination(tmp_path: Path, native_schema: str) -> None:
    rev = {"contract_revision": "rev-same"}
    # Secondary location move is preserved (and invalid secondary entry flags missing_location).
    old_m = _snapshot(
        tmp_path / "old-m.sqlite",
        native_schema,
        ["o1"],
        revision=rev,
        findings=[
            _rich_finding(
                "o1", 5, locations=[{"path": "a.py", "line": 5}, {"path": "b.py", "line": 10}]
            )
        ],
    )
    new_m = _snapshot(
        tmp_path / "new-m.sqlite",
        native_schema,
        ["n1"],
        revision=rev,
        findings=[
            _rich_finding(
                "n1", 5, locations=[{"path": "a.py", "line": 5}, {"path": "b.py", "line": 99}]
            )
        ],
    )
    dm = compare_verification(new_m, old_m)
    assert dm["moved"]["count"] == 1
    assert dm["moved"]["examples"][0]["previous_locations"][1]["line"] == 10
    assert dm["moved"]["examples"][0]["current_locations"][1]["line"] == 99

    bad_loc = _snapshot(
        tmp_path / "bad-m.sqlite",
        native_schema,
        ["n2"],
        revision=rev,
        findings=[_rich_finding("n2", 5, locations=[{"path": "a.py", "line": 5}, {"path": ""}])],
    )
    bad_res = compare_verification(bad_loc, old_m)
    assert bad_res["ambiguous_matches"]["examples"][0]["reason"] == "missing_location"
    assert bad_res["newly_reported"]["examples"][0]["locations"] == [
        {"path": "a.py", "line": 5},
        None,
    ]
    assert bad_res["newly_reported"]["examples"][0]["locations_count"] == 2

    # Full-location anchoring prevents falsely pairing o1 with n1 when locations[1] differs.
    old_2 = _snapshot(
        tmp_path / "old-2.sqlite",
        native_schema,
        ["o1", "o2"],
        revision=rev,
        findings=[
            _rich_finding(
                "o1", 5, locations=[{"path": "a.py", "line": 5}, {"path": "b.py", "line": 10}]
            ),
            _rich_finding(
                "o2", 7, locations=[{"path": "a.py", "line": 7}, {"path": "b.py", "line": 20}]
            ),
        ],
    )
    new_2 = _snapshot(
        tmp_path / "new-2.sqlite",
        native_schema,
        ["n1", "n2"],
        revision=rev,
        findings=[
            _rich_finding(
                "n1", 5, locations=[{"path": "a.py", "line": 5}, {"path": "b.py", "line": 99}]
            ),
            _rich_finding(
                "n2", 8, locations=[{"path": "a.py", "line": 8}, {"path": "b.py", "line": 30}]
            ),
        ],
    )
    d2 = compare_verification(new_2, old_2)
    assert d2["moved"]["count"] == 0 and d2["ambiguous_matches"]["count"] == 1

    # Path step `possible` change and primitive type differences never collide.
    old_p = _snapshot(
        tmp_path / "old-p2.sqlite",
        native_schema,
        ["op"],
        revision=rev,
        findings=[_rich_finding("op", 5) | {"path": [{"from": "a", "to": "b", "possible": False}]}],
    )
    new_p = _snapshot(
        tmp_path / "new-p2.sqlite",
        native_schema,
        ["np"],
        revision=rev,
        findings=[_rich_finding("np", 6) | {"path": [{"from": "a", "to": "b", "possible": True}]}],
    )
    dp = compare_verification(new_p, old_p)
    assert dp["moved"]["count"] == 0 and dp["unmatched_new_count"] == 1

    from archkeel.explorer.query.finding_match import _freeze

    assert _freeze(1) != _freeze(True)
    assert _freeze(0) != _freeze(False)
    assert _freeze(1) != _freeze(1.0)
    assert _freeze([]) != _freeze({})
    assert _freeze({"a": 1}) != _freeze([["a", 1]])
    assert _freeze({1: "a"}) != _freeze({"1": "a"})


def test_gap_content_change_with_equal_counts_flags_coverage_changed(
    tmp_path: Path, native_schema: str
) -> None:
    rev = {"contract_revision": "rev-same"}
    old = _snapshot(
        tmp_path / "old-g.sqlite",
        native_schema,
        ["o1"],
        revision=rev,
        gaps_count=2,
        gaps=[{"id": "g-1", "reason": "a"}, {"id": "g-2", "reason": "b"}],
        findings=[_rich_finding("o1", 5)],
    )
    reordered = _snapshot(
        tmp_path / "reordered-g.sqlite",
        native_schema,
        ["n1"],
        revision=rev,
        gaps_count=2,
        gaps=[{"id": "g-2", "reason": "b"}, {"id": "g-1", "reason": "a"}],
        findings=[_rich_finding("n1", 6)],
    )
    changed_gap = _snapshot(
        tmp_path / "changed-g.sqlite",
        native_schema,
        ["n1"],
        revision=rev,
        gaps_count=2,
        gaps=[{"id": "g-1", "reason": "a"}, {"id": "g-3", "reason": "c"}],
        findings=[_rich_finding("n1", 6)],
    )
    same = compare_verification(reordered, old)
    assert same["gaps_changed"] is False
    assert same["coverage_changed"] is False
    assert same["moved"]["count"] == 1

    diff = compare_verification(changed_gap, old)
    assert diff["gaps_changed"] is True
    assert diff["coverage_changed"] is True
    assert diff["moved"]["count"] == 0
    assert diff["ambiguous_matches"]["examples"][0]["reason"] == "coverage_changed"


def test_rule_unknown_transition_and_engine_build_change(
    tmp_path: Path, native_schema: str
) -> None:
    rev = {"contract_revision": "rev-same"}
    finding = _rich_finding("old-1", 6)

    def _with_meta(
        path: Path,
        ids: list[str],
        findings: list[dict[str, object]],
        *,
        eval_build: str | None,
        rule_status: str,
        unknown_rows: list[dict[str, object]] | None = None,
    ) -> Path:
        _snapshot(path, native_schema, ids, revision=rev, findings=findings)
        with sqlite3.connect(path) as db:
            db.execute("UPDATE snapshot_meta SET eval_build = ?", (eval_build,))
            db.execute(
                "INSERT INTO rule_verdict(id, kind, status, body_json) VALUES (?, ?, ?, ?)",
                ("COMPLETE-REQUIRES", "complete_requires", rule_status, "{}"),
            )
            if unknown_rows is not None:
                raw = db.execute("SELECT verdict_view_json FROM verification_summary").fetchone()[0]
                view = json.loads(raw)
                view["published"]["unknown"] = unknown_rows
                db.execute(
                    "UPDATE verification_summary SET verdict_view_json = ?",
                    (json.dumps(view),),
                )
        return path

    old_fail = _with_meta(
        tmp_path / "r-old.sqlite", ["old-1"], [finding], eval_build="eng-1", rule_status="FAIL"
    )
    new_unk = _with_meta(
        tmp_path / "r-unk.sqlite",
        [],
        [],
        eval_build="eng-1",
        rule_status="UNKNOWN",
        unknown_rows=[{"rule": "COMPLETE-REQUIRES", "why": "no_receipt"}],
    )
    to_unk = compare_verification(new_unk, old_fail)
    assert to_unk["coverage_changed"] is False and to_unk["engine_changed"] is False
    assert to_unk["unmatched_old_count"] == 0 and to_unk["ambiguous_matches"]["count"] == 1
    amb = to_unk["ambiguous_matches"]["examples"][0]
    assert amb["reason"] == "rule_unknown"
    assert amb["previous_rule_status"] == "FAIL"
    assert amb["current_rule_status"] == "UNKNOWN"
    assert amb["unknown_kind"] == "no_receipt"
    assert amb["old_ids"] == ["old-1"] and amb["new_ids"] == []

    from_unk = compare_verification(old_fail, new_unk)
    assert from_unk["unmatched_new_count"] == 0 and from_unk["ambiguous_matches"]["count"] == 1
    assert from_unk["ambiguous_matches"]["examples"][0]["reason"] == "rule_was_unknown"

    same_eng = _with_meta(
        tmp_path / "e-same.sqlite",
        ["new-1"],
        [_rich_finding("new-1", 7)],
        eval_build="eng-1",
        rule_status="FAIL",
    )
    diff_eng = _with_meta(
        tmp_path / "e-diff.sqlite",
        ["new-1"],
        [_rich_finding("new-1", 7)],
        eval_build="eng-2",
        rule_status="FAIL",
    )
    none_eng = _with_meta(
        tmp_path / "e-none.sqlite",
        ["new-1"],
        [_rich_finding("new-1", 7)],
        eval_build=None,
        rule_status="FAIL",
    )
    res_same = compare_verification(same_eng, old_fail)
    assert res_same["engine_changed"] is False and res_same["moved"]["count"] == 1
    res_diff = compare_verification(diff_eng, old_fail)
    assert res_diff["engine_changed"] is True and res_diff["moved"]["count"] == 0
    assert res_diff["ambiguous_matches"]["examples"][0]["reason"] == "engine_changed"
    res_none = compare_verification(none_eng, old_fail)
    assert res_none["engine_changed"] is None and res_none["moved"]["count"] == 0
    assert res_none["ambiguous_matches"]["examples"][0]["reason"] == "engine_unknown"


def test_enclosing_symbol_continuity_blocks_cross_function_move(
    tmp_path: Path, native_schema: str
) -> None:
    rev = {"contract_revision": "rev-same"}
    old = _snapshot(
        tmp_path / "sym-old.sqlite",
        native_schema,
        ["old-1"],
        revision=rev,
        findings=[_rich_finding("old-1", 6, path="billing.py")],
        elements=[("function", "app.billing.pay.total", "billing.py", 5, 6)],
    )
    shifted_same_fn = _snapshot(
        tmp_path / "sym-same.sqlite",
        native_schema,
        ["new-1"],
        revision=rev,
        findings=[_rich_finding("new-1", 7, path="billing.py")],
        elements=[("function", "app.billing.pay.total", "billing.py", 6, 7)],
    )
    moved_res = compare_verification(shifted_same_fn, old)
    assert moved_res["moved"]["count"] == 1
    assert moved_res["moved"]["examples"][0]["previous_enclosing_symbols"] == [
        "function:app.billing.pay.total"
    ]
    assert moved_res["moved"]["examples"][0]["current_enclosing_symbols"] == [
        "function:app.billing.pay.total"
    ]

    # Same file/field/rule moved from total() into a new export() must NOT be reported as moved.
    other_fn = _snapshot(
        tmp_path / "sym-other.sqlite",
        native_schema,
        ["new-2"],
        revision=rev,
        findings=[_rich_finding("new-2", 10, path="billing.py")],
        elements=[
            ("function", "app.billing.pay.total", "billing.py", 5, 6),
            ("function", "app.billing.pay.export", "billing.py", 9, 10),
        ],
    )
    cross_res = compare_verification(other_fn, old)
    assert cross_res["moved"]["count"] == 0
    assert cross_res["unmatched_old_count"] == 1
    assert cross_res["unmatched_new_count"] == 1

    # Missing enclosing element spans leave continuity unproven (never a clean moved pair).
    no_span_old = _snapshot(
        tmp_path / "sym-none-old.sqlite",
        native_schema,
        ["old-1"],
        revision=rev,
        findings=[_rich_finding("old-1", 6, path="billing.py")],
        elements=[],
    )
    no_span_new = _snapshot(
        tmp_path / "sym-none-new.sqlite",
        native_schema,
        ["new-1"],
        revision=rev,
        findings=[_rich_finding("new-1", 7, path="billing.py")],
        elements=[],
    )
    uncertain = compare_verification(no_span_new, no_span_old)
    assert uncertain["moved"]["count"] == 0
    assert uncertain["ambiguous_matches"]["count"] == 1
    assert uncertain["ambiguous_matches"]["examples"][0]["reason"] == "missing_enclosing_symbol"

    # An unrelated None-symbol row in the same bucket must not allow total -> export as moved.
    mixed_old = _snapshot(
        tmp_path / "sym-mix-old.sqlite",
        native_schema,
        ["o1", "o2"],
        revision=rev,
        findings=[
            _rich_finding("o1", 6, path="billing.py"),
            _rich_finding("o2", 10, path="billing.py"),
        ],
        elements=[("function", "app.billing.pay.total", "billing.py", 5, 6)],
    )
    mixed_new = _snapshot(
        tmp_path / "sym-mix-new.sqlite",
        native_schema,
        ["n1", "n2"],
        revision=rev,
        findings=[
            _rich_finding("n1", 12, path="billing.py"),
            _rich_finding("n2", 10, path="billing.py"),
        ],
        elements=[("function", "app.billing.pay.export", "billing.py", 11, 12)],
    )
    mixed = compare_verification(mixed_new, mixed_old)
    assert mixed["moved"]["count"] == 0
    assert mixed["unmatched_old_count"] == 1
    assert mixed["unmatched_new_count"] == 1
    assert mixed["ambiguous_matches"]["count"] == 1
    assert mixed["ambiguous_matches"]["examples"][0]["reason"] == "missing_enclosing_symbol"


def test_rule_hold_change_blocks_unpaired_loss_from_looking_fixed(
    tmp_path: Path, native_schema: str
) -> None:
    rev = {"contract_revision": "rev-same"}
    credit_old = _rich_finding("c-old", 5, binding="Order.credit")
    refund_old = _rich_finding("r-old", 5, binding="Order.refund")
    credit_new = _rich_finding("c-new", 5, binding="Order.credit")
    old = _snapshot(
        tmp_path / "rh-old.sqlite",
        native_schema,
        ["c-old", "r-old"],
        revision=rev,
        findings=[credit_old, refund_old],
    )
    new = _snapshot(
        tmp_path / "rh-new.sqlite",
        native_schema,
        ["c-new"],
        revision=rev,
        findings=[credit_new],
    )
    with sqlite3.connect(new) as db:
        db.execute(
            "INSERT INTO rule_hold(rule,seq,cause,detail,gap_ids_json,gap_ids_total) "
            "VALUES ('COMPLETE-REQUIRES',0,'other','untyped receiver','[]',0)"
        )
    res = compare_verification(new, old)
    assert res["rule_holds_changed"] is True
    assert res["unmatched_old_count"] == 0
    assert res["moved"]["count"] == 0
    assert res["id_changed"]["count"] == 1
    assert res["id_changed"]["examples"][0]["location_changed"] is False
    assert res["ambiguous_matches"]["count"] == 1
    amb = res["ambiguous_matches"]["examples"][0]
    assert amb["reason"] == "rule_hold_changed"
    assert amb["previous_rule_hold_count"] == 0 and amb["current_rule_hold_count"] == 1
    assert amb["old_ids"] == ["r-old"] and amb["new_ids"] == []

    # Reverse direction (1 hold -> 0 holds) also flags rule_hold_changed on unmatched_new.
    rev_res = compare_verification(old, new)
    assert rev_res["unmatched_new_count"] == 0
    assert rev_res["moved"]["count"] == 0
    assert rev_res["id_changed"]["count"] == 1
    assert rev_res["ambiguous_matches"]["examples"][0]["reason"] == "rule_hold_changed"
    assert rev_res["ambiguous_matches"]["examples"][0]["old_ids"] == []
    assert rev_res["ambiguous_matches"]["examples"][0]["new_ids"] == ["r-old"]

    # Paging id_changed works and keeps location_changed=False.
    paged_id = compare_verification(new, old, group="id_changed", limit=5)
    assert paged_id["total"] == 1 and paged_id["items"][0]["location_changed"] is False


def test_paginated_findings_keep_evidence_and_all_locations_and_contract_change_flags_unpaired(
    tmp_path: Path, native_schema: str
) -> None:
    locs = [{"path": "billing.py", "line": 5, "column": 4}, {"path": "orders.py", "line": 9}]
    old = _snapshot(
        tmp_path / "pg-old.sqlite",
        native_schema,
        ["gone-1"],
        revision={"contract_revision": "rev-a"},
        findings=[_rich_finding("gone-1", 5, evidence="EV-gone-1", locations=locs)],
    )
    new = _snapshot(
        tmp_path / "pg-new.sqlite",
        native_schema,
        [],
        revision={"contract_revision": "rev-b"},
        findings=[],
    )
    # Pure contract revision change prevents an unpaired finding from looking fixed.
    res = compare_verification(new, old)
    assert res["contract_revision_changed"] is True
    assert res["unmatched_old_count"] == 0 and res["unmatched_new_count"] == 0
    assert res["ambiguous_matches"]["count"] == 1
    assert res["ambiguous_summary"] == {
        "groups": 1,
        "old_only_groups": 1,
        "new_only_groups": 0,
        "both_sides_groups": 0,
        "old_only_findings": 1,
        "new_only_findings": 0,
        "both_sides_old_findings": 0,
        "both_sides_new_findings": 0,
    }
    amb = res["ambiguous_matches"]["examples"][0]
    assert amb["reason"] == "contract_revision_changed"
    assert amb["old_ids"] == ["gone-1"] and amb["new_ids"] == []

    rev_res = compare_verification(old, new)
    assert rev_res["unmatched_old_count"] == 0 and rev_res["unmatched_new_count"] == 0
    assert rev_res["ambiguous_summary"]["new_only_groups"] == 1
    assert rev_res["ambiguous_summary"]["new_only_findings"] == 1
    assert rev_res["ambiguous_summary"]["old_only_groups"] == 0
    assert rev_res["ambiguous_matches"]["examples"][0]["reason"] == "contract_revision_changed"

    # Paginated single findings preserve evidence IDs and every source location.
    page_old = compare_verification(new, old, group="no_longer_reported", limit=5)
    item = page_old["items"][0]
    assert item["evidence"] == ["EV-gone-1"]
    assert item["locations"] == locs
    assert item["locations_count"] == 2
    assert item["location"] == locs[0]

    page_new = compare_verification(old, new, group="newly_reported", limit=5)
    assert page_new["items"][0]["evidence"] == ["EV-gone-1"]
    assert page_new["items"][0]["locations_count"] == 2


def test_persisting_stable_id_surfaces_changed_observation_value(
    tmp_path: Path, native_schema: str
) -> None:
    rev = {"contract_revision": "rev-same"}

    def _limit_finding(value: int) -> dict[str, object]:
        return {
            "id": "VIO-limit",
            "rule": "FILE-SIZE",
            "source": "src/app/bill.py",
            "target": None,
            "status": "FAIL",
            "cause": "file exceeds its line limit",
            "contract_declaration": "rule:FILE-SIZE",
            "limit_scope": "global",
            "metric": "physical_lines",
            "unit": "file",
            "max": 2,
            "value": value,
            "locations": [],
            "evidence": [],
        }

    small = _snapshot(
        tmp_path / "lim-small.sqlite",
        native_schema,
        ["VIO-limit"],
        revision=rev,
        findings=[_limit_finding(3)],
    )
    larger = _snapshot(
        tmp_path / "lim-larger.sqlite",
        native_schema,
        ["VIO-limit"],
        revision=rev,
        findings=[_limit_finding(5)],
    )
    up = compare_verification(larger, small)
    assert up["persisting"]["count"] == 1
    assert up["persisting_changed_count"] == 1
    row_up = up["persisting"]["examples"][0]
    assert row_up["changed"] is True
    assert row_up["changed_fields"] == ["value"]
    assert row_up["previous_values"] == {"value": 3}
    assert row_up["current_values"] == {"value": 5}

    down = compare_verification(small, larger)
    assert down["persisting_changed_count"] == 1
    row_down = down["persisting"]["examples"][0]
    assert row_down["previous_values"] == {"value": 5}
    assert row_down["current_values"] == {"value": 3}

    same = compare_verification(small, small)
    assert same["persisting_changed_count"] == 0
    row_same = same["persisting"]["examples"][0]
    assert row_same["changed"] is False and "changed_fields" not in row_same

    paged = compare_verification(larger, small, group="persisting", limit=5)
    assert paged["items"][0]["changed"] is True
    assert paged["items"][0]["previous_values"] == {"value": 3}
    assert paged["items"][0]["current_values"] == {"value": 5}

    # AD-4557 selection finding with equal value=4 but changed source and largest_files.
    def _sel_finding(source: str, largest: list[list[object]]) -> dict[str, object]:
        return {
            "id": "VIO-sel",
            "rule": "TOTAL-SIZE",
            "source": source,
            "target": None,
            "status": "FAIL",
            "cause": "selection exceeds its line limit",
            "value": 4,
            "max": 2,
            "largest_files": largest,
            "locations": [],
            "evidence": [],
        }

    sel_a = _snapshot(
        tmp_path / "sel-a.sqlite",
        native_schema,
        ["VIO-sel"],
        revision=rev,
        findings=[_sel_finding("src/app/bill.py", [["src/app/bill.py", 3], ["src/app/pay.py", 1]])],
    )
    sel_b = _snapshot(
        tmp_path / "sel-b.sqlite",
        native_schema,
        ["VIO-sel"],
        revision=rev,
        findings=[_sel_finding("src/app/pay.py", [["src/app/pay.py", 3], ["src/app/bill.py", 1]])],
    )
    sel_cmp = compare_verification(sel_b, sel_a)
    assert sel_cmp["persisting_changed_count"] == 1
    sel_row = sel_cmp["persisting"]["examples"][0]
    assert sel_row["changed"] is True
    assert sel_row["changed_fields"] == ["largest_files", "source"]
    assert sel_row["previous_values"]["source"] == "src/app/bill.py"
    assert sel_row["current_values"]["source"] == "src/app/pay.py"
    assert compare_verification(sel_a, sel_a)["persisting_changed_count"] == 0

    # A 6th persisting row with changed=True is promoted into the 5 summary examples.
    ids_6 = [f"VIO-{i}" for i in range(6)]
    p_old = _snapshot(
        tmp_path / "p6-old.sqlite",
        native_schema,
        ids_6,
        revision=rev,
        findings=[_limit_finding(3) | {"id": fid} for fid in ids_6],
    )
    p_new = _snapshot(
        tmp_path / "p6-new.sqlite",
        native_schema,
        ids_6,
        revision=rev,
        findings=[_limit_finding(5 if fid == "VIO-5" else 3) | {"id": fid} for fid in ids_6],
    )
    p6 = compare_verification(p_new, p_old)
    assert p6["persisting"]["count"] == 6 and p6["persisting_changed_count"] == 1
    assert p6["persisting"]["examples"][0]["id"] == "VIO-5"
    assert p6["persisting"]["examples"][0]["changed"] is True


def test_enclosing_symbol_uses_body_end_line_when_wider_than_declaration_end_line(
    tmp_path: Path, native_schema: str
) -> None:
    rev = {"contract_revision": "rev-same"}

    def _with_split_spans(
        path: Path,
        fid: str,
        finding_line: int,
        elements: list[tuple[str, str, str, int, int, int]],
    ) -> Path:
        _snapshot(
            path,
            native_schema,
            [fid],
            revision=rev,
            findings=[_rich_finding(fid, finding_line, path="lib.rs")],
            elements=[],
        )
        with sqlite3.connect(path) as db:
            db.executemany(
                "INSERT INTO element(id,name,kind,parent,path,body_end_line,body) "
                "VALUES (?,?,?,?,?,?,?)",
                [
                    (
                        f"el-{i}",
                        name,
                        kind,
                        "mod:billing",
                        None,
                        body_end,
                        json.dumps(
                            {
                                "declaration_evidence": [
                                    {"path": epath, "line": start, "end_line": decl_end}
                                ]
                            }
                        ),
                    )
                    for i, (kind, name, epath, start, decl_end, body_end) in enumerate(elements)
                ],
            )
        return path

    # Rust records ident span in declaration_evidence.end_line (10) and body in body_end_line (25).
    old = _with_split_spans(
        tmp_path / "rs-old.sqlite",
        "old-1",
        18,
        [("function", "crate::billing::total", "lib.rs", 10, 10, 25)],
    )
    moved_same_fn = _with_split_spans(
        tmp_path / "rs-moved.sqlite",
        "new-1",
        28,
        [("function", "crate::billing::total", "lib.rs", 20, 20, 35)],
    )
    res_moved = compare_verification(moved_same_fn, old)
    assert res_moved["moved"]["count"] == 1
    assert res_moved["ambiguous_matches"]["count"] == 0
    item = res_moved["moved"]["examples"][0]
    assert item["previous_enclosing_symbols"] == ["function:crate::billing::total"]
    assert item["current_enclosing_symbols"] == ["function:crate::billing::total"]

    # Negative control: finding shifted into a different function must NOT match as moved.
    other_fn = _with_split_spans(
        tmp_path / "rs-other.sqlite",
        "new-2",
        48,
        [
            ("function", "crate::billing::total", "lib.rs", 10, 10, 25),
            ("function", "crate::billing::export", "lib.rs", 40, 40, 55),
        ],
    )
    res_other = compare_verification(other_fn, old)
    assert res_other["moved"]["count"] == 0
    assert res_other["unmatched_old_count"] == 1
    assert res_other["unmatched_new_count"] == 1


def test_ambiguous_matches_chunks_oversized_bucket_without_dropping_members_or_trailing_bucket(
    tmp_path: Path, native_schema: str
) -> None:
    from archkeel.explorer.records.pages import ANSWER_BYTES

    rev = {"contract_revision": "rev-same"}
    old_big = [_rich_finding(f"old-{i:03d}", 10 + i, binding="order.count") for i in range(200)]
    new_big = [_rich_finding(f"new-{i:03d}", 500 + i, binding="order.count") for i in range(200)]
    old_small = [_rich_finding("old-z-0", 10, binding="order.zz_small")]
    new_small = [
        _rich_finding("new-z-0", 511, binding="order.zz_small"),
        _rich_finding("new-z-1", 512, binding="order.zz_small"),
    ]
    span = [("function", "app.billing.pay.total", "billing.py", 1, 1000)]
    old = _snapshot(
        tmp_path / "amb-old.sqlite",
        native_schema,
        [str(r["id"]) for r in old_big + old_small],
        revision=rev,
        findings=old_big + old_small,
        elements=span,
    )
    new = _snapshot(
        tmp_path / "amb-new.sqlite",
        native_schema,
        [str(r["id"]) for r in new_big + new_small],
        revision=rev,
        findings=new_big + new_small,
        elements=span,
    )

    # Summary invariants remain bucket-based.
    summary = compare_verification(new, old)
    assert summary["ambiguous_matches"]["count"] == 2
    assert summary["ambiguous_summary"]["groups"] == 2

    rows: list[dict[str, object]] = []
    cursor = ""
    while True:
        page = compare_verification(new, old, group="ambiguous_matches", cursor=cursor, limit=50)
        assert page["status"] == "available"
        assert len(json.dumps(page).encode()) <= ANSWER_BYTES
        rows.extend(page["items"])
        cursor = page["next_cursor"] or ""
        if not cursor:
            break

    chunks = [r for r in rows if r.get("observed_binding") == "order.count"]
    trailing = [r for r in rows if r.get("observed_binding") == "order.zz_small"]
    assert len(chunks) > 1
    assert len(trailing) == 1
    for key in ("bucket_index", "chunk_index", "chunks_total", "old_offset", "new_offset"):
        assert key not in trailing[0]
    assert trailing[0]["old_ids"] == ["old-z-0"]
    assert trailing[0]["new_ids"] == ["new-z-0", "new-z-1"]

    recovered_old_ids: list[str] = []
    recovered_old_locs: list[object] = []
    recovered_new_ids: list[str] = []
    recovered_new_locs: list[object] = []
    for idx, chunk in enumerate(chunks):
        assert chunk["bucket_index"] == 0
        assert chunk["chunk_index"] == idx
        assert chunk["chunks_total"] == len(chunks)
        assert chunk["old_count"] == 200 and chunk["new_count"] == 200
        assert chunk["extra_old"] == 0 and chunk["extra_new"] == 0
        assert chunk["reason"] == "ambiguous_multiplicity"
        assert chunk["old_offset"] == len(recovered_old_ids)
        assert chunk["new_offset"] == len(recovered_new_ids)
        recovered_old_ids.extend(chunk["old_ids"])
        recovered_old_locs.extend(chunk["old_locations"])
        recovered_new_ids.extend(chunk["new_ids"])
        recovered_new_locs.extend(chunk["new_locations"])

    expected_old_ids = [f"old-{i:03d}" for i in range(200)]
    expected_new_ids = [f"new-{i:03d}" for i in range(200)]
    assert recovered_old_ids == expected_old_ids
    assert recovered_new_ids == expected_new_ids
    assert recovered_old_locs == [
        {"path": "billing.py", "line": 10 + i, "column": 4} for i in range(200)
    ]
    assert recovered_new_locs == [
        {"path": "billing.py", "line": 500 + i, "column": 4} for i in range(200)
    ]

    # Single member exceeding ANSWER_BYTES still reports honest not_available.
    huge_old = [
        _rich_finding("old-huge-" + "x" * 20000, 10, binding="order.huge"),
        _rich_finding("old-small-1", 11, binding="order.huge"),
    ]
    huge_new = [
        _rich_finding("new-huge-1", 20, binding="order.huge"),
        _rich_finding("new-huge-2", 21, binding="order.huge"),
    ]
    old_h = _snapshot(
        tmp_path / "amb-h-old.sqlite",
        native_schema,
        [str(r["id"]) for r in huge_old],
        revision=rev,
        findings=huge_old,
    )
    new_h = _snapshot(
        tmp_path / "amb-h-new.sqlite",
        native_schema,
        [str(r["id"]) for r in huge_new],
        revision=rev,
        findings=huge_new,
    )
    res_h = compare_verification(new_h, old_h, group="ambiguous_matches", limit=50)
    assert res_h["status"] == "not_available"
    assert res_h["reason"] == "Row exceeds the answer limit."


def test_enclosing_symbol_requires_strict_ancestor_chain(
    tmp_path: Path, native_schema: str
) -> None:
    rev = {"contract_revision": "rev-same"}

    def _with_elements(
        path: Path,
        fid: str,
        finding_line: int,
        rows: list[tuple[str, str, str, str, str, int, int]],
    ) -> Path:
        _snapshot(
            path,
            native_schema,
            [fid],
            revision=rev,
            findings=[_rich_finding(fid, finding_line, path="lib.rs")],
            elements=[],
        )
        with sqlite3.connect(path) as db:
            db.executemany(
                "INSERT INTO element(id,name,kind,parent,path,body_end_line,body) "
                "VALUES (?,?,?,?,?,?,?)",
                [
                    (
                        el_id,
                        name,
                        kind,
                        parent,
                        None,
                        end,
                        json.dumps(
                            {
                                "declaration_evidence": [
                                    {"path": epath, "line": start, "end_line": end}
                                ]
                            }
                        ),
                    )
                    for el_id, kind, name, parent, epath, start, end in rows
                ],
            )
        return path

    # Overlapping siblings sharing a parent: shorter span must NOT be picked.
    sib_old = _with_elements(
        tmp_path / "sib-old.sqlite",
        "old-1",
        1,
        [
            ("el-a", "function", "a", "mod:billing", "lib.rs", 1, 1),
            ("el-b", "function", "b", "mod:billing", "lib.rs", 1, 2),
        ],
    )
    sib_new = _with_elements(
        tmp_path / "sib-new.sqlite",
        "new-1",
        1,
        [
            ("el-a", "function", "a", "mod:billing", "lib.rs", 1, 1),
            ("el-b", "function", "b", "mod:billing", "lib.rs", 1, 2),
        ],
    )
    sib_res = compare_verification(sib_new, sib_old)
    assert sib_res["moved"]["count"] == 0
    assert sib_res["id_changed"]["count"] == 0
    assert sib_res["ambiguous_matches"]["count"] == 1
    assert sib_res["ambiguous_matches"]["examples"][0]["reason"] == "missing_enclosing_symbol"

    # Positive control (a): comment shifts finding within a single fn a -> moved.
    single_old = _with_elements(
        tmp_path / "single-old.sqlite",
        "old-1",
        5,
        [("el-a", "function", "a", "mod:billing", "lib.rs", 3, 10)],
    )
    single_new = _with_elements(
        tmp_path / "single-new.sqlite",
        "new-1",
        6,
        [("el-a", "function", "a", "mod:billing", "lib.rs", 4, 11)],
    )
    single_res = compare_verification(single_new, single_old)
    assert single_res["moved"]["count"] == 1
    assert single_res["moved"]["examples"][0]["current_enclosing_symbols"] == ["function:a"]

    # Positive control (b): nested class + method ancestor chain resolves innermost method.
    nested_old = _with_elements(
        tmp_path / "nested-old.sqlite",
        "old-1",
        10,
        [
            ("el-cls", "class", "Billing", "", "lib.rs", 1, 20),
            ("el-m", "method", "Billing.total", "el-cls", "lib.rs", 5, 15),
        ],
    )
    nested_new = _with_elements(
        tmp_path / "nested-new.sqlite",
        "new-1",
        12,
        [
            ("el-cls", "class", "Billing", "", "lib.rs", 3, 22),
            ("el-m", "method", "Billing.total", "el-cls", "lib.rs", 7, 17),
        ],
    )
    nested_res = compare_verification(nested_new, nested_old)
    assert nested_res["moved"]["count"] == 1
    assert nested_res["moved"]["examples"][0]["current_enclosing_symbols"] == [
        "method:Billing.total"
    ]

    # Same element with two declaration_evidence spans inside its parent class still resolves.
    multi_decl_old = _snapshot(
        tmp_path / "mdecl-old.sqlite",
        native_schema,
        ["old-1"],
        revision=rev,
        findings=[_rich_finding("old-1", 10, path="lib.rs")],
        elements=[],
    )
    multi_decl_new = _snapshot(
        tmp_path / "mdecl-new.sqlite",
        native_schema,
        ["new-1"],
        revision=rev,
        findings=[_rich_finding("new-1", 11, path="lib.rs")],
        elements=[],
    )
    for db_path, shift in ((multi_decl_old, 0), (multi_decl_new, 1)):
        with sqlite3.connect(db_path) as db:
            db.executemany(
                "INSERT INTO element(id,name,kind,parent,path,body_end_line,body) "
                "VALUES (?,?,?,?,?,?,?)",
                [
                    (
                        "el-cls",
                        "Billing",
                        "class",
                        "",
                        None,
                        20 + shift,
                        json.dumps(
                            {
                                "declaration_evidence": [
                                    {"path": "lib.rs", "line": 1 + shift, "end_line": 20 + shift}
                                ]
                            }
                        ),
                    ),
                    (
                        "el-m",
                        "Billing.total",
                        "method",
                        "el-cls",
                        None,
                        15 + shift,
                        json.dumps(
                            {
                                "declaration_evidence": [
                                    {"path": "lib.rs", "line": 5 + shift, "end_line": 15 + shift},
                                    {"path": "lib.rs", "line": 6 + shift, "end_line": 14 + shift},
                                ]
                            }
                        ),
                    ),
                ],
            )
    mdecl_res = compare_verification(multi_decl_new, multi_decl_old)
    assert mdecl_res["moved"]["count"] == 1
    assert mdecl_res["moved"]["examples"][0]["current_enclosing_symbols"] == [
        "method:Billing.total"
    ]


def test_gaps_digest_ignores_projection_diagnostic_annotations(
    tmp_path: Path, native_schema: str
) -> None:
    from archkeel.explorer.query.projections import _link_diagnostics

    rev = {"contract_revision": "rev-same"}
    gap_a = {"id": "g-1", "source": "a.py", "kind": "parse", "detail": "same detail"}
    gap_b = {"id": "g-2", "source": "a.py", "kind": "parse", "detail": "same detail"}
    old = _snapshot(
        tmp_path / "dg-old.sqlite",
        native_schema,
        ["o1"],
        revision=rev,
        gaps_count=2,
        gaps=[dict(gap_a), dict(gap_b)],
        findings=[_rich_finding("o1", 5)],
    )
    reversed_gaps = _snapshot(
        tmp_path / "dg-rev.sqlite",
        native_schema,
        ["n1"],
        revision=rev,
        gaps_count=2,
        gaps=[dict(gap_b), dict(gap_a)],
        findings=[_rich_finding("n1", 6)],
    )
    # Confirm _link_diagnostics flips diagnostic_group when order reverses.
    linked_fwd = [dict(gap_a), dict(gap_b)]
    linked_rev = [dict(gap_b), dict(gap_a)]
    _link_diagnostics(linked_fwd)
    _link_diagnostics(linked_rev)
    assert linked_fwd[0]["diagnostic_group"] == "g-1"
    assert linked_rev[0]["diagnostic_group"] == "g-2"

    # Also test when diagnostic_group/diagnostic_total are already stored in published gaps.
    same_cmp = compare_verification(reversed_gaps, old)
    assert same_cmp["gaps_changed"] is False
    assert same_cmp["coverage_changed"] is False
    assert same_cmp["moved"]["count"] == 1

    annotated_old = _snapshot(
        tmp_path / "dg-ann-old.sqlite",
        native_schema,
        ["o1"],
        revision=rev,
        gaps_count=2,
        gaps=linked_fwd,
        findings=[_rich_finding("o1", 5)],
    )
    annotated_rev = _snapshot(
        tmp_path / "dg-ann-rev.sqlite",
        native_schema,
        ["n1"],
        revision=rev,
        gaps_count=2,
        gaps=linked_rev,
        findings=[_rich_finding("n1", 6)],
    )
    ann_cmp = compare_verification(annotated_rev, annotated_old)
    assert ann_cmp["gaps_changed"] is False
    assert ann_cmp["coverage_changed"] is False
    assert ann_cmp["moved"]["count"] == 1

    # Changing a real gap field must still flag gaps_changed and coverage_changed.
    changed_gap = _snapshot(
        tmp_path / "dg-diff.sqlite",
        native_schema,
        ["n1"],
        revision=rev,
        gaps_count=2,
        gaps=[dict(gap_a), gap_b | {"detail": "other detail"}],
        findings=[_rich_finding("n1", 6)],
    )
    diff_cmp = compare_verification(changed_gap, old)
    assert diff_cmp["gaps_changed"] is True
    assert diff_cmp["coverage_changed"] is True
    assert diff_cmp["moved"]["count"] == 0


def test_duplicate_enclosing_symbol_names_are_ambiguous(tmp_path: Path, native_schema: str) -> None:
    rev = {"contract_revision": "rev-same"}

    def _with_methods(
        path: Path,
        fid: str,
        finding_line: int,
        rows: list[tuple[str, str, str, str, str, int, int]],
    ) -> Path:
        _snapshot(
            path,
            native_schema,
            [fid],
            revision=rev,
            findings=[_rich_finding(fid, finding_line, path="Foo.java")],
            elements=[],
        )
        with sqlite3.connect(path) as db:
            db.executemany(
                "INSERT INTO element(id,name,kind,parent,path,body_end_line,body) "
                "VALUES (?,?,?,?,?,?,?)",
                [
                    (
                        el_id,
                        name,
                        kind,
                        parent,
                        None,
                        end,
                        json.dumps(
                            {
                                "declaration_evidence": [
                                    {"path": epath, "line": start, "end_line": end}
                                ]
                            }
                        ),
                    )
                    for el_id, kind, name, parent, epath, start, end in rows
                ],
            )
        return path

    # Two distinct overloaded method IDs sharing ("method", "Foo.bar") in the same class.
    overloads = [
        ("el-cls", "class", "Foo", "", "Foo.java", 1, 40),
        ("el-m1", "method", "Foo.bar", "el-cls", "Foo.java", 5, 15),
        ("el-m2", "method", "Foo.bar", "el-cls", "Foo.java", 20, 30),
    ]
    old = _with_methods(tmp_path / "ov-old.sqlite", "old-1", 10, overloads)
    new = _with_methods(tmp_path / "ov-new.sqlite", "new-1", 25, overloads)
    res = compare_verification(new, old)
    assert res["moved"]["count"] == 0
    assert res["ambiguous_matches"]["count"] == 1
    assert res["ambiguous_matches"]["examples"][0]["reason"] == "missing_enclosing_symbol"

    # Positive control: uniquely named method still resolves and classifies as moved.
    unique_old = _with_methods(
        tmp_path / "uniq-old.sqlite",
        "old-u",
        10,
        [
            ("el-cls", "class", "Foo", "", "Foo.java", 1, 40),
            ("el-u", "method", "Foo.baz", "el-cls", "Foo.java", 5, 15),
        ],
    )
    unique_new = _with_methods(
        tmp_path / "uniq-new.sqlite",
        "new-u",
        12,
        [
            ("el-cls", "class", "Foo", "", "Foo.java", 1, 42),
            ("el-u", "method", "Foo.baz", "el-cls", "Foo.java", 7, 17),
        ],
    )
    res_u = compare_verification(unique_new, unique_old)
    assert res_u["moved"]["count"] == 1
    assert res_u["moved"]["examples"][0]["current_enclosing_symbols"] == ["method:Foo.baz"]


def test_location_anchor_includes_end_line(tmp_path: Path, native_schema: str) -> None:
    rev = {"contract_revision": "rev-same"}

    def _loc(line: int, end_line: int) -> list[dict[str, object]]:
        return [{"path": "billing.py", "line": line, "column": 4, "end_line": end_line}]

    old = _snapshot(
        tmp_path / "end-old.sqlite",
        native_schema,
        ["A", "B"],
        revision=rev,
        findings=[
            _rich_finding("A", 10, locations=_loc(10, 12)),
            _rich_finding("B", 20, locations=_loc(20, 22)),
        ],
    )
    # Counter-example: C has end_line=13 (differs from A's 12), so A->C must NOT anchor.
    new_diff = _snapshot(
        tmp_path / "end-new-diff.sqlite",
        native_schema,
        ["C", "D"],
        revision=rev,
        findings=[
            _rich_finding("C", 10, locations=_loc(10, 13)),
            _rich_finding("D", 40, locations=_loc(40, 42)),
        ],
    )
    res_diff = compare_verification(new_diff, old)
    assert res_diff["moved"]["count"] == 0
    assert res_diff["id_changed"]["count"] == 0
    assert res_diff["ambiguous_matches"]["count"] == 1
    assert res_diff["ambiguous_matches"]["examples"][0]["reason"] == "ambiguous_multiplicity"

    # Positive control: C matches A's full span (10..12), anchoring A->C and pairing B->D.
    new_same = _snapshot(
        tmp_path / "end-new-same.sqlite",
        native_schema,
        ["C", "D"],
        revision=rev,
        findings=[
            _rich_finding("C", 10, locations=_loc(10, 12)),
            _rich_finding("D", 40, locations=_loc(40, 42)),
        ],
    )
    res_same = compare_verification(new_same, old)
    assert res_same["ambiguous_matches"]["count"] == 0
    assert res_same["id_changed"]["count"] == 1
    assert res_same["id_changed"]["examples"][0]["previous_id"] == "A"
    assert res_same["id_changed"]["examples"][0]["current_id"] == "C"
    assert res_same["moved"]["count"] == 1
    assert res_same["moved"]["examples"][0]["previous_id"] == "B"
    assert res_same["moved"]["examples"][0]["current_id"] == "D"
