# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Regression test: large relationship review payloads fit deterministically within 16 KiB."""

from __future__ import annotations

import json
from pathlib import Path

import pytest
from test_explorer_review_query import make_repo, node, req, scan_repo

from archkeel.explorer_queries import query
from archkeel.explorer_review_budget import (
    build_access_conformance_index,
    build_finding_index,
    fit_review_answer,
    match_access_conformance,
    match_indexed_findings,
)


@pytest.fixture(scope="session")
def studio_assets() -> None:
    """Allow API-only review budget tests to run when Studio Node assets are absent."""
    return


def test_access_conformance_cannot_move_between_sites_with_the_same_binding() -> None:
    scope = {"source_component": "consumer", "target_component": "provider"}
    binding = "app.provider.api:run"
    covered = scope | {
        "fact_id": "IMP-1",
        "observed_binding": binding,
        "evidence": ["EVD-1"],
        "verdict": "covered",
    }
    index = build_access_conformance_index([covered])
    site = scope | {"fact_id": "IMP-1", "binding": binding, "evidence_ids": ["EVD-1"]}
    assert match_access_conformance(site, index) == covered
    assert (
        match_access_conformance(site | {"fact_id": "IMP-2", "evidence_ids": ["EVD-2"]}, index)
        is None
    )
    assert match_access_conformance(site | {"fact_id": "IMP-2"}, index) is None
    assert match_access_conformance(site | {"target_component": "other"}, index) is None
    evidence_index = build_access_conformance_index([covered | {"fact_id": None}])
    assert match_access_conformance(site, evidence_index) == covered | {"fact_id": None}
    assert (
        match_access_conformance(site | {"binding": "app.provider.api:other"}, evidence_index)
        is None
    )


def test_relationship_review_large_scope_fits_budget_and_preserves_unfiltered_counts(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "large_edge"
    fn_count = 140
    provider_ops = [{"name": f"pub_{i}", "binding": f"app.provider.api:pub_{i}"} for i in range(40)]
    provider_ops.append(
        {"name": "planned_next", "binding": "app.provider.api:planned_next", "lifecycle": "planned"}
    )
    prov = node("provider", provides=[{"id": "api", "operations": provider_ops}])
    cons = req([f"api.pub_{i}" for i in range(40)] + ["api.planned_next"])

    prov_src = "\n".join(f"def pub_{i}() -> int:\n    return {i}\n" for i in range(fn_count))
    imports = ", ".join(f"pub_{i}" for i in range(fn_count))
    calls = "\n    ".join(f"pub_{i}()" for i in range(fn_count))
    cons_src = f"from app.provider.api import {imports}\n\ndef run() -> None:\n    {calls}\n"

    make_repo(root, cons_src, prov_src, prov, cons)
    snap, fp = scan_repo(root, tmp_path / "cache", release_core, monkeypatch)
    current, digests = fp() or (None, None)

    reply = query(
        snap,
        root,
        "relationship_review",
        {"consumer": "consumer", "provider": "provider", "limit": 200},
        current=current,
        digests=digests,
    )
    encoded = json.dumps(reply).encode("utf-8")
    assert len(encoded) <= 16 * 1024, len(encoded)
    assert reply["truncated"] is True
    # Eval publishes a decision for each granted import in this fixture.
    # A call to the same binding still needs its own conformance evidence.
    assert reply["condition_counts"]["covered"] == 40
    assert reply["condition_counts"]["undecided"] == 40
    assert reply["condition_counts"]["uncovered"] == 200
    assert reply["condition_counts"]["planned_unobserved"] == 1
    assert reply["counts"]["underlying_sites"] == fn_count * 2
    assert reply["counts"]["returned_relationships"] == len(reply["observed_accesses"])
    assert reply["counts"]["returned_rows"] == len(reply["observed_accesses"])
    assert reply["counts"]["returned_relationships"] < reply["counts"]["underlying_sites"]
    assert reply["contract_grants"], "contract_grants should be preserved under budget pressure"
    assert reply["planned_declarations"], "planned_declarations should be preserved under pressure"
    assert reply["next_cursor"] is not None
    drilldown = reply["drilldown"]
    assert drilldown["observed_accesses"]["operation"] == "relationship_review"
    assert drilldown["findings"]["operation"] == "findings"

    # Follow drilldown continuation for observed_accesses until every site is retrieved.
    collected_ids = {s["relation_id"] for s in reply["observed_accesses"]}
    cursor = reply["next_cursor"]
    while cursor:
        nxt = query(
            snap,
            root,
            "relationship_review",
            {"consumer": "consumer", "provider": "provider", "limit": 200, "cursor": cursor},
            current=current,
            digests=digests,
        )
        assert len(json.dumps(nxt).encode("utf-8")) <= 16 * 1024
        collected_ids.update(s["relation_id"] for s in nxt["observed_accesses"])
        cursor = nxt["next_cursor"]
    assert len(collected_ids) == fn_count * 2

    # Follow drilldown query for findings until all 200 findings are retrieved.
    f_dd = drilldown["findings"]
    finding_ids: set[str] = set()
    f_cursor: str | None = None
    while True:
        f_args = dict(f_dd["args"])
        if f_cursor:
            f_args["cursor"] = f_cursor
        page = query(snap, root, f_dd["operation"], f_args, current=current, digests=digests)
        finding_ids.update(item["id"] for item in page["items"])
        f_cursor = page["next_cursor"]
        if not f_cursor:
            break
    assert len(finding_ids) == 200


def test_fit_review_answer_queries_boundary_once_across_shrink_iterations() -> None:
    calls: list[int] = []
    accesses = [
        {"relation_id": f"r{i}", "condition": "covered", "payload": "x" * 200} for i in range(150)
    ]
    answer: dict[str, object] = {
        "observed_accesses": accesses,
        "findings": [],
        "coverage_gaps": [],
        "migration_candidates": [],
        "unresolved_sites": [],
        "known_targets": [],
        "planned_declarations": [],
        "contract_grants": [],
    }

    def boundary_for(drawn: int) -> dict[str, object]:
        calls.append(drawn)
        return {
            "component": "io",
            "inbound_grants": 1,
            "outbound_grants": 0,
            "internal_relationships": 10,
            "cross_component_relationships": 20,
            "outside_view_relationships": max(0, 500 - drawn),
        }

    fitted = fit_review_answer(
        answer,
        has_scan=True,
        grant_count=1,
        total=150,
        offset=0,
        scope="io",
        scope_desc="component io",
        unres_count=0,
        boundary_for=boundary_for,
    )
    assert calls == [0]
    shown = len(fitted["observed_accesses"])  # type: ignore[arg-type]
    assert shown < 150
    assert fitted["component_boundary"]["outside_view_relationships"] == 500 - shown  # type: ignore[index]


def test_match_indexed_findings_matches_evidence_location_pair_and_preserves_order() -> None:
    findings = [
        {
            "id": "f-ev",
            "source_component": "runtime",
            "target_component": "io",
            "evidence": ["ev-1"],
            "observed_binding": "app.io:secret",
        },
        {
            "id": "f-loc",
            "source_component": "other",
            "target_component": "io",
            "locations": [{"path": "runtime/run.py", "line": 42}],
            "observed_binding": "app.io:secret",
        },
        {
            "id": "f-pair-specific",
            "source_component": "runtime",
            "target_component": "io",
            "evidence": ["ev-unused"],
            "observed_binding": "app.io:uses:Helper.read",
        },
        {
            "id": "f-pair-noev",
            "source_component": "runtime",
            "target_component": "io",
            "source": "app.runtime.run",
        },
        {
            "id": "f-wrong-source",
            "source_component": "runtime",
            "target_component": "io",
            "source": "app.runtime.other",
        },
        {
            "id": "f-skip-ev-module-level",
            "source_component": "runtime",
            "target_component": "io",
            "evidence": ["ev-other"],
            "observed_binding": "app.io",
        },
        {
            "id": "f-skip-ev-other-binding",
            "source_component": "runtime",
            "target_component": "io",
            "evidence": ["ev-other"],
            "observed_binding": "app.io:other",
        },
    ]
    index = build_finding_index(findings)
    site_ev = {
        "evidence_ids": ["ev-1"],
        "locations": [{"path": "runtime/run.py", "line": 42}],
        "source_component": "runtime",
        "target_component": "io",
        "source_module": "app.runtime.run",
        "target_module": "app.io",
        "binding": "app.io:secret",
    }
    assert [f["id"] for f in match_indexed_findings(site_ev, index)] == [
        "f-ev",
    ]
    site_member = {
        "evidence_ids": [],
        "locations": [],
        "source_component": "runtime",
        "target_component": "io",
        "source_module": "app.runtime.run",
        "target_module": "app.io",
        "binding": "app.io:Helper.read",
    }
    assert [f["id"] for f in match_indexed_findings(site_member, index)] == [
    ]


def test_fit_review_answer_exposes_drilldown_for_every_truncated_collection() -> None:
    big = "z" * 400
    answer: dict[str, object] = {
        "observed_accesses": [{"relation_id": f"r{i}", "payload": big} for i in range(40)],
        "findings": [{"id": f"f{i}", "payload": big} for i in range(25)],
        "coverage_gaps": [{"fact_id": f"g{i}", "payload": big} for i in range(25)],
        "contract_grants": [{"id": f"cg{i}", "payload": big} for i in range(25)],
        "planned_declarations": [{"binding": f"p{i}", "payload": big} for i in range(25)],
        "unresolved_sites": [{"relation_id": f"u{i}", "payload": big} for i in range(25)],
        "known_targets": [f"app.mod_{i}_{big}" for i in range(25)],
        "migration_candidates": [
            {"observed_sites": [{"id": f"m{i}", "p": big} for i in range(25)]}
        ],
    }
    fitted = fit_review_answer(
        answer,
        has_scan=True,
        grant_count=25,
        total=40,
        offset=0,
        scope="consumer->provider",
        scope_desc="pair:consumer->provider",
        unres_count=25,
        boundary_for=lambda _drawn: None,
        scope_params={"consumer": "consumer", "provider": "provider"},
    )
    assert len(json.dumps(fitted).encode("utf-8")) <= 16 * 1024
    dd = fitted["drilldown"]
    assert dd["findings"]["operation"] == "findings"
    assert dd["coverage_gaps"]["operation"] == "unknowns"
    assert dd["contract_grants"]["operation"] == "contract_read"
    assert dd["planned_declarations"]["operation"] == "contract_read"
    assert dd["observed_accesses"]["operation"] == "relationship_review"
    assert dd["unresolved_sites"]["operation"] == "relationship_review"
    assert dd["known_targets"]["operation"] == "relations"
    assert dd["migration_candidates"]["operation"] == "relationship_review"


def test_incomplete_member_evidence_with_matching_grant_is_never_covered(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Negative control (§2): matching grant + uses without Eval member evidence -> undecided."""
    root = tmp_path / "incomplete_uses"
    prov = node(
        "provider",
        provides=[
            {"id": "api", "operations": [{"name": "Item", "binding": "app.provider.api:Item"}]}
        ],
        types=[
            {
                "kind": "opaque",
                "name": "Item",
                "binding": "app.provider.api:Item",
                "methods": [{"name": "ok"}],
            }
        ],
    )
    cons = req(["api.Item"], uses=[{"type": "Item", "members": ["ok"]}])
    make_repo(
        root,
        "from app.provider.api import Item\n\ndef run(item) -> object:\n    return item.ok()\n",
        "class Item:\n    def ok(self) -> str:\n        return 'ok'\n",
        prov,
        cons,
    )
    snap, fp = scan_repo(root, tmp_path / "cache", release_core, monkeypatch)
    current, digests = fp() or (None, None)
    review = query(
        snap,
        root,
        "relationship_review",
        {"consumer": "consumer", "provider": "provider"},
        current=current,
        digests=digests,
    )
    assert review["condition_counts"]["covered"] == 0
    assert review["condition_counts"]["undecided"] >= 1
    assert all(s["condition"] != "covered" for s in review["observed_accesses"])
    undecided = [s for s in review["observed_accesses"] if s["condition"] == "undecided"]
    assert undecided and any(s.get("reason") for s in undecided)


def test_complete_grant_uses_is_covered_via_eval_conformance_and_gap_breakdown(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Positive control: typed item.ok() with matching grant.uses is covered by Core/Eval."""
    root = tmp_path / "complete_uses"
    prov = node(
        "provider",
        provides=[
            {"id": "api", "operations": [{"name": "Item", "binding": "app.provider.api:Item"}]}
        ],
        types=[
            {
                "kind": "opaque",
                "name": "Item",
                "binding": "app.provider.api:Item",
                "methods": [{"name": "ok"}],
            }
        ],
    )
    cons = req(["api.Item"], uses=[{"type": "Item", "members": ["ok"]}])
    make_repo(
        root,
        "from app.provider.api import Item\n\ndef run(item: Item) -> str:\n    return item.ok()\n",
        "class Item:\n    def ok(self) -> str:\n        return 'ok'\n",
        prov,
        cons,
    )
    snap, fp = scan_repo(root, tmp_path / "cache", release_core, monkeypatch)
    current, digests = fp() or (None, None)
    review = query(
        snap,
        root,
        "relationship_review",
        {"consumer": "consumer", "provider": "provider"},
        current=current,
        digests=digests,
    )
    assert review["condition_counts"]["uncovered"] == 0
    assert review["condition_counts"]["undecided"] == 0
    assert review["condition_counts"]["covered"] >= 2
    covered = [s for s in review["observed_accesses"] if s["condition"] == "covered"]
    assert all(s["contract_declaration"] == "component:consumer#requires.provider" for s in covered)
    assert all(s["granted_operation"] == "api.Item" for s in covered)
    verif = query(snap, root, "verification", {}, current=current, digests=digests)["verification"]
    bd = verif["gap_breakdown"]
    assert bd["collection"] + bd["contract"] == verif["gaps_count"]
    assert any(
        item["verdict"] == "covered" and item["granted_operation"] == "api.Item"
        for item in verif["access_conformance"]["items"]
    )


def test_python_has_no_grant_conformity_heuristics_and_missing_proof_stays_undecided() -> None:
    """Zero duplicate grant-matching helpers remain in Python review modules."""
    import archkeel.explorer_finding as ef
    import archkeel.explorer_review_budget as erb

    for forbidden in ("_binding_matches", "_uses_allows", "_matching_grant"):
        assert not hasattr(ef, forbidden)
    for forbidden in ("EvalRequiresState", "eval_requires_state", "classify_granted_site"):
        assert not hasattr(erb, forbidden)
    site = {
        "source_component": "consumer",
        "target_component": "provider",
        "target_module": "app.provider.api",
        "symbol": "allowed_op",
        "binding": "app.provider.api:allowed_op",
        "evidence_ids": ["EVD-1"],
    }
    cond, row = erb.project_conformance_site(site, None, {}, [])
    assert cond == "undecided" and row["condition"] == "undecided"


def test_verification_paginates_large_access_conformance_within_16kib_budget(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """R1 Must-Fix #1: nested `access_conformance.items` pages cleanly under 16 KiB."""
    from archkeel.explorer_finding import VerdictRows
    from archkeel.explorer_queries import populate
    from archkeel.explorer_store import SnapshotIdentity, publish_snapshot
    from tests.verification_literals import result as verif_result

    rows_data = [
        {
            "rule": "REQUIRES",
            "verdict": "covered",
            "fact_id": f"IMP-{i:04d}",
            "evidence": [f"EVD-{i:04d}"],
            "source_component": "consumer",
            "target_component": "provider",
            "observed_binding": f"app.provider.api:op_{i}",
            "contract_declaration": "component:consumer#requires.provider",
            "granted_operation": f"api.op_{i}",
            "reason": None,
        }
        for i in range(150)
    ]
    verif = verif_result(
        "PASS",
        {"PASS": 1},
        access_conformance={"items": rows_data},
    )
    frame_doc = {
        "protocol": "archkeel-core-frame-2",
        "mode": "verification",
        "status": "PASS",
        "verification": verif,
        "rule_rationales": {"REQUIRES": "Only granted ops."},
        "coverage": [{"snapshot": {"git_head": "0" * 40, "dirty": False}}],
    }
    snap = tmp_path / "verif_ac_large.sqlite3"
    vrows = VerdictRows(
        status="PASS",
        exit_code=0,
        rules_violated=0,
        unknown_rules=0,
        contract_digest="a" * 64,
        rationales={"REQUIRES": "Only granted ops."},
        findings=(),
        unknowns=(),
        sources={},
        rules=({"rule": "REQUIRES", "status": "PASS", "label": "PASS", "premise_ids": []},),
        presentation={"status": "PASS", "label": "PASS", "premise_ids": []},
        access_conformance=tuple(rows_data),
    )

    def _init(db: object) -> None:
        import sqlite3

        assert isinstance(db, sqlite3.Connection)
        populate(
            db,
            {"version": 1, "components": [], "modules": [], "edges": []},
            tmp_path,
            verdict=vrows,
        )
        db.execute("CREATE TABLE frame(document TEXT NOT NULL)")
        db.execute("INSERT INTO frame VALUES (?)", (json.dumps(frame_doc),))

    publish_snapshot(snap, SnapshotIdentity("0" * 40, "a" * 64, "b" * 64), _init, "complete")
    collected: list[str] = []
    cursor: str | None = None
    while True:
        args: dict[str, object] = {"limit": 200}
        if cursor:
            args["cursor"] = cursor
        page = query(snap, tmp_path, "verification", args)
        assert len(json.dumps(page).encode("utf-8")) <= 16 * 1024
        collected.extend(
            item["fact_id"] for item in page["verification"]["access_conformance"]["items"]
        )
        cursor = page["next_cursor"]
        if not cursor:
            break
    assert len(collected) == 150
    assert collected[0] == "IMP-0000" and collected[-1] == "IMP-0149"


def test_finding_identity_requires_pair_and_site() -> None:
    finding = {"id": "f", "source_component": "a", "target_component": "b",
               "fact_ids": ["IMP-1"], "evidence": ["EVD-1"],
               "observed_binding": "pkg:run"}
    site = {"source_component": "a", "target_component": "b", "fact_id": "IMP-1",
            "evidence_ids": ["EVD-1"], "binding": "pkg:run"}
    index = build_finding_index([finding])
    assert match_indexed_findings(site, index) == [finding]
    assert not match_indexed_findings(site | {"fact_id": "IMP-2"}, index)
    assert not match_indexed_findings(site | {"source_component": "c"}, index)
    legacy = {key: value for key, value in finding.items() if key != "fact_ids"}
    index = build_finding_index([legacy])
    assert match_indexed_findings(site, index) == [legacy]
    assert not match_indexed_findings(site | {"evidence_ids": ["EVD-2"]}, index)
    assert not match_indexed_findings(site | {"target_component": "c"}, index)
    assert not match_indexed_findings(site | {"binding": "pkg:other"}, index)
    assert not match_indexed_findings(site | {"binding": "pkg:run.extra"}, index)


def test_classify_sites_keeps_colliding_binding_undecided() -> None:
    from archkeel.explorer_review import _classify_sites

    site = {"source_component": "a", "target_component": "b", "resolution": "resolved",
            "target_module": "pkg", "fact_id": "IMP-1", "evidence_ids": ["EVD-1"],
            "binding": "pkg:run"}
    finding = {"id": "f", "rule": "R", "source_component": "a", "target_component": "b",
               "fact_ids": ["IMP-1"], "evidence": ["EVD-1"], "observed_binding": "pkg:run"}
    other = site | {"fact_id": "IMP-2", "evidence_ids": ["EVD-2"]}
    wrong_pair = site | {"source_component": "other"}
    rows, _, _, counts = _classify_sites(
        [site, other, wrong_pair], [], [finding], [], True, 0,
        build_access_conformance_index([]),
    )
    assert [row["condition"] for row in rows] == ["uncovered", "undecided", "undecided"]
    assert counts["uncovered"] == 1 and counts["undecided"] == 2


def test_classify_sites_keeps_eval_covered_site_separate_from_failing_site() -> None:
    from archkeel.explorer_review import _classify_sites

    site = {"source_component": "a", "target_component": "b", "resolution": "resolved",
            "target_module": "pkg", "fact_id": "IMP-1", "evidence_ids": ["EVD-1"],
            "binding": "pkg:run"}
    finding = {"id": "f", "rule": "R", "source_component": "a", "target_component": "b",
               "fact_ids": ["IMP-1"], "evidence": ["EVD-1"], "observed_binding": "pkg:run"}
    covered_site = site | {"fact_id": "IMP-2", "evidence_ids": ["EVD-2"]}
    covered = {"source_component": "a", "target_component": "b", "fact_id": "IMP-2",
               "evidence": ["EVD-2"], "observed_binding": "pkg:run", "verdict": "covered"}
    rows, _, _, _ = _classify_sites(
        [site, covered_site], [], [finding], [], True, 0,
        build_access_conformance_index([covered]),
    )
    assert [row["condition"] for row in rows] == ["uncovered", "covered"]
