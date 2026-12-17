# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Source requests can bind an evidence reference to its snapshot."""

import asyncio
from pathlib import Path
from typing import Any

import pytest

from archkeel.explorer.mcp.server import _query_tools
from archkeel.explorer.mcp.session import _ActiveSession
from archkeel.explorer.query.dispatch import populate
from archkeel.explorer.snapshot.store import SnapshotIdentity, publish_snapshot


class _Registry:
    def __init__(self) -> None:
        self.tools: dict[str, Any] = {}

    def tool(self, fn: Any) -> None:
        self.tools[fn.__name__] = fn


def test_source_snapshot_refuses_evidence_from_a_previous_scan(tmp_path: Path) -> None:
    source = tmp_path / "sample.py"
    topology = {
        "version": 1,
        "components": [],
        "modules": [{"name": "sample", "component": None, "path": "sample.py"}],
        "edges": [],
    }
    old, new = tmp_path / "old.sqlite", tmp_path / "new.sqlite"
    source.write_text("old = 1\n", encoding="utf-8")
    publish_snapshot(
        old,
        SnapshotIdentity("one", "contract", "one"),
        lambda db: populate(db, topology, tmp_path),
        "complete",
    )
    session = _ActiveSession(old)
    registry = _Registry()
    _query_tools(registry, session, tmp_path)
    evidence = registry.tools["children"]()
    reference = evidence["items"][0]["source"]
    old_source = registry.tools["source"](reference, snapshot=evidence["snapshot"])
    assert old_source["lines"] == ["old = 1"]
    source.write_text("new = 2\n", encoding="utf-8")
    publish_snapshot(
        new,
        SnapshotIdentity("two", "contract", "two"),
        lambda db: populate(db, topology, tmp_path),
        "complete",
    )
    session.snapshot = new
    with pytest.raises(ValueError, match="snapshot changed"):
        registry.tools["source"](reference, snapshot=evidence["snapshot"])
    assert registry.tools["source"](reference, snapshot=new.stem)["lines"] == ["new = 2"]
    assert registry.tools["source"](reference)["lines"] == ["new = 2"]

    async def drive_real_mcp() -> None:
        from fastmcp import Client, FastMCP
        from fastmcp.exceptions import ToolError

        server = FastMCP("snapshot-test")
        _query_tools(server, session, tmp_path)
        async with Client(server) as client:
            with pytest.raises(ToolError, match="snapshot changed"):
                await client.call_tool("source", {"reference": reference, "snapshot": old.stem})
            result = await client.call_tool(
                "source", {"reference": reference, "snapshot": new.stem}
            )
            assert result.structured_content["lines"] == ["new = 2"]

    asyncio.run(drive_real_mcp())
