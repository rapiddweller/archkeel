# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Real MCP stdio transport workflow, target honesty, and session diagnostics tests."""

from __future__ import annotations

import asyncio
import sys
from contextlib import ExitStack
from pathlib import Path

import pytest
from mcp_support import client_for, make_repo, make_system_repo, wait_for_snapshot

from archkeel.delivery.words import contract_operations
from archkeel.exchange import core_binary, core_contract
from archkeel.exchange.core_contract import OUTCOMES, Cause
from archkeel.exchange.core_json import CoreError
from archkeel.explorer.mcp import diagnostics as explorer_mcp_diagnostics
from archkeel.explorer.mcp import server as explorer_mcp


def test_real_stdio_mcp_10_step_authoring_and_verification_workflow(
    tmp_path: Path, release_core: Path
) -> None:
    root = tmp_path / "repo"
    make_repo(root, violated=True)

    async def drive() -> None:
        async with client_for(root, tmp_path / "cache") as client:
            registered = {tool.name: tool for tool in await client.list_tools()}
            tools = set(registered)
            assert {"story_save", "contract_edit", "contract_read", "contract_revision"} <= tools
            assert {"relationship_review", "session_info"} <= tools

            # Step 2: inspect active session/overview and session_info over live stdio.
            info = await wait_for_snapshot(client, root)
            overview = (await client.call_tool("overview", {"limit": 10})).structured_content
            assert overview["artifact"]["kind"] == "verification"
            assert info["session_mode"] == "live_part"
            assert info["fresh_measurement_supported"] is True
            assert info["worktree_match"] is True
            assert tools == set(info["available_tools"])
            assert info["capabilities"]["contract_edit"] is True
            assert info["capabilities"]["story_save"] is True

            branches = registered["contract_edit"].input_schema["properties"]["edit"]["oneOf"]
            by_op = {branch["properties"]["op"]["const"]: branch for branch in branches}
            rows = {row["op"]: row for row in info["contract_edit_schema"]["operations"]}
            assert by_op.keys() == rows.keys()
            assert all(row["shape"].count("{") == row["shape"].count("}") for row in rows.values())
            assert "note" not in rows["add_interface"]
            assert by_op["set_layout"]["properties"]["positions"]["type"] == "array"
            assert by_op["add_interface"]["properties"]["operation"]["type"] == "object"
            assert by_op["add_interface"]["additionalProperties"] is False
            schema = (
                await client.call_tool("contract_edit_schema", {"op": "add_interface"})
            ).structured_content
            assert schema["$defs"]["Operation"]["required"] == ["name"]
            assert "ItemBinding" in schema["$defs"] and "Grant" not in schema["$defs"]
            unknown = await client.call_tool(
                "contract_edit_schema", {"op": "typo"}, raise_on_error=False
            )
            assert unknown.is_error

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

            compact = (
                await client.call_tool(
                    "relationship_review", {"consumer": "a", "provider": "b", "compact": True}
                )
            ).structured_content
            assert (
                compact["compact"]
                and compact["observed_accesses"][0]["findings"][0]["rule"] == "A-NO-B"
            )
            assert (await client.call_tool("comparison", {})).structured_content[
                "status"
            ] == "not_available"

            # Step 9 & 10: fix violation, check cached TTL then stale after 2s, rescan -> PASS.
            (root / "src" / "app" / "a" / "__init__.py").write_text("VALUE = 1\n", encoding="utf-8")
            within_ttl = (await client.call_tool("verdict", {})).structured_content
            assert within_ttl["freshness"] == "fresh"
            assert within_ttl["freshness_checked_at"] == findings["freshness_checked_at"]
            await asyncio.sleep(2.05)
            stale_verdict = (await client.call_tool("verdict", {})).structured_content
            assert stale_verdict["freshness"] == "stale"
            assert stale_verdict["freshness_checked_at"] != findings["freshness_checked_at"]
            rescanned = (await client.call_tool("rescan", {})).structured_content
            assert rescanned["outcome"] == "completed"
            assert rescanned["status"] == "PASS"
            assert rescanned["snapshot"] != overview["snapshot"]
            after_verdict = (await client.call_tool("verdict", {})).structured_content
            after_findings = (await client.call_tool("findings", {})).structured_content
            assert after_verdict["status"] == "PASS" and after_verdict["freshness"] == "fresh"
            assert after_findings["items"] == []
            delta = (await client.call_tool("comparison", {})).structured_content
            assert delta["status"] == "available" and delta["snapshot"] == rescanned["snapshot"]
            assert delta["previous_snapshot"] == overview["snapshot"]
            assert delta["no_longer_reported"]["examples"][0]["id"] == findings["items"][0]["id"]
            assert delta["newly_reported"]["count"] == delta["persisting"]["count"] == 0

    asyncio.run(drive())


def test_real_stdio_target_mode_honesty_and_pinned_rescan_refusal(
    tmp_path: Path, release_core: Path
) -> None:
    root = tmp_path / "target-repo"
    make_repo(root, violated=True)

    async def drive_target() -> None:
        async with client_for(root, tmp_path / "cache", "--target") as client:
            info = (await client.call_tool("session_info", {})).structured_content
            assert info["scan_state"] == "ready" and info["session_mode"] == "target"
            overview = (await client.call_tool("overview", {"limit": 10})).structured_content
            assert overview["artifact"]["kind"] == "target"
            tools = {tool.name for tool in await client.list_tools()}
            assert tools.isdisjoint({"code_search", "code_source", "call_paths", "change_impact"})
            assert {"story_template", "story_save"}.isdisjoint(tools)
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
                            "op": "add_component",
                            "directory": "src/app/c",
                            "id": "c",
                            "responsibilities": ["Own shared values."],
                        },
                    },
                )
            ).structured_content
            assert applied["outcome"] == "applied"

            assert "projection" in applied["hint"]
            assert "to verify" not in applied["hint"]

            review = (
                await client.call_tool("relationship_review", {"component": "a"})
            ).structured_content
            assert review["live_contract_revision"] == applied["revision"].split(":")[0]
            assert review["evaluated_contract_revision"] is None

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
    snap = next((tmp_path / "cache" / "archkeel" / "explorer").rglob("*.sqlite3"))

    async def drive_pinned() -> None:
        async with client_for(root, tmp_path / "cache", "--snapshot", str(snap)) as client:
            tools = {tool.name for tool in await client.list_tools()}
            info = (await client.call_tool("session_info", {})).structured_content
            assert info["session_mode"] == "pinned_snapshot"
            assert info["scan_state"] == "ready"
            assert info["capabilities"]["code_analysis"] is False
            assert tools.isdisjoint({"code_search", "code_source", "call_paths", "change_impact"})
            assert "story_template" not in tools
            assert tools == set(info["available_tools"])
            assert {"story_read", "stories", "contract_read", "contract_revision", "map"} <= tools
            revision = (await client.call_tool("contract_revision", {})).structured_content
            writes = {
                "contract_edit": {
                    "expected_revision": revision["revision"],
                    "edit": {"op": "add_responsibility", "component": "a", "text": "Forbidden."},
                },
                "story_save": {"spec": {"title": "Forbidden"}},
            }
            for name, args in writes.items():
                assert name not in tools
                assert info["capabilities"][name] is False
                rejected = await client.call_tool(name, args, raise_on_error=False)
                assert rejected.is_error
            assert (await client.call_tool("contract_revision", {})).structured_content == revision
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

    repo = tmp_path / "repo"
    make_repo(repo, violated=False)
    sys_repo = tmp_path / "sys-repo"
    make_system_repo(sys_repo)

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
            live_active.current().path, live_root, None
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

        codes = [row["code"] for row in l_diag["diagnostic_taxonomy"]]
        assert codes == [
            "missing_registration",
            "configured_server_not_loaded",
            "connection_failure",
            "missing_optional_dependency",
            "wrong_worktree",
            "unsupported_capability",
            "rejected_input",
        ]
        schema = l_diag["contract_edit_schema"]
        assert schema["schema_version"] == core_contract.EDIT_SCHEMA
        assert schema["initial_revision"] == core_contract.INITIAL_REVISION
        assert set(schema["outcomes"]) == set(OUTCOMES)
        assert schema["causes"] == [c.value for c in Cause]
        op_names = {entry["op"] for entry in schema["operations"]}
        assert {"init_contract", "add_component", "add_rule", "set_layout"} <= op_names
        help_text = contract_operations(core_contract.INITIAL_REVISION)
        assert all(
            row["op"] in help_text and row["shape"] in help_text for row in schema["operations"]
        )
        assert all(value in help_text for value in schema["identifier_formats"].values())


def test_edit_schema_readers_do_not_share_mutable_answers() -> None:
    answer = core_contract.contract_edit_schema_summary()
    answer["identifier_formats"].clear()
    answer["decided_by_values"].clear()
    fresh = core_contract.contract_edit_schema_summary()
    assert fresh["identifier_formats"] and fresh["decided_by_values"]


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

    # Real CLI entry names the running interpreter when fastmcp is absent.
    monkeypatch.setitem(sys.modules, "fastmcp", None)
    monkeypatch.setattr(sys, "argv", ["archkeel-mcp", "--root", str(repo)])
    with pytest.raises(SystemExit) as exited:
        explorer_mcp.main()
    assert exited.value.code == 2
    assert f"{sys.executable} -m pip install" in capsys.readouterr().err


def test_story_template_to_checked_playback(tmp_path: Path, release_core: Path) -> None:
    root = tmp_path / "repo"
    make_repo(root)

    async def drive() -> None:
        async with client_for(root, tmp_path / "cache") as client:
            await wait_for_snapshot(client, root)
            args = {
                "id": "read-value",
                "title": "Read the value",
                "functions": ["app.b.value", "app.missing", "app.b.value"],
            }
            template = (await client.call_tool("story_template", args)).structured_content
            assert template["nodes"] == ["app.b.value", "app.missing"]
            assert [step["node"] for step in template["steps"]] == args["functions"]
            assert not (root / ".archkeel/stories/read-value.story.json").exists()
            template["steps"][1]["claim"] = True
            template["steps"][1]["external"] = [
                {"system": "postgresql", "direction": "reads"},
                {"system": "billing-api", "direction": "writes"},
            ]
            saved = (await client.call_tool("story_save", {"spec": template})).structured_content
            assert saved["steps"][1]["status"] == "claim"
            assert saved["steps"][2]["status"] == "unknown"
            assert all(item["status"] == "claim" for item in saved["steps"][1]["external"])
            read = (await client.call_tool("story_read", {"id": args["id"]})).structured_content
            assert read == saved
            invalid = await client.call_tool(
                "story_template", {**args, "functions": []}, raise_on_error=False
            )
            assert invalid.is_error

    asyncio.run(drive())
