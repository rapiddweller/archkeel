# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Published call evidence survives the shared relation query."""

import json
import sqlite3
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
from http.client import HTTPConnection
from pathlib import Path

import pytest
from explorer_support import browser
from mcp_support import python_project
from schema_oracle import FRAME, validator
from test_explorer_verdict import SHOP_PART, _plants, _scan

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.exchange.native_scan import SCAN_PROTOCOL, exchange
from archkeel.explorer.code.operations import open_code_tools
from archkeel.explorer.http.server import _ExplorerServer
from archkeel.explorer.mcp import server as explorer_mcp
from archkeel.explorer.query.dispatch import query
from archkeel.explorer.stories.library import read_story, save_story


def test_two_calls_on_one_line_keep_distinct_source_references(
    tmp_path: Path, release_core: Path
) -> None:
    root = tmp_path / "repo"
    logic = python_project(root)
    line = "    return calculate(), calculate()"
    logic.write_text(f"def calculate(): return 1\ndef pair():\n{line}\n")
    with ExitStack() as lease:
        api = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        calls = api.code_search(
            "calculate", scope="calls", file="src/app/logic.py", answer="complete"
        )
        first, second = calls["items"]
        assert first["reference"] != second["reference"]
        assert {first["column"], second["column"]} == {
            line.index("calculate"),
            line.rindex("calculate"),
        }
        for site in (first, second):
            assert (site["line"], site["end_line"]) == (3, 3)
            source = api.code_source(calls["snapshot"], site["reference"], start=3, limit=1)
            assert (source["path"], source["line"], source["lines"]) == (
                "src/app/logic.py",
                3,
                [line],
            )


def _frame(core: Path, root: Path) -> dict:
    response, _ = exchange(
        str(core),
        "scan",
        json.dumps(
            {
                "protocol": SCAN_PROTOCOL,
                "mode": "verification",
                "root": str(root),
                "config": SHOP_PART,
                "explorer": True,
                "topology": True,
            }
        ).encode(),
    )
    return json.loads(response)["frame"]


def test_real_explorer_frame_accepts_linked_source_call_trust(
    release_core: Path, tmp_path: Path
) -> None:
    with _scan(release_core, tmp_path / "cache", _plants()) as scan:
        frame = _frame(release_core, scan.root)
        candidates = [row for part in frame["explorer"] for row in part["source_call_candidates"]]
        assert candidates
        assert all(row["trust"] == "linked" for row in candidates)
        with sqlite3.connect(scan.snapshot) as db:
            relations = db.execute("SELECT id FROM relation WHERE kind='source_call'").fetchall()
        expected = {(c["call_evidence"], c["declaration_evidence"]) for c in candidates}
        assert len(relations) == len(expected)
        for (relation,) in relations:
            evidence = query(scan.snapshot, scan.root, "evidence", {"relation": relation})
            call, declaration = evidence["items"]
            assert (call["role"], declaration["role"]) == ("call_site", "declaration")
            expected.remove((call["evidence_id"], declaration["evidence_id"]))
        assert not expected
        oracle = validator(FRAME)
        oracle.validate(frame)
        candidates[0].pop("trust")
        assert not oracle.is_valid(frame)


@pytest.mark.usefixtures("studio_assets")
def test_real_call_candidate_count_and_original_fields_match_all_queries(
    release_core: Path, tmp_path: Path
) -> None:
    with _scan(release_core, tmp_path / "cache", _plants()) as scan:
        frame = _frame(release_core, scan.root)
        call = next(
            row
            for part in frame["explorer"]
            for row in part.get("calls") or []
            if row.get("source_definition_id") and row.get("binding_import_id")
        )
        source = "definition:" + call["source_definition_id"]
        answer = query(
            scan.snapshot, scan.root, "relations", {"element": source, "direction": "out"}
        )
        item = next(row for row in answer["items"] if row.get("fact_id") == call["id"])
        for field in (
            "provenance",
            "evidence_class",
            "source_file",
            "source_definition_id",
            "target_definition_id",
            "binding_import_id",
            "evidence_ids",
            "candidate_count",
            "candidates_truncated",
        ):
            assert item[field] == call[field]
        registered = {}

        class Server:
            def tool(self, operation):
                registered[operation.__name__] = operation

        explorer_mcp._query_tools(Server(), scan.snapshot, scan.root)
        assert registered["relations"](source, "out") == answer
        with (
            _ExplorerServer(scan.snapshot, scan.root, 0) as server,
            ThreadPoolExecutor() as pool,
        ):
            running = pool.submit(server.serve_forever)
            try:
                client = HTTPConnection("127.0.0.1", server.server_port, timeout=3)
                client.request("GET", f"/api/relations?element={source}&direction=out")
                response = client.getresponse()
                assert response.status == 200 and json.loads(response.read()) == answer
            finally:
                server.shutdown()
                running.result(timeout=3)


@pytest.mark.usefixtures("studio_assets")
def test_real_saved_story_keeps_published_call_across_adapters(
    release_core: Path, tmp_path: Path
) -> None:
    files = _plants()
    path = "shop/app/orders.py"
    assert files[path].count("    run_maintenance(connection)\n") == 1
    files[path] = files[path].replace(
        "    run_maintenance(connection)\n",
        "    run_maintenance(connection)\n    run_maintenance(connection)\n",
    )
    with _scan(release_core, tmp_path / "cache", files) as scan:
        frame = _frame(release_core, scan.root)
        with sqlite3.connect(scan.snapshot) as db:
            source_digest, contract_digest = db.execute(
                "SELECT evidence_key,decision_key FROM snapshot_meta"
            ).fetchone()
        symbols = {
            row["id"]: row
            for part in frame["explorer"]
            for row in part.get("symbols") or []
            if row["kind"] in ("function", "method") and row.get("qualified_name")
        }
        calls = [
            row
            for part in frame["explorer"]
            for row in part.get("calls") or []
            if row.get("source_definition_id") in symbols
            and row.get("target_definition_id") in symbols
            and row.get("binding_import_id")
            and row["status"] == "resolved"
            and row["expression"] == "run_maintenance"
        ]
        assert len(calls) == 2 and calls[0]["id"] != calls[1]["id"]
        call = calls[0]
        source = symbols[call["source_definition_id"]]["qualified_name"]
        target = symbols[call["target_definition_id"]]["qualified_name"]
        spec = {
            "schema_version": "1.2.0",
            "title": "Call",
            "snapshot": {"source_digest": source_digest, "contract_digest": contract_digest},
            "nodes": [source, target],
            "story": {"id": "call-proof", "title": "Call"},
            "steps": [{"node": source}, {"node": target}],
        }
        checked = save_story(scan.root, scan.snapshot, spec)
        assert checked["snapshot"] == scan.snapshot.stem and not checked["rebound"]
        relations = checked["steps"][1]["calls"]
        assert {relation["fact_id"] for relation in relations} == {item["id"] for item in calls}
        for relation in relations:
            original = next(item for item in calls if item["id"] == relation["fact_id"])
            for field in (
                "provenance",
                "source_file",
                "binding_import_id",
                "candidate_count",
                "candidates_truncated",
            ):
                assert relation[field] == original[field]
        assert read_story(scan.root, scan.snapshot, "call-proof") == checked
        registered = {}

        class Server:
            def tool(self, operation):
                registered[operation.__name__] = operation

        explorer_mcp._story_tools(Server(), scan.snapshot, scan.root)
        assert registered["story_read"]("call-proof") == checked
        with (
            _ExplorerServer(scan.snapshot, scan.root, 0) as server,
            ThreadPoolExecutor() as pool,
        ):
            running = pool.submit(server.serve_forever)
            try:
                client = HTTPConnection("127.0.0.1", server.server_port, timeout=3)
                client.request("GET", "/api/v1/stories?id=call-proof")
                response = client.getresponse()
                assert response.status == 200 and json.loads(response.read()) == checked
                with browser(tmp_path / "profile") as page:
                    page.send(
                        "Page.navigate",
                        url=f"http://127.0.0.1:{server.server_port}/?story=call-proof",
                    )
                    page.wait("document.querySelector('.story-board') !== null")
                    page.evaluate("document.getElementById('story-next').click()")
                    page.wait(
                        "document.getElementById('story-position').textContent.includes('2 / 2')"
                    )
                    shown = page.evaluate("document.getElementById('details').innerText")
                    for relation in relations:
                        assert "Call ID: " + relation["fact_id"] in shown
                        assert "Relation ID: " + relation["id"] in shown
                        assert "Binding import ID: " + relation["binding_import_id"] in shown
                        file = relation["source_file"]
                        if file["kind"] == "observed":
                            assert "Source file ID: " + file["id"] in shown
                        else:
                            assert "Source file: " + file["kind"].replace("_", " ") in shown
            finally:
                server.shutdown()
                running.result(timeout=3)
        path = scan.root / checked["steps"][1]["evidence"][0]["path"]
        original = path.read_text()
        path.write_text(original + "\n# changed after the scan\n")
        try:
            stale = read_story(scan.root, scan.snapshot, "call-proof")
            assert stale["snapshot"] == checked["snapshot"]
            assert stale["steps"][1]["calls"] == []
            assert stale["steps"][1]["status"] == "unknown"
        finally:
            path.write_text(original)
