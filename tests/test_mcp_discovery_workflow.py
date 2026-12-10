# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Discovery over the real MCP stdio transport."""

import asyncio
import os
import sys
from pathlib import Path

import pytest

from archkeel.cli.native_scan import prepare_disposable_git


def test_real_stdio_discovery_rescan_without_contract(tmp_path: Path, release_core: Path) -> None:
    del release_core
    fastmcp = pytest.importorskip("fastmcp")
    from fastmcp.client.transports import StdioTransport

    root = tmp_path / "repo"
    (root / "src" / "app").mkdir(parents=True)
    (root / "src" / "app" / "__init__.py").write_text("VALUE = 1\n", encoding="utf-8")
    (root / "archkeel.toml").write_text(
        '[scan]\nlanguage = "python"\nroots = ["src"]\nnamespace = "app"\n', encoding="utf-8"
    )

    prepare_disposable_git(root)

    async def drive() -> None:
        transport = StdioTransport(
            sys.executable,
            ["-m", "archkeel.explorer_mcp", "--root", str(root), "--discovery"],
            cwd=str(root),
            env={
                **os.environ,
                "PYTHONPATH": str(Path(__file__).resolve().parents[1] / "src"),
                "XDG_CACHE_HOME": str(tmp_path / "cache"),
            },
        )
        async with fastmcp.Client(transport) as client:
            info = (await client.call_tool("session_info", {})).structured_content
            assert info["session_mode"] == "discovery"
            assert info["snapshot_kind"] == "discovery"
            assert info["capabilities"]["verification_queries"] is False
            verification = (await client.call_tool("verification", {})).structured_content
            assert verification["kind"] == "discovery" and verification["verification"] is None
            before = (
                await client.call_tool("search", {"text": "fresh_example"})
            ).structured_content
            assert not before["items"]
            (root / "src" / "app" / "__init__.py").write_text(
                "def fresh_example():\n    return 2\n", encoding="utf-8"
            )
            refresh = (await client.call_tool("rescan", {})).structured_content
            assert refresh["outcome"] == "completed" and refresh["kind"] == "discovery"
            assert refresh["status"] is None
            after = (await client.call_tool("search", {"text": "fresh_example"})).structured_content
            assert any("fresh_example" in item["name"] for item in after["items"]), after
            verdict = (await client.call_tool("verdict", {})).structured_content
            assert verdict.get("status") is None

    asyncio.run(drive())
