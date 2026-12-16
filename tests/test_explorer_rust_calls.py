# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check Rust call evidence in the real Explorer snapshot and its public tools."""

import json
import shutil
from collections.abc import Callable
from concurrent.futures import ThreadPoolExecutor
from http.client import HTTPConnection
from pathlib import Path
from urllib.parse import urlencode

import pytest
from core_support import ROOT
from corpus_support import commit_tree

from archkeel.cli import core_only
from archkeel.explorer.http import server as core_explorer_http
from archkeel.explorer.mcp import server as explorer_mcp


@pytest.mark.usefixtures("studio_assets")
def test_checked_rust_call_path(
    tmp_path: Path, core_binary: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    repo = tmp_path / "inventory"
    shutil.copytree(ROOT / "fixtures/P-rust-story", repo)
    commit_tree(repo)
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.setattr(core_only, "locate_core", lambda: core_binary)
    serve = core_explorer_http._ExplorerServer.serve_forever

    def probe(server):
        registered = {}

        class Tools:
            def tool(self, operation: Callable) -> None:
                registered[operation.__name__] = operation

        explorer_mcp._query_tools(Tools(), server.snapshot, repo)
        explorer_mcp._story_tools(Tools(), server.snapshot, repo)

        with ThreadPoolExecutor() as pool:
            live = pool.submit(serve, server, 0.01)
            client = HTTPConnection("127.0.0.1", server.server_port, timeout=5)

            def both(operation, **arguments):
                endpoint = "stories" if operation == "story_read" else operation
                client.request("GET", f"/api/v1/{endpoint}?{urlencode(arguments)}")
                response = client.getresponse()
                assert response.status == 200
                result = json.load(response)
                assert result == registered[operation](**arguments)
                return result

            try:
                overview = both("map", view="components")
                (inventory,) = overview["items"]
                board = both("map", parent=inventory["id"], view="modules")
                modules = {item["name"]: item for item in board["items"]}
                root = modules["inventory.inventory"]["id"]
                reservation = modules["inventory.inventory.reservation"]["id"]
                stock = modules["inventory.inventory.stock"]
                edges = {
                    (edge["source"], edge["target"])
                    for edge in board["edges"]
                    if edge["kind"] == "call" and edge["target"] is not None
                }
                assert edges == {
                    (root, reservation),
                    (reservation, reservation),
                    (stock["id"], root),
                }
                (can_reserve,) = [
                    item
                    for item in both("children", parent=reservation)["items"]
                    if item["qualified_name"] == "inventory.inventory.reservation.can_reserve"
                ]
                (alias_call,) = both(
                    "relations", element=can_reserve["id"], direction="out", kind="call"
                )["items"]
                # The written callee name differs from the declaration name, so the renamed
                # import has no target witness at this call. The compiler resolved the name,
                # but the call binds no endpoint, so the relation stays unresolved.
                assert alias_call["expression"] == "check_stock"
                assert alias_call["status"] == "resolved"
                assert alias_call["resolution"] == "unresolved"
                assert alias_call["candidates"] == ["inventory.inventory.stock.available"]
                assert alias_call["target"] is None
                site = alias_call["evidence"][0]
                assert (site["path"], site["line"]) == ("src/reservation.rs", 12)

                assert (stock["recorded_calls"], stock["unresolved_calls"]) == (2, 1)
                assert any(
                    edge["kind"] == "call"
                    and edge["source"] == stock["id"]
                    and edge["target"] is None
                    for edge in board["edges"]
                )
                (available,) = both("children", parent=stock["id"])["items"]
                rows = both("relations", element=available["id"], direction="out", kind="call")[
                    "items"
                ]
                (macro,) = [row for row in rows if row["target"] is None]
                assert macro["expression"] == "debug_assert_eq!"
                assert "Macro expansion" in macro["reason"]

                story = both("story_read", id="reserve-an-item")
                steps = story["steps"]
                assert [step["status"] for step in steps] == [
                    "recorded",
                    "resolved",
                    "resolved",
                    "unknown",
                    "resolved",
                ]
                assert steps[3]["evidence"] == []
                assert [
                    (step["evidence"][0]["path"], step["evidence"][0]["line"])
                    for step in steps
                    if step["status"] == "resolved"
                ] == [
                    ("src/lib.rs", 9),
                    ("src/reservation.rs", 8),
                    ("src/stock.rs", 6),
                ]
            finally:
                client.close()
                server.shutdown()
                live.result(timeout=5)

    monkeypatch.setattr(core_explorer_http._ExplorerServer, "serve_forever", probe)
    assert core_only.run(["explore", str(repo), "--no-open", "--json"]) == 0
