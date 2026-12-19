# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Review and verification continuation pages respect the response budget."""

from __future__ import annotations

import json
import sqlite3
from pathlib import Path

import pytest
from studio_dataset import _new_studio_store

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


def _review_snapshot(tmp_path: Path, native_schema: str) -> Path:
    modules = [f"app.provider.module_{i}_" + "x" * 140 for i in range(80)]
    snap = tmp_path / "review.sqlite3"
    with sqlite3.connect(snap) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        for name in ("consumer", "provider"):
            db.execute(
                "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'component','system',?)",
                (
                    "component:" + name,
                    name,
                    json.dumps({"public": modules if name == "provider" else []}),
                ),
            )
            db.execute(
                "INSERT INTO element(id,name,kind,parent,path,body) VALUES (?,?,'module',?,?,'{}')",
                ("module:app." + name, "app." + name, "component:" + name, name + ".py"),
            )
        db.executemany(
            "INSERT INTO relation(id,source,target,kind,resolution,body) "
            "VALUES (?,'module:app.consumer','module:app.provider','call','resolved',?)",
            [
                (
                    f"access-{i:03}",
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
    return snap


def test_definition_filter_continues_to_the_next_page(tmp_path: Path, native_schema: str) -> None:
    from test_explorer_identity_freshness import _mcp_tools

    snap = _review_snapshot(tmp_path, native_schema)
    args = {"consumer": "consumer", "provider": "provider", "definition": "definition:x"}
    first = query(snap, tmp_path, "relationship_review", args | {"compact": True})
    follow = first["drilldown"]["observed_accesses"]["args"]
    assert follow["definition"] == "definition:x" and follow["cursor"] == first["next_cursor"]
    second = query(snap, tmp_path, "relationship_review", follow)
    assert second["observed_accesses"] and second["counts"]["scope"] == first["counts"]["scope"]
    mcp = _mcp_tools(snap, tmp_path, None)["relationship_review"](**follow)
    assert mcp["observed_accesses"] == second["observed_accesses"]


def test_query_pages_255_accesses_with_provider_modules(tmp_path: Path, native_schema: str) -> None:
    snap = _review_snapshot(tmp_path, native_schema)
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
    tmp_path: Path, native_schema: str
) -> None:
    snap = tmp_path / "verif_ac_large.sqlite3"
    with sqlite3.connect(snap) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.executemany(
            "INSERT INTO access_conformance(id,rule,source_component,target_component,verdict,"
            "fact_id,observed_binding,contract_declaration,granted_operation,evidence_json) "
            "VALUES (?,'REQUIRES','consumer','provider','covered',?,?,"
            "'component:consumer#requires.provider',?,?)",
            [
                (
                    i,
                    f"IMP-{i:04d}",
                    f"app.provider.api:op_{i}",
                    f"api.op_{i}",
                    json.dumps([f"EVD-{i:04d}"]),
                )
                for i in range(150)
            ],
        )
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
