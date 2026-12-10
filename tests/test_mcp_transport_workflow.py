# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Real MCP stdio transport workflow, target honesty, and session diagnostics tests."""

from __future__ import annotations

import asyncio
import importlib
import json
import os
import subprocess
import sys
from collections.abc import Callable
from contextlib import ExitStack
from pathlib import Path
from typing import Any

import pytest

from archkeel import explorer_mcp, explorer_mcp_diagnostics
from archkeel.cli import core_binary, core_contract, core_help
from archkeel.cli.core_contract import OUTCOMES, Cause
from archkeel.cli.core_json import CoreError


class _ToolRegistry:
    def __init__(self) -> None:
        self.tools: dict[str, Callable[..., Any]] = {}

    def tool(self, fn: Callable[..., Any]) -> None:
        self.tools[fn.__name__] = fn


def _fastmcp() -> Any:
    try:
        return importlib.import_module("fastmcp")
    except ModuleNotFoundError:
        if os.environ.get("CI"):
            pytest.fail("fastmcp is missing: run `uv sync --locked --extra mcp`")
        pytest.skip("fastmcp is not installed (the mcp extra)")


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


def _make_repo(root: Path, *, violated: bool = True) -> None:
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


def _make_system_repo(root: Path) -> None:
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


def _stdio_env(tmp_path: Path) -> dict[str, str]:
    src_dir = str(Path(__file__).resolve().parents[1] / "src")
    return {
        **os.environ,
        "PYTHONPATH": src_dir,
        "XDG_CACHE_HOME": str(tmp_path / "cache"),
    }


def test_real_stdio_mcp_10_step_authoring_and_verification_workflow(
    tmp_path: Path, release_core: Path
) -> None:
    del release_core
    fastmcp = _fastmcp()
    from fastmcp.client.transports import StdioTransport

    root = tmp_path / "repo"
    _make_repo(root, violated=True)
    env = _stdio_env(tmp_path)

    async def drive() -> None:
        transport = StdioTransport(
            sys.executable,
            ["-m", "archkeel.explorer_mcp", "--root", str(root)],
            cwd=str(root),
            env=env,
        )
        async with fastmcp.Client(transport) as client:
            tools = {tool.name for tool in await client.list_tools()}
            assert set(explorer_mcp_diagnostics.EXISTING_MCP_TOOLS) <= tools
            assert {"relationship_review", "session_info"} <= tools

            # Step 2: inspect active session/overview and session_info over live stdio.
            overview = (await client.call_tool("overview", {"limit": 10})).structured_content
            assert overview["artifact"]["kind"] == "verification"
            info = (
                await client.call_tool("session_info", {"expected_root": str(root)})
            ).structured_content
            assert info["session_mode"] == "live_part"
            assert info["fresh_measurement_supported"] is True
            assert info["worktree_match"] is True
            assert "relationship_review" in info["available_tools"]
            assert "session_info" in info["available_tools"]

            # Step 3: read contract and revision.
            read_before = (await client.call_tool("contract_read", {})).structured_content
            rev_row = (await client.call_tool("contract_revision", {})).structured_content
            rev1 = rev_row["revision"]
            assert read_before["outcome"] == "ok" and read_before["revision"] == rev1
            assert read_before["authorized"] is False

            # Step 4: apply one typed edit (draft intent only).
            applied = (
                await client.call_tool(
                    "contract_edit",
                    {
                        "expected_revision": rev1,
                        "edit": {
                            "op": "add_responsibility",
                            "component": "a",
                            "text": "Own component a workflow.",
                        },
                    },
                )
            ).structured_content
            assert applied["outcome"] == "applied"
            assert applied["authorized"] is False
            assert applied["pinned_snapshot_refreshed"] is False
            assert applied["files"] == ["src/app/a/.archkeel.json"]
            rev2 = applied["revision"]
            assert rev2 != rev1

            # Step 5: read back applied revision and updated node.
            read_after = (
                await client.call_tool("contract_read", {"component": "a"})
            ).structured_content
            assert read_after["revision"] == rev2
            a_doc = read_after["documents"]["src/app/a/.archkeel.json"]
            assert "Own component a workflow." in a_doc["responsibilities"]

            # Step 6 & 7: retry against previous revision -> refused / stale.
            stale_retry = (
                await client.call_tool(
                    "contract_edit",
                    {
                        "expected_revision": rev1,
                        "edit": {
                            "op": "add_responsibility",
                            "component": "a",
                            "text": "Stale should not apply.",
                        },
                    },
                )
            ).structured_content
            assert stale_retry["outcome"] == "refused"
            assert stale_retry["cause"] == "stale"
            assert stale_retry["revision"] == rev2
            assert stale_retry["files"] == []
            assert stale_retry["authorized"] is False

            # Step 8: confirm newer contract unchanged; invalid edit also refused cleanly.
            invalid_edit = (
                await client.call_tool(
                    "contract_edit",
                    {
                        "expected_revision": rev2,
                        "edit": {
                            "op": "add_rule",
                            "rule": {"id": "BAD", "kind": "unknown_kind", "rationale": "x"},
                        },
                    },
                )
            ).structured_content
            assert invalid_edit["outcome"] == "refused" and invalid_edit["cause"] == "invalid"
            read_still = (
                await client.call_tool("contract_read", {"component": "a"})
            ).structured_content
            assert read_still["revision"] == rev2
            assert "Stale should not apply." not in str(read_still["documents"])

            # Query topology & findings before fixing source.
            mapped = (
                await client.call_tool("map", {"parent": "system", "view": "components"})
            ).structured_content
            assert mapped["items"]
            findings = (await client.call_tool("findings", {})).structured_content
            assert findings["items"] and findings["items"][0]["rule"] == "A-NO-B"
            rels = (
                await client.call_tool("relations", {"element": "component:a", "direction": "out"})
            ).structured_content
            assert rels["items"]

            # Step 9 & 10: fix source violation, observe stale verdict, rescan -> PASS.
            (root / "src" / "app" / "a" / "__init__.py").write_text("VALUE = 1\n", encoding="utf-8")
            stale_verdict = (await client.call_tool("verdict", {})).structured_content
            assert stale_verdict["freshness"] == "stale"
            rescanned = (await client.call_tool("rescan", {})).structured_content
            assert rescanned["outcome"] == "completed"
            assert rescanned["status"] == "PASS"
            assert rescanned["snapshot"] != overview["snapshot"]
            after_verdict = (await client.call_tool("verdict", {})).structured_content
            after_findings = (await client.call_tool("findings", {})).structured_content
            assert after_verdict["status"] == "PASS" and after_verdict["freshness"] == "fresh"
            assert after_findings["items"] == []

    asyncio.run(drive())


def test_real_stdio_target_mode_honesty_and_pinned_rescan_refusal(
    tmp_path: Path, release_core: Path
) -> None:
    del release_core
    fastmcp = _fastmcp()
    from fastmcp.client.transports import StdioTransport

    root = tmp_path / "target-repo"
    _make_repo(root, violated=True)
    env = _stdio_env(tmp_path)

    async def drive_target() -> None:
        transport = StdioTransport(
            sys.executable,
            ["-m", "archkeel.explorer_mcp", "--target", "--root", str(root)],
            cwd=str(root),
            env=env,
        )
        async with fastmcp.Client(transport) as client:
            overview = (await client.call_tool("overview", {"limit": 10})).structured_content
            assert overview["artifact"]["kind"] == "target"
            assert overview["identity"]["git_head"] is None

            # Target mode must NOT report a verification verdict.
            verdict = (await client.call_tool("verdict", {})).structured_content
            findings = (await client.call_tool("findings", {})).structured_content
            assert verdict["status"] == "not_available"
            assert findings["status"] == "not_available"

            rev = (await client.call_tool("contract_revision", {})).structured_content["revision"]
            applied = (
                await client.call_tool(
                    "contract_edit",
                    {
                        "expected_revision": rev,
                        "edit": {
                            "op": "add_responsibility",
                            "component": "b",
                            "text": "Own shared values.",
                        },
                    },
                )
            ).structured_content
            assert applied["outcome"] == "applied"

            # Target rescan refreshes target projection only, never claims a verification status.
            rescanned = (await client.call_tool("rescan", {})).structured_content
            assert rescanned["outcome"] == "completed"
            assert rescanned["kind"] == "target"
            assert rescanned["status"] == "not_available"
            assert rescanned["findings_count"] is None
            after = (await client.call_tool("overview", {"limit": 10})).structured_content
            assert after["snapshot"] == rescanned["snapshot"]
            assert (
                after["identity"]["contract_revision"] != overview["identity"]["contract_revision"]
            )

    asyncio.run(drive_target())

    # Pinned snapshot over stdio refuses rescan() with cause="pinned_snapshot".
    snap_files = list((tmp_path / "cache").rglob("*.sqlite3"))
    assert snap_files
    snap = snap_files[0]

    async def drive_pinned() -> None:
        transport = StdioTransport(
            sys.executable,
            ["-m", "archkeel.explorer_mcp", "--snapshot", str(snap), "--root", str(root)],
            cwd=str(root),
            env=env,
        )
        async with fastmcp.Client(transport) as client:
            refused = (await client.call_tool("rescan", {})).structured_content
            assert refused["outcome"] == "refused"
            assert refused["cause"] == "pinned_snapshot"
            assert refused["authorized"] is False

    asyncio.run(drive_pinned())


def test_session_diagnostics_all_modes_taxonomy_and_core_schema(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.setattr(core_binary, "locate_core", lambda: release_core)
    monkeypatch.setattr(core_contract, "locate_core", lambda: release_core)

    repo = tmp_path / "repo"
    _make_repo(repo, violated=False)
    sys_repo = tmp_path / "sys-repo"
    _make_system_repo(sys_repo)

    with ExitStack() as lease:
        target_active = explorer_mcp._target_session(repo, lease)
        t_diag = explorer_mcp_diagnostics.session_diagnostics(
            target_active, repo, expected_root=str(tmp_path / "other")
        )
        assert t_diag["session_mode"] == "target"
        assert t_diag["snapshot_kind"] == "target"
        assert t_diag["fresh_measurement_supported"] is False
        assert "target" in str(t_diag["fresh_measurement_reason"]).lower()
        assert t_diag["source_commit"] is None
        assert t_diag["capabilities"]["target_projection_rescan"] is True
        assert t_diag["capabilities"]["fresh_verification_rescan"] is False
        assert t_diag["capabilities"]["verification_queries"] is False
        assert t_diag["worktree_match"] is False
        assert t_diag["worktree_diagnostic"]["code"] == "wrong_worktree"
        assert t_diag["native_core"]["available"] is True
        assert t_diag["native_core"]["path"] == str(release_core)
        assert len(str(t_diag["native_core"]["sha256"])) == 64

        live_active, live_root, live_fp = explorer_mcp._live_session(repo, None, False, lease)
        l_diag = explorer_mcp_diagnostics.session_diagnostics(
            live_active, live_root, fingerprint=live_fp, expected_root=str(repo)
        )
        assert l_diag["session_mode"] == "live_part"
        assert l_diag["snapshot_kind"] == "verification"
        assert l_diag["fresh_measurement_supported"] is True
        assert l_diag["capabilities"]["fresh_verification_rescan"] is True
        assert l_diag["capabilities"]["system_scope"] is False
        assert l_diag["worktree_match"] is True
        assert l_diag["worktree_diagnostic"] is None
        assert len(str(l_diag["source_commit"])) == 40
        assert ":" in str(l_diag["live_contract_revision"])
        assert len(str(l_diag["evaluated_contract_revision"])) == 64

        pinned_active, pinned_fp = explorer_mcp._pinned_session(
            live_active.current()[0], live_root, None
        )
        p_diag = explorer_mcp_diagnostics.session_diagnostics(
            pinned_active, live_root, fingerprint=pinned_fp
        )
        assert p_diag["session_mode"] == "pinned_snapshot"
        assert p_diag["fresh_measurement_supported"] is False
        assert "pinned" in str(p_diag["fresh_measurement_reason"]).lower()
        assert p_diag["capabilities"]["fresh_verification_rescan"] is False

        sys_active, sys_root, sys_fp = explorer_mcp._live_session(
            sys_repo, "part_a/archkeel.toml", True, lease
        )
        s_diag = explorer_mcp_diagnostics.session_diagnostics(
            sys_active, sys_root, fingerprint=sys_fp
        )
        assert s_diag["session_mode"] == "live_system"
        assert s_diag["capabilities"]["system_scope"] is True
        assert s_diag["fresh_measurement_supported"] is True

        # register_session_diagnostics exposes `session_info` cleanly.
        registry = _ToolRegistry()
        explorer_mcp_diagnostics.register_session_diagnostics(
            registry, live_active, live_root, live_fp
        )
        tool_info = registry.tools["session_info"]()
        assert "session_info" in tool_info["available_tools"]
        codes = [row["code"] for row in tool_info["diagnostic_taxonomy"]]
        assert codes == [
            "missing_registration",
            "configured_server_not_loaded",
            "connection_failure",
            "missing_optional_dependency",
            "wrong_worktree",
            "unsupported_capability",
            "rejected_input",
        ]
        schema = tool_info["contract_edit_schema"]
        assert schema["schema_version"] == core_contract._EDIT_SCHEMA
        assert schema["initial_revision"] == core_contract.INITIAL_REVISION
        assert set(schema["outcomes"]) == set(OUTCOMES)
        assert schema["causes"] == [c.value for c in Cause]
        op_names = {entry["op"] for entry in schema["operations"]}
        assert {"init_contract", "add_component", "add_rule", "set_layout"} <= op_names
        for op in op_names:
            assert op in core_help.CONTRACT_OPERATIONS


def test_host_setup_and_missing_fastmcp_diagnostics(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    repo = tmp_path / "repo"
    other = tmp_path / "other"
    repo.mkdir()
    other.mkdir()
    mcp_json = repo / ".mcp.json"
    mcp_json.write_text('{"mcpServers": {}}', encoding="utf-8")

    monkeypatch.setattr(explorer_mcp_diagnostics, "_fastmcp_available", lambda: False)
    monkeypatch.setattr(
        explorer_mcp_diagnostics,
        "locate_core",
        lambda: (_ for _ in ()).throw(CoreError("missing")),
    )
    host = explorer_mcp_diagnostics.diagnose_host_setup(
        repo,
        configured_root=other,
        mcp_json_path=mcp_json,
        expected_tools_loaded=False,
    )
    assert host["client_session_visibility"] == "host_only_cannot_inspect_running_client_memory"
    assert host["fastmcp_installed"] is False
    assert host["ready"] is False
    issue_codes = {item["code"] for item in host["issues"]}
    assert {
        "missing_optional_dependency",
        "connection_failure",
        "missing_registration",
        "wrong_worktree",
    } <= issue_codes

    mcp_json.write_text(
        '{"mcpServers": {"archkeel": {"command": "archkeel-mcp"}}}',
        encoding="utf-8",
    )
    host_not_loaded = explorer_mcp_diagnostics.diagnose_host_setup(
        repo,
        configured_root=repo,
        mcp_json_path=mcp_json,
        expected_tools_loaded=False,
    )
    assert "configured_server_not_loaded" in {item["code"] for item in host_not_loaded["issues"]}

    # Real CLI entry reports exact `pip install 'archkeel[mcp]'` error when fastmcp is absent.
    monkeypatch.setitem(sys.modules, "fastmcp", None)
    monkeypatch.setattr(sys, "argv", ["archkeel-mcp", "--root", str(repo)])
    with pytest.raises(SystemExit) as exited:
        explorer_mcp.main()
    assert exited.value.code == 2
    assert "pip install 'archkeel[mcp]'" in capsys.readouterr().err
