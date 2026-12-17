# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Keep a live MCP snapshot while another Explorer serves the same repository."""

import asyncio
import os
import sqlite3
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from queue import Empty, Queue

import pytest
from explorer_support import browser
from shop_system import SHOP_PART
from test_explorer_verdict import _plants, _scan

from archkeel.cli import core_explorer
from archkeel.cli.commands import Command
from archkeel.cli.core_arguments import Options, OutputMode
from archkeel.exchange import scan as scan_request
from archkeel.exchange.core_binding import ProjectRoot
from archkeel.explorer.http.server import _ExplorerServer
from archkeel.explorer.publish import prepare as publisher
from archkeel.explorer.snapshot.store import (
    SnapshotIdentity,
    _lease,
    _lock,
    cache_path,
    publish_snapshot,
)


@pytest.mark.usefixtures("studio_assets")
def test_real_mcp_and_second_explorer_keep_pinned_snapshot_under_pressure(
    release_core: Path, tmp_path: Path, monkeypatch
) -> None:
    try:
        from fastmcp import Client  # noqa: PLC0415 - optional MCP extra
        from fastmcp.client.transports import StdioTransport  # noqa: PLC0415
    except ModuleNotFoundError:
        if os.environ.get("CI"):
            pytest.fail("fastmcp is missing: install the pinned mcp extra in CI")
        pytest.skip("fastmcp is not installed (the mcp extra)")

    launch = core_explorer.launch
    with _scan(release_core, tmp_path / "cache", _plants()) as first:
        project = ProjectRoot.of(first.root, SHOP_PART)
        published: list[Path] = []
        original = publisher._publish

        def pressure(path, *args, **kwargs):
            original(path, *args, **kwargs)
            published.append(path)
            cache = path.parent.parent
            limit = sum(file.stat().st_size for file in cache.rglob("*") if file.is_file())
            identity = SnapshotIdentity("other", "other", "other")
            other = cache_path(cache, tmp_path / "other", identity)

            def populate(db: sqlite3.Connection) -> None:
                db.execute("CREATE TABLE control(value TEXT)")

            try:
                publish_snapshot(other, identity, populate, "complete", max_bytes=limit)
            except (ValueError, sqlite3.OperationalError):
                assert first.snapshot.is_file() and path.is_file() and not other.exists()
            else:
                raise AssertionError("Cache pressure evicted a live Explorer snapshot")

        monkeypatch.setattr(publisher, "_publish", pressure)
        ready: Queue[_ExplorerServer] = Queue()

        class ReadyServer(_ExplorerServer):
            def __enter__(self):
                server = super().__enter__()
                ready.put(server)
                return server

        monkeypatch.setattr(core_explorer, "open_server", ReadyServer)

        def scan(target: ProjectRoot):
            return scan_request.exchange_scan(
                scan_request.ScanOptions(topology=True, explorer=True),
                target,
                release_core,
                [],
            )

        async def drive() -> None:
            transport = StdioTransport(
                sys.executable,
                [
                    "-m",
                    "archkeel.explorer.mcp",
                    "--snapshot",
                    str(first.snapshot),
                    "--root",
                    str(first.root),
                ],
            )
            async with Client(transport) as client:
                before = await client.call_tool("overview", {"limit": 1})
                assert not before.is_error
                assert before.structured_content["snapshot"] == first.snapshot.stem
                with ThreadPoolExecutor(1) as pool:
                    launched = pool.submit(
                        launch,
                        Options(command=Command.EXPLORE, no_open=True, port=0),
                        OutputMode.JSON,
                        project,
                        release_core,
                        scan,
                        True,
                    )
                    try:
                        server = await asyncio.to_thread(ready.get, True, 15)
                    except Empty:
                        launched.result(timeout=1)
                        raise
                    try:
                        with browser(tmp_path / "profile") as page:
                            page.send(
                                "Page.navigate",
                                url=f"http://127.0.0.1:{server.server_port}/",
                            )
                            page.wait("document.querySelector('.react-flow__node button') !== null")
                            second = page.evaluate(
                                "fetch('/api/v1/overview?parent=system')"
                                ".then(response => response.json()).then(data => data.snapshot)"
                            )
                            assert published and second == published[0].stem
                            assert second != first.snapshot.stem
                            page.select_map_card(
                                "document.querySelector('.react-flow__node button')"
                            )
                            page.wait("document.querySelector('#selection-details h2') !== null")
                        still_live = await client.call_tool("overview", {"limit": 1})
                        assert not still_live.is_error
                        assert still_live.structured_content == before.structured_content
                    finally:
                        server.shutdown()
                        assert launched.result(timeout=15) == 0

        asyncio.run(drive())
        for path in (first.snapshot, published[0]):
            with _lock(_lease(path), exclusive=True, timeout=1):
                assert path.is_file()
