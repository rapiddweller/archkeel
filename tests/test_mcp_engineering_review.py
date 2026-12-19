# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Drive the review and exact finding requests through the real MCP protocol."""

import asyncio
import hashlib
import json
import sqlite3
from pathlib import Path

import pytest
from review_group_fixture import grouped_snapshot
from review_measurement_fixture import measured_snapshot
from studio_dataset import _new_studio_store, flat_snapshot
from test_explorer_atlas import atlas_snapshot

from archkeel.explorer.mcp.server import _query_tools, _story_tools, _verdict_tools
from archkeel.explorer.mcp.session import _ActiveSession
from archkeel.explorer.query.dispatch import query
from archkeel.explorer.records.locations import location_reference

fastmcp = pytest.importorskip("fastmcp")


def test_review_pages_match_studio_and_reject_another_snapshot(
    tmp_path: Path, native_schema: str
) -> None:
    path = atlas_snapshot(tmp_path, native_schema, size=4)
    server = fastmcp.FastMCP("review")
    _verdict_tools(server, path, tmp_path)

    async def drive() -> None:
        async with fastmcp.Client(server) as client:
            args = {"view": "dependencies", "snapshot": path.stem, "limit": 1}
            page = (await client.call_tool("engineering_review", args)).structured_content
            assert page == query(path, tmp_path, "engineering_review", args)
            assert page["truncated"] and page["next_cursor"] and page["total"] == 3
            after = dict(args, cursor=page["next_cursor"])
            second = (await client.call_tool("engineering_review", after)).structured_content
            assert second == query(path, tmp_path, "engineering_review", after)
            assert second["items"] != page["items"]
            stale = await client.call_tool(
                "engineering_review", dict(after, snapshot="stale"), raise_on_error=False
            )
            assert stale.is_error and "snapshot" in str(stale.content)

    asyncio.run(drive())


def test_discovery_can_read_a_question_without_claiming_findings(
    tmp_path: Path, native_schema: str
) -> None:
    path = measured_snapshot(tmp_path, native_schema, measured=True)
    server = fastmcp.FastMCP("review")
    _verdict_tools(server, path, tmp_path)

    async def drive() -> None:
        async with fastmcp.Client(server) as client:
            args = {"view": "catalog", "question": "Q11"}
            result = (await client.call_tool("engineering_review", args)).structured_content
            assert result == json.loads(
                json.dumps(query(path, tmp_path, "engineering_review", args))
            )
            assert [row["id"] for row in result["items"]] == ["Q11"]
            filtered = await client.call_tool(
                "engineering_review", {"view": "catalog", "principle": "DRY"}
            )
            assert {row["id"] for row in filtered.structured_content["items"]} == {
                "Q02",
                "Q08",
                "Q17",
            }
            unsupported = await client.call_tool(
                "engineering_review", {"view": "coupling", "principle": "DRY"}, raise_on_error=False
            )
            assert unsupported.is_error and "principle" in str(unsupported.content)
            empty = (await client.call_tool("engineering_review", {})).structured_content
            assert empty["status"] == "not_available"
            for view in ("coupling", "surface"):
                filters = {"view": view, "component": "io"}
                metric = (await client.call_tool("engineering_review", filters)).structured_content
                assert metric == query(path, tmp_path, "engineering_review", filters)
                assert metric["items"] and not metric["verified"]

    asyncio.run(drive())


def test_agent_can_follow_filtered_findings_to_checked_source(
    tmp_path: Path, native_schema: str
) -> None:
    source = tmp_path / "reader.py"
    source.write_text("value = 1\n")
    path = tmp_path / "verified.sqlite"
    with sqlite3.connect(path) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.execute("UPDATE verification_summary SET status='FAIL',exit_code=1")
        db.execute(
            "INSERT INTO rule_verdict(id,kind,status,body_json) VALUES ('R',"
            "'signature_conformity','FAIL','{}')"
        )
        body = {"source": "site", "locations": [{"path": source.name, "line": 1}]}
        db.execute(
            "INSERT INTO violation(id,rule,status,body_json) VALUES ('0','R','FAIL',?)",
            (json.dumps(body),),
        )
        db.execute(
            "INSERT INTO source_file(file_id,path,digest) VALUES (1,?,?)",
            (source.name, hashlib.sha256(source.read_bytes()).hexdigest()),
        )
        db.execute(
            "INSERT INTO location(loc_id,ref_id,file_id,line) VALUES (1,?,1,1)",
            (location_reference(source.name, 1),),
        )
    server = fastmcp.FastMCP("review")
    _verdict_tools(server, path, tmp_path)
    _query_tools(server, path, tmp_path)

    async def drive() -> None:
        async with fastmcp.Client(server) as client:
            filters = {"question": "Q11", "rule": "R"}
            page = (await client.call_tool("engineering_review", filters)).structured_content
            assert page == query(path, tmp_path, "engineering_review", filters)
            first = page["items"][0]
            assert "Q11" in first["question_ids"]
            args = {"reference": first["source_reference"], "snapshot": page["snapshot"]}
            result = (await client.call_tool("source", args)).structured_content
            assert result["lines"] == ["value = 1"]

    asyncio.run(drive())


def test_mcp_exact_group_distinguishes_null_empty_and_named_endpoints(
    tmp_path: Path, native_schema: str
) -> None:
    rows = [
        {"rule": "R", "id": "null", "cause": ""},
        {"rule": "R", "id": "known", "source_component": "a", "target_component": "b", "cause": ""},
        {"rule": "R", "id": "empty", "source_component": "", "target_component": "", "cause": ""},
    ]
    path = grouped_snapshot(tmp_path, "groups.sqlite3", native_schema, rows)
    server = fastmcp.FastMCP("review")
    _verdict_tools(server, path, tmp_path)

    async def drive() -> None:
        async with fastmcp.Client(server) as client:
            assert (await client.call_tool("findings", {})).structured_content["total"] == 3
            args = {"match": "pair_cause"}
            result = (await client.call_tool("findings", args)).structured_content
            assert [row["id"] for row in result["items"]] == ["null"]
            blank = await client.call_tool("findings", dict(args, consumer="", provider=""))
            assert [row["id"] for row in blank.structured_content["items"]] == ["empty"]
            invalid = await client.call_tool(
                "findings", dict(args, group_by="pair_cause"), raise_on_error=False
            )
            assert invalid.is_error and "match" in str(invalid.content)

    asyncio.run(drive())


def test_review_handoffs_refuse_an_obsolete_snapshot(tmp_path: Path, native_schema: str) -> None:
    session = _ActiveSession(atlas_snapshot(tmp_path, native_schema))
    server = fastmcp.FastMCP("review")
    _verdict_tools(server, session, tmp_path)
    _story_tools(server, session, tmp_path)

    async def drive() -> None:
        async with fastmcp.Client(server) as client:
            snapshot = session.snapshot.stem
            session.snapshot = flat_snapshot(tmp_path, native_schema, 2, part=False, verified=False)
            for name, args in (
                ("relationship_review", {"consumer": "flat-1", "provider": "flat-0"}),
                ("story_read", {"id": "stale"}),
                ("findings", {"rule": "R"}),
            ):
                answer = await client.call_tool(
                    name, dict(args, snapshot=snapshot), raise_on_error=False
                )
                assert answer.is_error and "snapshot changed" in str(answer.content)

    asyncio.run(drive())


def test_unowned_discovery_cannot_measure_component_interfaces(
    tmp_path: Path, native_schema: str
) -> None:
    path = measured_snapshot(tmp_path, native_schema, measured=False, owned=False, path="src/m.py")
    server = fastmcp.FastMCP("review")
    _verdict_tools(server, path, tmp_path)

    async def drive() -> None:
        async with fastmcp.Client(server) as client:
            for view in ("surface", "dependencies"):
                args = {"view": view}
                result = (await client.call_tool("engineering_review", args)).structured_content
                assert result == query(path, tmp_path, "engineering_review", args)
                assert result["status"] == "not_available"
                assert result["reason"] == "no component ownership"
            args = {"view": "contract", "section": "engineering", "snapshot": path.stem}
            result = (await client.call_tool("engineering_review", args)).structured_content
            assert result == query(path, tmp_path, "engineering_review", args)
            assert result["items"] == [] and not result["verification_evidence_present"]

    asyncio.run(drive())
