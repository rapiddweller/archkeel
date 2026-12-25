# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A large verification is fully readable over many pages, by query, HTTP and the MCP tool.

Real core: 300 modules, each with a forbidden import and an `eval`, give thousands of findings,
gaps and windows. Every answer stays within the byte limit, and the rows read back equal the
published ones. Not claimed: one row that alone exceeds the limit (it is refused, never cut).
"""

from __future__ import annotations

import json
import shutil
import sqlite3
import sys
from collections.abc import Callable, Iterator
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from threading import Event
from urllib.error import HTTPError
from urllib.request import urlopen

import pytest
from mcp_recording import record_server
from shop_system import SHOP_PART
from test_explorer_identity import _store
from test_explorer_verdict import Scan, _scan

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.exchange.scan import ScanOptions, exchange_scan
from archkeel.explorer.http import server as core_explorer_http
from archkeel.explorer.mcp import server as explorer_mcp
from archkeel.explorer.query import dispatch as explorer_queries
from archkeel.explorer.records.pages import ANSWER_BYTES
from archkeel.explorer.snapshot import store
from archkeel.explorer.snapshot.runs import Run

MODULES = 300


def test_previous_read_pins_the_selected_run_before_opening(
    large: Scan, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    old = Run(Path(shutil.copyfile(large.snapshot, tmp_path / "old.sqlite")), 1)
    current = Run(large.snapshot, 2)
    new = Run(tmp_path / "new.sqlite", 3)
    selected, proceed = Event(), Event()
    original = explorer_queries.open_snapshot

    def paused(path: Path):
        if path == old.path:
            selected.set()
            assert proceed.wait(5)
        return original(path)

    monkeypatch.setattr(explorer_queries, "open_snapshot", paused)
    with core_explorer_http._ExplorerServer(current.path, large.root, 0) as server:
        server.set_rescan(lambda: (new.path, (current, new)), (old, current))
        url = f"http://127.0.0.1:{server.server_port}/api/v1/verification"

        def read(params: str) -> dict:
            with urlopen(url + params, timeout=10) as response:
                return json.load(response)

        with ThreadPoolExecutor() as pool:
            pool.submit(server.serve_forever)
            try:
                head = read("")
                assert head["previous_snapshot"] == old.path.stem
                params = "?previous=1&snapshot=" + head["previous_snapshot"]
                pending = pool.submit(read, params)
                assert selected.wait(5)
                try:
                    with pytest.raises(sqlite3.OperationalError, match="locked"):
                        with store._lock(store._lease(old.path), exclusive=True):
                            pytest.fail("rotation can evict the selected run")
                finally:
                    proceed.set()
                assert pending.result()["snapshot"] == old.path.stem
                assert core_explorer_http.run_rescan(server.state) == new.path.stem
                with pytest.raises(HTTPError) as error:
                    read(params)
                assert error.value.code == 400 and b"snapshot changed" in error.value.read()
            finally:
                server.shutdown()


@pytest.fixture(scope="module")
def large(release_core: Path, tmp_path_factory: pytest.TempPathFactory) -> Iterator[Scan]:
    files = {
        f"shop/model/gen_{index}.py": f"from shop.store import repository\nvalue = eval({index})\n"
        for index in range(MODULES)
    }
    with _scan(release_core, tmp_path_factory.mktemp("cache"), files) as scan:
        yield scan


@pytest.fixture(scope="module")
def published(large: Scan, release_core: Path) -> dict:
    _, frame = exchange_scan(
        ScanOptions(topology=True, explorer=True),
        ProjectRoot.of(large.root, SHOP_PART),
        release_core,
        [],
    )
    return dict(frame.document["verification"])


ADDED = {"source_element", "target_element", "source_module_element", "source_references"}


def _read_all(ask: Callable[[str, int], dict]) -> tuple[dict[str, list], int]:
    """Every row of every list, page by page, and the size of the biggest answer.

    A row that is too big for one answer comes in parts (`row_part`): the texts join to one row.
    """
    rows: dict[str, list] = {}
    cursor, biggest = "", 0
    while True:
        answer = ask(cursor, 200)
        biggest = max(biggest, len(json.dumps(answer).encode()))
        for name, value in answer["verification"].items():
            if not isinstance(value, list):
                continue
            held = rows.setdefault(name, [])
            for row in value:
                if isinstance(row, dict) and "row_part" in row:
                    if row["row_part"]["offset"] == 0:
                        held.append({"parts": []})
                    held[-1]["parts"].append(row["row_part"]["text"])
                else:
                    held.append(row)
        cursor = answer["next_cursor"]
        if cursor is None:
            return {
                name: [json.loads("".join(row["parts"])) if "parts" in row else row for row in held]
                for name, held in rows.items()
            }, biggest


def _same(rows: dict[str, list], published: dict) -> None:
    for name, value in published.items():
        if not isinstance(value, list):
            continue
        read = [{k: v for k, v in row.items() if k not in ADDED} for row in rows.get(name, [])]
        assert read == value, name


def test_the_published_result_is_large(published: dict) -> None:
    assert len(published["findings"]) > 1000
    assert len(published["windows"]) >= MODULES and len(published["rules"]) >= 30
    assert max(len(json.dumps(row)) for row in published["findings"]) > ANSWER_BYTES
    assert len(json.dumps(published).encode()) > 50 * ANSWER_BYTES


def test_every_list_is_fully_readable_by_query_within_the_limit(
    large: Scan, published: dict
) -> None:
    rows, biggest = _read_all(
        lambda cursor, limit: large.ask("verification", cursor=cursor, limit=limit)
    )
    assert biggest <= ANSWER_BYTES
    _same(rows, published)


def test_the_parts_of_one_row_share_the_check_of_the_first_part(large: Scan) -> None:
    checks: list[str] = []

    def fingerprint() -> None:
        checks.append("check")

    def ask(operation: str, **args: object) -> dict:
        return explorer_queries.query(
            large.snapshot, large.root, operation, args, fingerprint=fingerprint
        )

    cursor, pages, parts = "", 0, 0
    while cursor is not None:
        answer = ask("verification", cursor=cursor, limit=200)
        later = ":" in cursor
        pages, parts = pages + (not later), parts + later
        assert len(checks) == pages
        # A later part must not look like a new statement about the inputs.
        assert ("freshness" in answer, "kind" in answer) == (not later, not later)
        cursor = answer["next_cursor"]
    assert parts > 0

    row = next(
        item["finding_row"]
        for item in ask("findings", limit=100)["items"]
        if item.get("finding_row")
    )
    checks.clear()
    assert "freshness" not in ask("findings", detail_row=row)
    assert checks == []


def test_every_list_is_fully_readable_over_http_and_the_mcp_tool(
    large: Scan, tmp_path: Path, published: dict
) -> None:
    with core_explorer_http._ExplorerServer(large.snapshot, large.root, 0) as server:
        with ThreadPoolExecutor() as pool:
            running = pool.submit(server.serve_forever)
            try:

                def over_http(cursor: str, limit: int) -> dict:
                    url = f"http://127.0.0.1:{server.server_port}/api/v1/verification?limit={limit}"
                    with urlopen(f"{url}&cursor={cursor}", timeout=10) as response:
                        return json.load(response)

                http_rows, http_biggest = _read_all(over_http)
            finally:
                server.shutdown()
                running.result(timeout=5)
    with pytest.MonkeyPatch.context() as patch:
        registered = record_server(patch)
        patch.setattr(
            sys,
            "argv",
            ["archkeel-mcp", "--snapshot", str(large.snapshot), "--root", str(large.root)],
        )
        explorer_mcp.main()
    with pytest.raises(ValueError, match="snapshot changed"):
        registered["verification"](cursor="1", snapshot="other-generation")
    tool_rows, tool_biggest = _read_all(
        lambda cursor, limit: registered["verification"](
            cursor=cursor, limit=limit, snapshot=large.snapshot.stem
        )
    )
    assert http_biggest <= ANSWER_BYTES and tool_biggest <= ANSWER_BYTES
    _same(http_rows, published)
    _same(tool_rows, published)


def test_the_element_lookup_by_kind_and_name_has_an_index(native_schema: str) -> None:
    """Each located finding looks up its module by name; a table scan for each makes a page slow."""
    db = sqlite3.connect(":memory:")
    _store(db, native_schema)
    indexed = [
        [column[2] for column in db.execute(f"PRAGMA index_info({index[1]})")]
        for index in db.execute("PRAGMA index_list(element)")
    ]
    assert any(set(columns[:2]) == {"kind", "name"} for columns in indexed)
