# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Published call evidence survives the shared relation query."""

import json
import sqlite3
from concurrent.futures import ThreadPoolExecutor
from http.client import HTTPConnection
from pathlib import Path

from test_explorer_verdict import _plants, _scan

from archkeel import explorer_mcp
from archkeel.cli.core_explorer_http import _ExplorerServer
from archkeel.explorer_queries import query


def test_real_call_candidate_count_and_original_fields_match_all_queries(
    release_core: Path, tmp_path: Path
) -> None:
    with _scan(release_core, tmp_path / "cache", _plants()) as scan:
        with sqlite3.connect(scan.snapshot) as db:
            frame = json.loads(db.execute("SELECT document FROM frame").fetchone()[0])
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
            _ExplorerServer(scan.snapshot, scan.root, None, 0) as server,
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
