# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Discovery over the real MCP stdio transport."""

import asyncio
import os
import sys
from pathlib import Path

import pytest
from mcp_support import client_for, wait_for_snapshot

from archkeel.exchange.native_scan import prepare_disposable_git


@pytest.mark.parametrize("configured", [True, False])
def test_real_stdio_discovery_rescan_without_contract(
    tmp_path: Path, release_core: Path, configured: bool
) -> None:
    del release_core
    fastmcp = pytest.importorskip("fastmcp")
    from fastmcp.client.transports import StdioTransport

    root = tmp_path / "repo"
    (root / "src" / "app").mkdir(parents=True)
    (root / "src" / "app" / "__init__.py").write_text("VALUE = 1\n", encoding="utf-8")
    if configured:
        (root / "archkeel.toml").write_text(
            '[scan]\nlanguage = "python"\nroots = ["src"]\nnamespace = "app"\n', encoding="utf-8"
        )
    else:
        (root / "pyproject.toml").write_text('[project]\nname="app"\n')
        (root / "engine/src").mkdir(parents=True)
        (root / "engine/Cargo.toml").write_text('[package]\nname="engine"\nversion="0.1.0"\n')
        (root / "engine/src/lib.rs").write_text("pub fn compute_example() {}")
    prepare_disposable_git(root)

    async def drive() -> None:
        transport = StdioTransport(
            sys.executable,
            [
                "-m",
                "archkeel.explorer.mcp",
                "--root",
                str(root),
                *(["--discovery"] if configured else []),
            ],
            cwd=str(root),
            env={
                **os.environ,
                "PYTHONPATH": str(Path(__file__).resolve().parents[1] / "src"),
                "XDG_CACHE_HOME": str(tmp_path / "cache"),
            },
        )
        async with fastmcp.Client(transport) as client:
            info = await wait_for_snapshot(client, root)
            assert info["session_mode"] == "discovery"
            assert info["snapshot_kind"] == "discovery"
            assert info["capabilities"]["verification_queries"] is False
            verification = (await client.call_tool("verification", {})).structured_content
            assert verification["kind"] == "discovery" and verification["verification"] is None
            if not configured:
                rust = (
                    await client.call_tool("search", {"text": "compute_example"})
                ).structured_content
                assert rust["items"]
                file = (
                    await client.call_tool("search", {"text": "engine/src/lib.rs"})
                ).structured_content
                assert any(item["kind"] == "module" for item in file["items"])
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


def test_discovery_preserves_compiler_diagnostics_in_overview(
    tmp_path: Path, release_core: Path
) -> None:
    root = tmp_path / "repo"
    root.mkdir()
    (root / "tsconfig.json").write_text(
        '{"compilerOptions":{"unknownArchKeelOption":true},"files":["x.ts"]}'
    )
    (root / "x.ts").write_text("export const x = 1;")
    prepare_disposable_git(root)

    async def drive() -> None:
        async with client_for(root, tmp_path / "cache") as client:
            await wait_for_snapshot(client, root)
            response = (await client.call_tool("overview", {})).structured_content
            assert response["artifact"]["kind"] == "discovery"
            assert any(
                "TS5023" in reason and "unknownArchKeelOption" in reason
                for reason in response["coverage"]["gaps"]
            )

    asyncio.run(drive())
