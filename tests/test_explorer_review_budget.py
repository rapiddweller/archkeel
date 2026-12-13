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
    build_finding_index,
    fit_review_answer,
    match_indexed_findings,
)


@pytest.fixture(scope="session")
def studio_assets() -> None:
    """Allow API-only review budget tests to run when Studio Node assets are absent."""
    return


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
    assert reply["condition_counts"]["undecided"] == 140
    assert reply["condition_counts"]["uncovered"] == 100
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


def test_large_provider_metadata_does_not_consume_every_access_page() -> None:
    accesses = [{"id": i, "payload": "x" * 300} for i in range(255)]
    modules = [{"name": f"module_{i}", "detail": "y" * 160} for i in range(80)]
    offset = 0
    sizes: list[int] = []
    seen: list[int] = []
    while True:
        answer = fit_review_answer(
            {
                "observed_accesses": accesses[offset : offset + 50],
                "provider_public_modules": modules,
                "interface_implementations": [{"name": "api"}],
                "interface_operation_status": "matched",
            },
            has_scan=True,
            grant_count=0,
            total=len(accesses),
            offset=offset,
            scope="scope",
            scope_desc="pair:consumer->provider",
            unres_count=0,
            boundary_for=lambda _: None,
            scope_params={"consumer": "consumer", "provider": "provider"},
        )
        sizes.append(len(json.dumps(answer).encode()))
        page = answer["observed_accesses"]
        seen.extend(item["id"] for item in page)
        assert answer["counts"]["underlying_sites"] == 255
        assert answer["counts"]["returned_rows"] == len(page)
        assert answer["counts"]["omitted_relationships"] == 255 - len(page)
        assert sizes[-1] <= 16 * 1024
        if offset:
            assert answer["provider_public_modules"] == []
            assert answer["drilldown"]["provider_public_modules"]["total"] == len(modules)
            assert answer["drilldown"]["provider_public_modules"]["note"] == (
                "Observed module status is on the first page. Repeat the query without cursor."
            )
            assert (
                "first page can also omit"
                in (answer["drilldown"]["provider_public_modules"]["limitation"])
            )
            assert answer["interface_implementations"] == []
            assert answer["interface_operation_status"] == "omitted"
            assert answer["interface_implementations_total"] == 1
            assert answer["drilldown"]["interface_implementations"]["total"] == 1
        offset += len(page)
        cursor = answer["next_cursor"]
        assert cursor == (f"scope:{offset}" if offset < 255 else None)
        assert answer["truncated"] == (offset < 255 or bool(answer.get("drilldown")))
        if cursor is None:
            break
    assert seen == list(range(255))
    assert len(sizes) <= 12
    assert sum(sizes) < 250_000


def test_continuation_does_not_add_interface_operation_status() -> None:
    answer = fit_review_answer(
        {"observed_accesses": [{"id": 1}], "interface_implementations": [{"name": "api"}]},
        has_scan=True,
        grant_count=0,
        total=2,
        offset=1,
        scope="scope",
        scope_desc="scope",
        unres_count=0,
        boundary_for=lambda _: None,
    )
    assert answer["interface_implementations"] == []
    assert "interface_operation_status" not in answer


def test_query_pages_255_accesses_with_provider_modules(tmp_path: Path) -> None:
    import sqlite3

    from archkeel.explorer.snapshot.store import SnapshotIdentity, publish_snapshot
    from archkeel.explorer_queries import populate

    modules = [f"app.provider.module_{i}_" + "x" * 140 for i in range(80)]
    topology = {
        "version": 1,
        "components": [
            {"id": "consumer", "name": "consumer", "parent": None},
            {"id": "provider", "name": "provider", "parent": None, "public": modules},
        ],
        "modules": [
            {"name": "app.consumer", "path": "consumer.py", "component": "consumer"},
            {"name": "app.provider", "path": "provider.py", "component": "provider"},
        ],
        "edges": [],
    }

    def populate_snapshot(db: sqlite3.Connection) -> None:
        populate(db, topology, tmp_path)
        db.executemany(
            "INSERT INTO relation VALUES (?, ?, ?, ?, ?)",
            [
                (
                    f"access-{i:03}",
                    "module:app.consumer",
                    "module:app.provider",
                    "call",
                    json.dumps(
                        {
                            "source_module": "app.consumer",
                            "target_module": "app.provider",
                            "symbol": f"operation_{i}",
                            "resolution": "resolved",
                        }
                    ),
                )
                for i in range(255)
            ],
        )

    snap = tmp_path / "review.sqlite3"
    publish_snapshot(
        snap, SnapshotIdentity("a" * 40, "b" * 64, "c" * 64), populate_snapshot, "complete"
    )
    cursor = ""
    pages = []
    while True:
        page = query(
            snap,
            tmp_path,
            "relationship_review",
            {"consumer": "consumer", "provider": "provider", "compact": True, "cursor": cursor},
        )
        pages.append(page)
        cursor = page["next_cursor"]
        if cursor is None:
            break
    assert len(pages) == 11
    assert [page["truncated"] for page in pages] == [
        True,
        True,
        True,
        True,
        True,
        True,
        True,
        True,
        True,
        True,
        True,
    ]
    assert sum(len(page["observed_accesses"]) for page in pages) == 255
    assert 0 < len(pages[0]["provider_public_modules"]) < 80
    assert all(page["provider_public_modules"] == [] for page in pages[1:])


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
    assert [f["id"] for f in match_indexed_findings(site_member, index)] == []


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


def test_granted_import_and_unresolved_member_keep_their_own_sites(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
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
    verification = query(snap, root, "verification", {}, current=current, digests=digests)[
        "verification"
    ]
    requires = next(row for row in verification["rules"] if row["id"] == "REQUIRES")
    assert (requires["kind"], requires["status"]) == ("complete_requires", "UNKNOWN")
    unknown = next(row for row in verification["unknown"] if row["rule"] == requires["id"])
    assert unknown["why"] == "no_receipt"
    assert "unresolved call target cannot verify grant.uses" in unknown["missing"]

    review = query(
        snap,
        root,
        "relationship_review",
        {"consumer": "consumer", "provider": "provider"},
        current=current,
        digests=digests,
    )
    assert review["condition_counts"]["covered"] == 1
    assert review["condition_counts"]["undecided"] == 0
    (imported,) = review["observed_accesses"]
    assert (imported["binding"], imported["condition"], imported["granted_operation"]) == (
        "app.provider.api:Item",
        "covered",
        "api.Item",
    )
    assert imported["locations"][0]["line"] == 1
    assert review["unresolved_sites"] == []

    outgoing = query(
        snap,
        root,
        "relationship_review",
        {"component": "consumer", "direction": "out"},
        current=current,
        digests=digests,
    )
    assert outgoing["condition_counts"]["covered"] == outgoing["condition_counts"]["undecided"] == 1
    (unresolved,) = outgoing["unresolved_sites"]
    assert (unresolved["binding"], unresolved["condition"]) == ("item.ok", "undecided")
    assert unresolved["reason"] and unresolved["target_component"] is None
    assert unresolved["locations"][0]["line"] == 4
    assert unresolved["evidence_id"] != imported["evidence_id"]
    assert {row["fact_id"]: row["condition"] for row in outgoing["observed_accesses"]} == {
        imported["fact_id"]: "covered",
        unresolved["fact_id"]: "undecided",
    }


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
    from archkeel.explorer.snapshot.store import SnapshotIdentity, publish_snapshot
    from archkeel.explorer_finding import VerdictRows
    from archkeel.explorer_queries import populate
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
