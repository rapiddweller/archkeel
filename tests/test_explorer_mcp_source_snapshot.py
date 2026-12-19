# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Source requests can bind an evidence reference to its snapshot."""

import asyncio
from pathlib import Path
from typing import Any

import pytest
from test_explorer_mcp_workflow import _make_live_repo

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.explorer.mcp.server import _query_tools
from archkeel.explorer.mcp.session import _ActiveSession
from archkeel.explorer.publish.current_store import current_store


class _Registry:
    def __init__(self) -> None:
        self.tools: dict[str, Any] = {}

    def tool(self, fn: Any) -> None:
        self.tools[fn.__name__] = fn


def test_source_snapshot_refuses_evidence_from_a_previous_scan(
    tmp_path: Path, release_core: Path
) -> None:
    root = tmp_path / "repo"
    _make_live_repo(root, violated=False)
    source = root / "src/app/a/__init__.py"
    source.write_text("old = 1\n", encoding="utf-8")
    project = ProjectRoot.of(root, None)
    old = current_store(project, release_core, discovery=False, cache=tmp_path / "cache").base_path
    session = _ActiveSession(old)
    registry = _Registry()
    _query_tools(registry, session, root)
    evidence = registry.tools["search"](text="old")
    reference = evidence["items"][0]["source"]
    old_source = registry.tools["source"](reference, snapshot=evidence["snapshot"])
    assert old_source["lines"] == ["old = 1"]
    source.write_text("new = 2\n", encoding="utf-8")
    new = current_store(project, release_core, discovery=False, cache=tmp_path / "cache").base_path
    session.snapshot = new
    with pytest.raises(ValueError, match="snapshot changed"):
        registry.tools["source"](reference, snapshot=evidence["snapshot"])
    assert registry.tools["source"](reference, snapshot=new.stem)["lines"] == ["new = 2"]
    assert registry.tools["source"](reference)["lines"] == ["new = 2"]

    async def drive_real_mcp() -> None:
        from fastmcp import Client, FastMCP
        from fastmcp.exceptions import ToolError

        server = FastMCP("snapshot-test")
        _query_tools(server, session, root)
        async with Client(server) as client:
            with pytest.raises(ToolError, match="snapshot changed"):
                await client.call_tool("source", {"reference": reference, "snapshot": old.stem})
            result = await client.call_tool(
                "source", {"reference": reference, "snapshot": new.stem}
            )
            assert result.structured_content["lines"] == ["new = 2"]

    asyncio.run(drive_real_mcp())
