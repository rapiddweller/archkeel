# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Review and verification continuation pages respect the response budget."""

from __future__ import annotations

import json
from pathlib import Path

import pytest

from archkeel.explorer.query.dispatch import query
from archkeel.explorer.review.budget import fit_review_answer


@pytest.fixture(scope="session")
def studio_assets() -> None:
    """Allow API-only review budget tests to run when Studio Node assets are absent."""
    return


@pytest.mark.parametrize("size, delivered", [(9500, 1), (18000, 0)])
def test_keep_a_grant_when_it_fits_with_the_first_site(size: int, delivered: int) -> None:
    grant = {"uses": [{"type": "Item", "members": ["x" * size]}]}
    site = {"id": 1, "binding": "Item.read"}
    answer = fit_review_answer(
        {
            "contract_grants": [grant],
            "observed_accesses": [site],
            "findings": [{"id": i, "detail": "y" * 1000} for i in range(8)],
        },
        has_scan=True,
        grant_count=1,
        total=1,
        offset=0,
        scope="scope",
        scope_desc="pair:consumer->provider",
        unres_count=0,
        boundary_for=lambda _: None,
    )
    assert len(json.dumps(answer).encode()) <= 16 * 1024
    assert answer["observed_accesses"] == [site]
    assert answer["contract_grants"] == [grant][:delivered]
    assert answer["drilldown"]["findings"]["total"] == 8
    if not delivered:
        assert answer["drilldown"]["contract_grants"]["total"] == 1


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


def _review_snapshot(tmp_path: Path) -> Path:
    import sqlite3

    from archkeel.explorer.query.dispatch import populate
    from archkeel.explorer.snapshot.store import SnapshotIdentity, publish_snapshot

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
    return snap


def test_definition_filter_continues_to_the_next_page(tmp_path: Path) -> None:
    from test_explorer_identity_freshness import _mcp_tools

    snap = _review_snapshot(tmp_path)
    args = {"consumer": "consumer", "provider": "provider", "definition": "definition:x"}
    first = query(snap, tmp_path, "relationship_review", args | {"compact": True})
    follow = first["drilldown"]["observed_accesses"]["args"]
    assert follow["definition"] == "definition:x" and follow["cursor"] == first["next_cursor"]
    second = query(snap, tmp_path, "relationship_review", follow)
    assert second["observed_accesses"] and second["counts"]["scope"] == first["counts"]["scope"]
    mcp = _mcp_tools(snap, tmp_path, None)["relationship_review"](**follow)
    assert mcp["observed_accesses"] == second["observed_accesses"]


def test_query_pages_255_accesses_with_provider_modules(tmp_path: Path) -> None:
    snap = _review_snapshot(tmp_path)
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


def test_verification_paginates_large_access_conformance_within_16kib_budget(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """R1 Must-Fix #1: nested `access_conformance.items` pages cleanly under 16 KiB."""
    from archkeel.explorer.query.dispatch import populate
    from archkeel.explorer.snapshot.store import SnapshotIdentity, publish_snapshot
    from archkeel.explorer.verification.finding import VerdictRows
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
