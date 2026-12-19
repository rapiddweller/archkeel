# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""End-to-end MCP workflow: typed edits, contract_read, live rescan, bounded windows, identity."""

from __future__ import annotations

import asyncio
import importlib
import json
import os
import sqlite3
import subprocess
import sys
from collections.abc import Callable
from pathlib import Path
from typing import Any

import pytest
from mcp_support import wait_for_snapshot

from archkeel.exchange import core_binary
from archkeel.exchange.core_binding import ProjectRoot
from archkeel.explorer.mcp import server as explorer_mcp
from archkeel.explorer.mcp.session import _ActiveSession
from archkeel.explorer.publish.current_store import current_store
from archkeel.explorer.query.dispatch import query
from archkeel.explorer.records.pages import ANSWER_BYTES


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


def _make_live_repo(root: Path, *, violated: bool = True) -> None:
    (root / "src" / "app" / "a").mkdir(parents=True)
    (root / "src" / "app" / "b").mkdir(parents=True)
    (root / "src" / "app" / "__init__.py").write_text("", encoding="utf-8")
    (root / "src" / "app" / "a" / "__init__.py").write_text(
        "from app.b import value\nVALUE = value()\n" if violated else "VALUE = 1\n",
        encoding="utf-8",
    )
    (root / "src" / "app" / "b" / "__init__.py").write_text(
        "def value() -> int:\n    return 1\n",
        encoding="utf-8",
    )
    (root / "AD-1.md").write_text("# AD-1\n", encoding="utf-8")
    (root / "archkeel.toml").write_text(
        '[scan]\nlanguage = "python"\nroots = ["src"]\nnamespace = "app"\n',
        encoding="utf-8",
    )
    root_doc = _node(
        "app",
        rules=[
            {
                "id": "A-NO-B",
                "kind": "forbidden_dependency",
                "source": "app.a",
                "target": "app.b",
                "include_type_checking": False,
                "rationale": "Component a must not import component b.",
                "decided_by": "architect",
                "provenance": ["AD-1.md"],
            }
        ],
    )
    (root / ".archkeel.json").write_text(json.dumps(root_doc, indent=2), encoding="utf-8")
    (root / "src" / "app" / "a" / ".archkeel.json").write_text(
        json.dumps(_node("a"), indent=2), encoding="utf-8"
    )
    (root / "src" / "app" / "b" / ".archkeel.json").write_text(
        json.dumps(_node("b"), indent=2), encoding="utf-8"
    )
    _git(root, "init", "-q")
    _git(root, "add", "-A")
    _git(root, "commit", "-qm", "initial")


def test_mcp_typed_edits_and_contract_read_positive_and_negative_controls(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(core_binary, "locate_core", lambda: release_core)
    root = tmp_path / "repo"
    (root / "eval").mkdir(parents=True)
    (root / ".archkeel.json").write_text(json.dumps(_node("app")), encoding="utf-8")
    (root / "eval" / ".archkeel.json").write_text(json.dumps(_node("eval")), encoding="utf-8")

    server = _ToolRegistry()
    explorer_mcp._contract_tools(server, root, mode="live_part")  # type: ignore[arg-type]

    # Docstring must document new ops cleanly with zero CLI-flag leakage.
    doc = server.tools["contract_edit"].__doc__ or ""
    assert "--edit" not in doc and "--expected-revision" not in doc
    for op in ("set_type", "add_rule", "set_rule", "remove_rule"):
        assert op in doc

    # contract_revision returns revision + architecture_revision + authorized=False.
    rev_info = server.tools["contract_revision"]()
    assert rev_info["authorized"] is False
    assert isinstance(rev_info["revision"], str) and ":" in rev_info["revision"]
    assert isinstance(rev_info["architecture_revision"], str)
    assert len(rev_info["architecture_revision"]) == 64

    # contract_read returns full tree, single component filter, include_documents=False, not_found.
    full = server.tools["contract_read"]()
    assert full["outcome"] == "ok" and full["authorized"] is False
    assert full["revision"] == rev_info["revision"]
    assert full["architecture_revision"] == rev_info["architecture_revision"]
    assert set(full["documents"]) == {".archkeel.json", "eval/.archkeel.json"}

    one = server.tools["contract_read"](component="eval")
    assert one["outcome"] == "ok" and set(one["documents"]) == {"eval/.archkeel.json"}

    meta_only = server.tools["contract_read"](include_documents=False)
    assert meta_only["outcome"] == "ok" and meta_only["documents"] is None

    missing = server.tools["contract_read"](component="ghost")
    assert missing["outcome"] == "not_found" and missing["authorized"] is False
    assert missing["documents"] == {}

    # Positive typed edits: add_type -> set_type -> add_rule -> set_rule -> remove_rule.
    edit = server.tools["contract_edit"]
    r1 = edit(
        rev_info["revision"],
        {"op": "add_type", "component": "eval", "data_type": {"kind": "opaque", "name": "Outcome"}},
    )
    assert r1["outcome"] == "applied" and r1["authorized"] is False and "rescan()" in r1["hint"]

    r2 = edit(
        r1["revision"],
        {
            "op": "set_type",
            "component": "eval",
            "data_type": {
                "kind": "record",
                "name": "Outcome",
                "fields": [{"name": "ok", "type": "bool"}],
            },
        },
    )
    assert r2["outcome"] == "applied" and r2["authorized"] is False
    eval_doc = server.tools["contract_read"](component="eval")["documents"]["eval/.archkeel.json"]
    assert eval_doc["types"][0]["kind"] == "record"

    rule = {
        "id": "NO-CYCLES",
        "kind": "no_component_cycles",
        "rationale": "Stay acyclic.",
        "decided_by": "agent",
        "provenance": ["AD-1"],
    }
    r3 = edit(r2["revision"], {"op": "add_rule", "rule": rule})
    assert r3["outcome"] == "applied" and r3["files"] == [".archkeel.json"]
    root_doc = server.tools["contract_read"](component="app")["documents"][".archkeel.json"]
    assert root_doc["rules"][0]["decided_by"] == "agent"

    # Negative controls: every invalid edit is refused and leaves disk untouched.
    before_root = (root / ".archkeel.json").read_bytes()
    before_eval = (root / "eval" / ".archkeel.json").read_bytes()
    for bad in (
        {"op": "set_type", "component": "eval", "data_type": {"kind": "opaque", "name": "Ghost"}},
        {"op": "set_type", "component": "eval", "data_type": {"kind": "bogus", "name": "Outcome"}},
        {"op": "add_rule", "rule": rule},
        {"op": "add_rule", "rule": {"id": "BAD", "kind": "unknown_kind", "rationale": "x"}},
        {"op": "set_rule", "rule": {**rule, "id": "GHOST"}},
        {"op": "remove_rule", "id": "GHOST"},
    ):
        denied = edit(r3["revision"], bad)
        assert (denied["outcome"], denied["cause"], denied["authorized"]) == (
            "refused",
            "invalid",
            False,
        ), denied
        assert "hint" not in denied
    assert (root / ".archkeel.json").read_bytes() == before_root
    assert (root / "eval" / ".archkeel.json").read_bytes() == before_eval

    r4 = edit(r3["revision"], {"op": "set_rule", "rule": {**rule, "rationale": "Keep acyclic."}})
    assert r4["outcome"] == "applied"
    root_doc = server.tools["contract_read"](component="app")["documents"][".archkeel.json"]
    assert root_doc["rules"][0]["rationale"] == "Keep acyclic."

    r5 = edit(r4["revision"], {"op": "remove_rule", "id": "NO-CYCLES"})
    assert r5["outcome"] == "applied"
    root_doc = server.tools["contract_read"](component="app")["documents"][".archkeel.json"]
    assert "rules" not in root_doc

    # Corrupt contract causes contract_read to return explicit refused with issues.
    (root / ".archkeel.json").write_text('{"schema": "archkeel-contract-6"}', encoding="utf-8")
    refused = server.tools["contract_read"]()
    assert refused["outcome"] == "refused" and refused["authorized"] is False
    assert refused["revision"] is None and refused["architecture_revision"] is None
    assert refused["issues"]


def test_live_mcp_session_fail_to_pass_rescan_and_failure_preservation(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Exercise FAIL -> edit/fix -> rescan -> PASS and failed-rescan preservation in one session."""
    from contextlib import ExitStack

    from archkeel.explorer.publish import current_store as identity

    now_mono = [100.0]
    monkeypatch.setattr(identity, "_monotonic", lambda: now_mono[0])
    root = tmp_path / "live-repo"
    _make_live_repo(root, violated=True)
    cache = tmp_path / "cache"
    monkeypatch.setenv("XDG_CACHE_HOME", str(cache))
    monkeypatch.setattr(core_binary, "locate_core", lambda: release_core)

    with ExitStack() as lease:
        active, resolved_root, fingerprint = explorer_mcp._live_session(root, None, False, lease)
        server = _ToolRegistry()
        explorer_mcp._query_tools(server, active, resolved_root)  # type: ignore[arg-type]
        explorer_mcp._verdict_tools(server, active, resolved_root, fingerprint)  # type: ignore[arg-type]
        explorer_mcp._story_tools(server, active, resolved_root)  # type: ignore[arg-type]
        explorer_mcp._contract_tools(server, resolved_root, mode=active.mode)  # type: ignore[arg-type]

        assert {"contract_read", "contract_revision", "contract_edit", "rescan"} <= set(
            server.tools
        )

        initial_verdict = server.tools["verdict"]()
        initial_verify = server.tools["verify"]()
        initial_findings = server.tools["findings"]()
        assert initial_verdict["status"] == "FAIL"
        assert initial_verdict["freshness"] == "fresh" and initial_verdict["kind"] == "current"
        assert len(initial_verdict["contract_revision"]) == 64
        assert len(initial_verdict["git_head"]) == 40
        assert initial_verify["contract_revision"] == initial_verdict["contract_revision"]
        assert initial_verify["git_head"] == initial_verdict["git_head"]
        assert initial_verify["kind"] == "current"
        assert initial_findings["items"]

        # Fix the violation on disk WITHOUT restarting the MCP session.
        (root / "src" / "app" / "a" / "__init__.py").write_text("VALUE = 1\n", encoding="utf-8")
        within_ttl = server.tools["verdict"]()
        assert within_ttl["freshness"] == "fresh"
        assert within_ttl["freshness_checked_at"] == initial_verdict["freshness_checked_at"]
        now_mono[0] += 2.1
        stale = server.tools["verdict"]()
        assert stale["freshness"] == "stale" and stale["kind"] == "historical"
        assert stale["freshness_checked_at"] != initial_verdict["freshness_checked_at"]

        # Rescan swaps the active snapshot atomically and returns Core-published summary counts.
        rescanned = server.tools["rescan"]()
        assert rescanned["outcome"] == "completed" and rescanned["authorized"] is False
        assert rescanned["previous_snapshot"] == initial_verdict["snapshot"]
        assert rescanned["snapshot"] != rescanned["previous_snapshot"]
        assert rescanned["status"] == "PASS"
        assert rescanned["findings_count"] == 0 and rescanned["gaps_count"] == 0
        assert rescanned["evaluated_rules_count"] >= 1 and rescanned["declared_rules_count"] >= 1
        assert isinstance(rescanned["builtin_checks_count"], int)
        assert isinstance(rescanned["counts"], dict)
        assert rescanned["freshness"] == "fresh" and rescanned["kind"] == "current"
        assert rescanned["git_head"] == initial_verdict["git_head"]
        assert rescanned["contract_revision"] == initial_verdict["contract_revision"]

        after_verdict = server.tools["verdict"]()
        after_findings = server.tools["findings"]()
        after_verif = server.tools["verification"]()
        assert after_verdict["snapshot"] == rescanned["snapshot"]
        assert after_verdict["status"] == "PASS" and after_verdict["kind"] == "current"
        assert after_findings["items"] == []
        assert after_verif["verification"]["status"] == "PASS"

        # Corrupt contract on disk: rescan refuses and preserves the previous PASS snapshot intact.
        good_contract = (root / ".archkeel.json").read_text(encoding="utf-8")
        (root / ".archkeel.json").write_text("{not-json", encoding="utf-8")
        failed = server.tools["rescan"]()
        assert failed["outcome"] in {"refused", "failed"} and failed["authorized"] is False
        assert failed["snapshot"] == rescanned["snapshot"]

        (root / ".archkeel.json").write_text(good_contract, encoding="utf-8")
        preserved = server.tools["verdict"]()
        assert preserved["snapshot"] == rescanned["snapshot"] and preserved["status"] == "PASS"


def test_real_stdio_mcp_session_fail_to_pass_rescan(tmp_path: Path, release_core: Path) -> None:
    fastmcp = _fastmcp()
    from fastmcp.client.transports import StdioTransport

    root = tmp_path / "stdio-repo"
    _make_live_repo(root, violated=True)
    env = {
        **os.environ,
        "ARCHKEEL_CORE": str(release_core),
        "XDG_CACHE_HOME": str(tmp_path / "cache"),
    }

    async def drive() -> None:
        transport = StdioTransport(
            sys.executable,
            ["-m", "archkeel.explorer.mcp", "--root", str(root)],
            cwd=str(root),
            env=env,
        )
        async with fastmcp.Client(transport) as client:
            await wait_for_snapshot(client, root)
            before = (await client.call_tool("verdict", {})).structured_content
            assert before["status"] == "FAIL"
            (root / "src" / "app" / "a" / "__init__.py").write_text("VALUE = 1\n", encoding="utf-8")
            rescanned = (await client.call_tool("rescan", {})).structured_content
            assert rescanned["outcome"] == "completed" and rescanned["status"] == "PASS"
            assert rescanned["snapshot"] != before["snapshot"]
            after = (await client.call_tool("verdict", {})).structured_content
            assert after["snapshot"] == rescanned["snapshot"] and after["status"] == "PASS"

    asyncio.run(drive())


def test_rescan_refusal_for_pinned_snapshot_and_busy_lock(tmp_path: Path) -> None:
    snap = tmp_path / "pinned.sqlite3"
    snap.write_bytes(b"")
    server = _ToolRegistry()
    explorer_mcp._verdict_tools(server, snap, tmp_path)  # type: ignore[arg-type]
    refused = server.tools["rescan"]()
    assert refused["outcome"] == "refused"
    assert refused["cause"] == "pinned_snapshot"
    assert refused["authorized"] is False
    assert "--root" in refused["message"]

    # Busy lock returns explicit busy outcome.
    active = _ActiveSession(snap)
    active.set_rescan(lambda: (snap, ()), ())
    busy_server = _ToolRegistry()
    explorer_mcp._verdict_tools(busy_server, active, tmp_path)  # type: ignore[arg-type]
    with active.rescan_lock:
        busy = busy_server.tools["rescan"]()
    assert busy["outcome"] == "busy" and busy["authorized"] is False


def test_windows_query_bounds_locations_and_scoped_coverage(
    tmp_path: Path, release_core: Path
) -> None:
    root = tmp_path / "repo"
    _make_live_repo(root, violated=False)
    locations = {
        f"LOC-{index:05d}": {"path": f"src/mod_{index % 50}.py", "line": index + 1}
        for index in range(3000)
    }
    windows = [
        {
            "id": f"WIN-{index:03d}",
            "cause": "dynamic_import",
            "action": "replace with static import to make the dependency a closed door",
            "component": {"kind": "assigned", "component_id": "core"},
            "evidence": [f"LOC-{index:05d}"],
            "file": f"src/mod_{index}.py",
            "line": index + 1,
        }
        for index in range(80)
    ]
    huge_frame = {
        "mode": "verification",
        "status": "FAIL",
        "windows": {"WINDOWS-ACCEPTED": windows},
        "locations": locations,
        "coverage": [
            {
                "part": "core",
                "producer": {"name": "python", "version": "1"},
                "snapshot": {"git_head": "a" * 40, "dirty": False},
                "source_digest": "b" * 64,
                "roots": ["src"],
                "inputs": [{"path": f"src/f_{i}.py"} for i in range(1500)],
                "selected_files": [f"src/f_{i}.py" for i in range(1500)],
                "gap_ids": [f"WIN-{i:03d}" for i in range(80)] + [f"GAP-{i}" for i in range(420)],
                "linked": True,
                "source_observations": {"files": [{"path": f"src/f_{i}.py"} for i in range(2000)]},
            }
        ],
        "collection_gaps": [
            {"id": f"GAP-{i}", "kind": "dynamic", "reason": "x" * 100} for i in range(200)
        ],
        "premises": {"approvals": [{"id": f"P-{i}", "note": "n" * 100} for i in range(100)]},
        "rust_indirect_calls": None,
    }
    snap = current_store(
        ProjectRoot.of(root, None), release_core, discovery=False, cache=tmp_path / "cache"
    ).base_path
    with sqlite3.connect(snap) as db:
        db.execute("DELETE FROM verification_window")
        db.execute("DELETE FROM coverage_part")
        db.execute("DELETE FROM collection_gap")
        for index, window in enumerate(windows):
            file_id = 10000 + index
            path = locations[window["evidence"][0]]["path"]
            ref = window["evidence"][0]
            db.execute(
                "INSERT OR IGNORE INTO source_file(file_id,path) VALUES (?,?)", (file_id, path)
            )
            file_id = db.execute(
                "SELECT file_id FROM source_file WHERE path=?", (path,)
            ).fetchone()[0]
            db.execute(
                "INSERT INTO location VALUES (?,?,?,?,?,?)",
                (10000 + index, ref, file_id, index + 1, None, None),
            )
            db.execute(
                "INSERT INTO verification_window VALUES (?,?,?,?,?,?,?,?,?)",
                (
                    "WINDOWS-ACCEPTED",
                    window["id"],
                    "",
                    "assigned",
                    "core",
                    path,
                    window["line"],
                    0,
                    json.dumps(window),
                ),
            )
        coverage = huge_frame["coverage"][0]
        db.execute(
            "INSERT INTO coverage_part(part,source_digest,selected_files_json,"
            "inputs_count,gap_ids_json) "
            "VALUES (?,?,?,?,?)",
            (
                "core",
                coverage["source_digest"],
                json.dumps(coverage["selected_files"]),
                len(coverage["inputs"]),
                json.dumps(coverage["gap_ids"]),
            ),
        )
        for index, gap in enumerate(huge_frame["collection_gaps"]):
            db.execute(
                "INSERT INTO collection_gap VALUES (?,?,?,?,?,?,?)",
                (index, gap["id"], None, gap["kind"], gap["reason"], "[]", json.dumps(gap)),
            )

    page1 = query(snap, root, "windows", {"limit": 80})
    encoded = json.dumps(page1).encode()
    assert len(encoded) <= ANSWER_BYTES, f"windows response exceeded budget: {len(encoded)} bytes"
    assert page1["items"]
    assert page1["total"] == 80
    assert page1["truncated"] is True and page1["next_cursor"] is not None

    expected_locs = {loc for item in page1["items"] for loc in item["window"]["evidence"]}
    assert set(page1["locations"]) == expected_locs
    assert len(page1["locations"]) < 80  # excludes the ~2920+ unrelated locations

    [cov] = page1["scoped_coverage"]
    assert "source_observations" not in cov and "selected_files" not in cov and "inputs" not in cov
    assert cov["selected_files_count"] == 1500
    assert cov["inputs_count"] == 1500
    assert cov["gap_count"] == 500
    expected_ids = [item["window"]["id"] for item in page1["items"]]
    assert cov["gap_ids"] == expected_ids
    assert page1["collection_gaps_total"] == 200
    assert page1["collection_gaps"] == []

    # Next cursor continues cleanly without overlap.
    page2 = query(snap, root, "windows", {"limit": 50, "cursor": page1["next_cursor"]})
    assert page2["total"] == page1["total"]
    assert len(json.dumps(page2).encode()) <= ANSWER_BYTES
    ids1 = {item["window"]["id"] for item in page1["items"]}
    ids2 = {item["window"]["id"] for item in page2["items"]}
    assert ids2 and ids1.isdisjoint(ids2)
    assert page2["scoped_coverage"][0]["gap_ids"] == [
        item["window"]["id"] for item in page2["items"]
    ]


def test_mcp_cli_system_flag_and_mutual_exclusions(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "repo"
    root.mkdir()
    snap = tmp_path / "snap.sqlite3"
    snap.write_bytes(b"")
    for bad_argv in (
        ["archkeel-mcp", "--target", "--system", "--root", str(root)],
        ["archkeel-mcp", "--target", "--config", "a.toml", "--root", str(root)],
        ["archkeel-mcp", "--snapshot", str(snap), "--system", "--root", str(root)],
        ["archkeel-mcp", "--discovery", "--system", "--root", str(root)],
        ["archkeel-mcp", "--discovery", "--snapshot", str(snap), "--root", str(root)],
    ):
        monkeypatch.setattr(sys, "argv", bad_argv)
        with pytest.raises(SystemExit) as exited:
            explorer_mcp.main()
        assert exited.value.code == 2

    captured: list[tuple[Path, str | None, bool]] = []

    def fake_live(
        given_root: Path,
        config: str | None,
        system: bool,
        _lease: object,
        *,
        discovery: bool = False,
        background: bool = False,
    ) -> tuple[_ActiveSession, Path, Callable[[], None]]:
        assert background and not discovery
        captured.append((given_root, config, system))
        raise ValueError("stop-after-parse")

    monkeypatch.setattr(explorer_mcp, "_live_session", fake_live)
    monkeypatch.setitem(sys.modules, "fastmcp", type("M", (), {"FastMCP": object})())
    monkeypatch.setattr(
        sys, "argv", ["archkeel-mcp", "--root", str(root), "--config", "a.toml", "--system"]
    )
    with pytest.raises(SystemExit) as exited:
        explorer_mcp.main()
    assert exited.value.code == 2
    assert captured == [(root.resolve(), "a.toml", True)]
