# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Build disposable MCP projects and connect over the real stdio transport."""

from __future__ import annotations

import asyncio
import json
import os
import subprocess
import sys
from contextlib import ExitStack
from pathlib import Path
from typing import TYPE_CHECKING

import pytest

from archkeel.explorer.publish.prepare import prepare_target
from archkeel.explorer.publish.target_refusal import TargetRefused
from archkeel.git.repository import prepare_disposable_git

if TYPE_CHECKING:
    from fastmcp import Client


async def wait_for_snapshot(client: Client, root: Path) -> dict[str, object]:
    """Wait only for an explicitly pending scan. Never retry a failed tool call."""
    async with asyncio.timeout(60):
        while True:
            response = await client.call_tool("session_info", {"expected_root": str(root)})
            info = response.structured_content
            assert info and info["worktree_match"] is True, info
            if info["scan_state"] != "pending":
                assert info["scan_state"] == "ready", info.get("message", info)
                assert info["snapshot_id"]
                return info
            await asyncio.sleep(0.1)


def client_for(root: Path, cache: Path, *flags: str) -> Client:
    try:
        from fastmcp import Client
        from fastmcp.client.transports import StdioTransport
    except ModuleNotFoundError:
        if os.environ.get("CI"):
            pytest.fail("fastmcp is missing: run `uv sync --locked --extra mcp`")
        pytest.skip("fastmcp is not installed (the mcp extra)")

    env = {
        **os.environ,
        "PYTHONPATH": str(Path(__file__).resolve().parents[1] / "src"),
        "XDG_CACHE_HOME": str(cache),
    }
    args = ["-m", "archkeel.explorer.mcp", *flags, "--root", str(root)]
    return Client(StdioTransport(sys.executable, args, cwd=str(root), env=env))


def refused_target(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> tuple[Path, TargetRefused]:
    """Use the same native refusal as the reference for CLI and MCP."""
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    root = tmp_path / "bad-target"
    root.mkdir()
    (root / ".archkeel.json").write_text('{"schema": "not-a-contract"}\n', encoding="utf-8")
    with ExitStack() as lease, pytest.raises(TargetRefused) as caught:
        prepare_target(root, lease, release_core)
    return root, caught.value


def _git(root: Path, *args: str) -> None:
    env = {
        **os.environ,
        "GIT_AUTHOR_NAME": "Test",
        "GIT_AUTHOR_EMAIL": "test@example.com",
        "GIT_COMMITTER_NAME": "Test",
        "GIT_COMMITTER_EMAIL": "test@example.com",
    }
    subprocess.run(["git", *args], cwd=root, check=True, env=env, capture_output=True)


def _node(component_id: str, **extra: object) -> dict[str, object]:
    return {
        "schema": "archkeel-contract-6",
        "id": component_id,
        "responsibilities": [f"Own {component_id}."],
        **extra,
    }


def make_repo(root: Path, *, violated: bool = True) -> None:
    (root / "src" / "app" / "a").mkdir(parents=True)
    (root / "src" / "app" / "b").mkdir(parents=True)
    (root / "src" / "app" / "__init__.py").write_text("", encoding="utf-8")
    (root / "src" / "app" / "a" / "__init__.py").write_text(
        "from app.b import value\nVALUE = value()\n" if violated else "VALUE = 1\n",
        encoding="utf-8",
    )
    (root / "src" / "app" / "b" / "__init__.py").write_text(
        "def value() -> int:\n    return 1\n", encoding="utf-8"
    )
    (root / "AD-1.md").write_text("# AD-1\n", encoding="utf-8")
    (root / "archkeel.toml").write_text(
        '[scan]\nlanguage = "python"\nroots = ["src"]\nnamespace = "app"\n', encoding="utf-8"
    )
    rule = {
        "id": "A-NO-B",
        "kind": "forbidden_dependency",
        "source": "app.a",
        "target": "app.b",
        "include_type_checking": False,
        "rationale": "Component a must not import component b.",
        "decided_by": "architect",
        "provenance": ["AD-1.md"],
    }
    (root / ".archkeel.json").write_text(
        json.dumps(_node("app", rules=[rule]), indent=2), encoding="utf-8"
    )
    (root / "src" / "app" / "a" / ".archkeel.json").write_text(
        json.dumps(_node("a"), indent=2), encoding="utf-8"
    )
    (root / "src" / "app" / "b" / ".archkeel.json").write_text(
        json.dumps(_node("b"), indent=2), encoding="utf-8"
    )
    _git(root, "init", "-q")
    _git(root, "add", "-A")
    _git(root, "commit", "-qm", "initial")


def make_system_repo(root: Path) -> None:
    part = root / "part_a"
    (part / "src" / "pkg").mkdir(parents=True)
    (part / "src" / "pkg" / "__init__.py").write_text("VALUE = 1\n", encoding="utf-8")
    (root / "AD-1.md").write_text("# AD-1\n", encoding="utf-8")
    (part / "archkeel.toml").write_text(
        '[scan]\nroot = ".."\nlanguage = "python"\nroots = ["part_a/src"]\nnamespace = "pkg"\n',
        encoding="utf-8",
    )
    (root / ".archkeel.json").write_text(json.dumps(_node("sys"), indent=2), encoding="utf-8")
    (part / ".archkeel.json").write_text(json.dumps(_node("part_a"), indent=2), encoding="utf-8")
    _git(root, "init", "-q")
    _git(root, "add", "-A")
    _git(root, "commit", "-qm", "initial")


PYTHON_LOGIC = """def calculate():
    return 1


def helper():
    return calculate()
"""
_TESTS = """from app.logic import calculate, helper


def test_direct():
    assert calculate() == 1


def test_indirect():
    assert helper() == 1


def test_unrelated():
    assert True
"""


def python_project(root: Path) -> Path:
    (root / "src/app").mkdir(parents=True)
    (root / "tests").mkdir()
    (root / "archkeel.toml").write_text(
        '[scan]\nlanguage="python"\nroots=["src"]\nnamespace="app"\nexclude_test_sources=true\n'
    )
    (root / "src/app/__init__.py").write_text("")
    logic = root / "src/app/logic.py"
    logic.write_text(PYTHON_LOGIC)
    (root / "tests/test_logic.py").write_text(_TESTS)
    prepare_disposable_git(root)
    return logic
