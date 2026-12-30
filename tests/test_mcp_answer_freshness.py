# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Counter-examples and burst tests for the one session freshness owner (OD-H)."""

from __future__ import annotations

import json
import subprocess
from collections.abc import Callable
from contextlib import ExitStack
from pathlib import Path
from typing import Any
from unittest.mock import patch

import pytest
from corpus_support import commit_tree
from test_explorer_mcp_workflow import _make_live_repo, _ToolRegistry

from archkeel.exchange import core_binary
from archkeel.exchange.core_binding import ProjectRoot
from archkeel.explorer.code import operations
from archkeel.explorer.code.operations import open_code_tools
from archkeel.explorer.mcp import server as explorer_mcp
from archkeel.explorer.mcp import session as explorer_session
from archkeel.explorer.publish import current_store as identity
from archkeel.explorer.snapshot.core_explorer_identity import unpack_fingerprint
from archkeel.explorer.snapshot.store import SnapshotIdentity
from archkeel.explorer.source import call_paths


def _spy_fingerprint(monkeypatch: pytest.MonkeyPatch) -> list[tuple[bool, bool]]:
    calls: list[tuple[bool, bool]] = []
    real_exchange = identity.exchange

    def spy_exchange(binary: str, command: str, payload: bytes, **kwargs: Any) -> Any:
        if command == "check-identity":
            req = json.loads(payload)
            calls.append((bool(req.get("discovery")), bool(req.get("system"))))
        return real_exchange(binary, command, payload, **kwargs)

    monkeypatch.setattr(identity, "exchange", spy_exchange)
    return calls


def _open_tools(
    root: Path, release_core: Path, lease: ExitStack
) -> tuple[dict[str, Callable[..., Any]], Any]:
    active, resolved_root, fp = explorer_session._live_session(root, None, False, lease)
    registry = _ToolRegistry()
    explorer_mcp._query_tools(registry, active, resolved_root)  # type: ignore[arg-type]
    explorer_mcp._verdict_tools(registry, active, resolved_root, fp)  # type: ignore[arg-type]
    code = open_code_tools(ProjectRoot.of(resolved_root, None), release_core, False, None, lease)
    for op in code.operations():
        registry.tool(op)
    return registry.tools, code


def test_each_call_of_a_burst_checks_the_inputs_once(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "repo"
    _make_live_repo(root, violated=False)
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.setenv("ARCHKEEL_ALLOW_BUILD", "0")
    monkeypatch.setattr(core_binary, "locate_core", lambda: release_core)
    calls = _spy_fingerprint(monkeypatch)

    with ExitStack() as lease:
        tools, code = _open_tools(root, release_core, lease)
        first_code = code.code_search("VALUE", answer="complete")
        calls.clear()

        checked_times: set[str] = set()
        for idx in range(50):
            if idx % 5 == 0:
                res = tools["verdict"]()
                checked_times.add(res["freshness_checked_at"])
            elif idx % 5 == 1:
                res = tools["findings"]()
                checked_times.add(res["freshness_checked_at"])
            elif idx % 5 == 2:
                res = tools["rules"]()
                checked_times.add(res["freshness_checked_at"])
            elif idx % 5 == 3:
                res = tools["code_search"]("VALUE", answer="complete")
                assert res["snapshot"] == first_code["snapshot"]
                checked_times.add(res["freshness_checked_at"])
            else:
                res = tools["check_index_coverage"](paths=["src/app/a/__init__.py"])
                assert res["snapshot"] == first_code["snapshot"]
                checked_times.add(res["freshness_checked_at"])

        # 30 verdict queries check the verification inputs, 20 code queries the code inputs.
        assert sorted(calls) == [(False, False)] * 30 + [(True, False)] * 20
        assert len(checked_times) == 50
        pair = code.index.current(code.index.check())
        assert code.index._bound(first_code["snapshot"]) == pair
        first_item = first_code["items"][0]
        excerpt = tools["code_source"](first_code["snapshot"], first_item["reference"])
        assert excerpt["snapshot"] == first_code["snapshot"]
        traced = tools["call_paths"](first_item["id"], first_code["snapshot"])
        assert max(checked_times) < excerpt["freshness_checked_at"] < traced["freshness_checked_at"]
        # proposals and overview never attach freshness_checked_at.
        assert "freshness_checked_at" not in tools["proposals"]()
        assert "freshness_checked_at" not in tools["overview"]()


def test_live_queries_share_only_the_current_pair_inventory(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "repo"
    _make_live_repo(root, violated=False)
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.setenv("ARCHKEEL_ALLOW_BUILD", "0")
    with (
        ExitStack() as lease,
        patch.object(operations, "inventory", wraps=operations.inventory) as reads,
        patch.object(call_paths, "inventory", reads),
    ):
        code = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        first = code.code_search("value", answer="complete")
        assert first["coverage"]["test_definitions"] == 0
        assert "no_test_definitions_observed" in first["gaps"]
        first["coverage"].clear()
        first["gaps"].clear()
        missing = code.call_paths("missing", first["snapshot"])
        assert "missing_definition_evidence" in missing["gaps"]
        assert "no_test_definitions_observed" in missing["gaps"]
        assert missing["coverage"]["test_definitions"] == 0
        again = code.check_index_coverage(paths=["src/app/a/__init__.py"])
        assert again["snapshot"] == first["snapshot"]
        assert again["freshness_checked_at"] != first["freshness_checked_at"]
        assert again["coverage"]["test_definitions"] == 0
        assert "no_test_definitions_observed" in again["gaps"]
        assert "missing_definition_evidence" not in again["gaps"]
        assert reads.call_count == 1

        (root / "src/app/test_value.py").write_text("def test_value(): pass\n", encoding="utf-8")
        changed = code.code_search("test_value", answer="complete")
        assert changed["snapshot"] != first["snapshot"]
        assert changed["coverage"]["test_definitions"] == 1
        assert "no_test_definitions_observed" not in changed["gaps"]
        assert reads.call_count == 2


def test_edit_delete_contract_and_branch_counter_examples(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "repo"
    _make_live_repo(root, violated=False)
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.delenv("ARCHKEEL_ALLOW_BUILD", raising=False)
    monkeypatch.setattr(core_binary, "locate_core", lambda: release_core)

    with ExitStack() as lease:
        tools, code = _open_tools(root, release_core, lease)
        t0 = tools["verdict"]()["freshness_checked_at"]
        snap0 = code.code_search("VALUE", answer="complete")["snapshot"]

        # 1. The first query after an edit reports stale.
        target = root / "src" / "app" / "b" / "__init__.py"
        target.write_text("VALUE = 99\n", encoding="utf-8")
        assert tools["code_search"]("VALUE", answer="complete")["snapshot"] != snap0
        stale_edit = tools["verdict"]()
        assert stale_edit["freshness"] == "stale"
        assert "src/app/b/__init__.py" in stale_edit["changed_inputs"]
        t1 = stale_edit["freshness_checked_at"]
        assert t1 != t0
        again = tools["verdict"]()
        assert again["freshness"] == "stale" and again["freshness_checked_at"] != t1

        rescanned = tools["rescan"]()
        assert rescanned["outcome"] == "completed"
        assert rescanned["freshness"] == "fresh"
        t2 = rescanned["freshness_checked_at"]
        assert t2 != t1

        # 2. Delete a tracked file -> stale, rescan restores fresh.
        extra = root / "src" / "app" / "b" / "extra.py"
        extra.write_text("EXTRA = 1\n", encoding="utf-8")
        subprocess.run(["git", "add", "."], cwd=root, check=True)
        commit_tree(root)
        assert tools["rescan"]()["outcome"] == "completed"
        extra.unlink()
        stale_del = tools["verdict"]()
        assert stale_del["freshness"] == "stale"
        assert "src/app/b/extra.py" in stale_del["changed_inputs"]
        assert tools["rescan"]()["outcome"] == "completed"

        # 3. Change the contract -> stale.
        contract_file = root / ".archkeel.json"
        doc = json.loads(contract_file.read_text(encoding="utf-8"))
        doc["responsibilities"] = ["Updated responsibility"]
        contract_file.write_text(json.dumps(doc), encoding="utf-8")
        stale_contract = tools["verdict"]()
        assert stale_contract["freshness"] == "stale"
        assert ".archkeel.json" in stale_contract["changed_inputs"]
        assert tools["rescan"]()["outcome"] == "completed"

        # 4. Switch Git branch. Only verification needs a new revision.
        snap_before_branch = tools["code_search"]("VALUE", answer="complete")["snapshot"]
        subprocess.run(["git", "checkout", "-b", "feature/other"], cwd=root, check=True)
        subprocess.run(
            [
                "git",
                "-c",
                "user.email=test@example.com",
                "-c",
                "user.name=Test",
                "commit",
                "--allow-empty",
                "-qm",
                "branch commit",
            ],
            cwd=root,
            check=True,
        )
        assert tools["verdict"]()["freshness"] == "stale"
        assert tools["code_search"]("VALUE", answer="complete")["snapshot"] == snap_before_branch
        refreshed = tools["rescan"]()
        assert refreshed["outcome"] == "completed"
        assert tools["verdict"]()["freshness"] == "fresh"
        assert tools["verification"]()["kind"] == "current"
        assert tools["code_search"]("VALUE", answer="complete")["snapshot"] == snap_before_branch


def test_all_freshness_checked_snapshot_operations_emit_checked_at(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "repo"
    _make_live_repo(root, violated=True)
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.delenv("ARCHKEEL_ALLOW_BUILD", raising=False)
    monkeypatch.setattr(core_binary, "locate_core", lambda: release_core)

    with ExitStack() as lease:
        tools, _ = _open_tools(root, release_core, lease)
        before = tools["verdict"]()["freshness_checked_at"]
        assert before.endswith("Z")
        for name, kwargs in (
            ("verify", {}),
            ("findings", {}),
            ("findings", {"group_by": "pair_cause"}),
            ("unknowns", {}),
            ("limitations", {}),
            ("rules", {}),
            ("verification", {}),
            ("windows", {}),
            ("relationship_review", {}),
            ("engineering_review", {"view": "findings"}),
        ):
            reply = tools[name](**kwargs)
            assert reply.get("freshness_checked_at", "") > before, (name, kwargs, reply)
            before = reply["freshness_checked_at"]
        assert "freshness_checked_at" not in tools["engineering_review"](view="catalog")


def test_a_rescan_never_fabricates_timestamps(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "repo"
    _make_live_repo(root, violated=False)
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.setenv("ARCHKEEL_ALLOW_BUILD", "0")
    monkeypatch.setattr(core_binary, "locate_core", lambda: release_core)

    identity_calls = _spy_fingerprint(monkeypatch)

    with ExitStack() as lease:
        active, resolved_root, fp = explorer_session._live_session(root, None, False, lease)
        registry = _ToolRegistry()
        explorer_mcp._verdict_tools(registry, active, resolved_root, fp)  # type: ignore[arg-type]
        tools = registry.tools

        identity_calls.clear()

        rescanned = tools["rescan"]()
        assert rescanned["outcome"] == "completed"
        assert rescanned["freshness"] == "fresh"
        ts = rescanned["freshness_checked_at"]
        assert isinstance(ts, str) and ts.endswith("Z")
        # One check selects the store. The summary states the freshness after the publication.
        assert len(identity_calls) == 2
        assert tools["verdict"]()["freshness_checked_at"] > ts
        assert len(identity_calls) == 3

    # Bare legacy callables and failed checks never fabricate _utc_iso().
    bare = SnapshotIdentity("rev", "contract", "src")
    assert unpack_fingerprint(lambda: bare, include_checked_at=True) == (bare, None, None)
    assert unpack_fingerprint(lambda: (bare, {"a.py": "d"}), include_checked_at=True) == (
        bare,
        {"a.py": "d"},
        None,
    )
    assert (
        identity.check_store_identity(
            tmp_path / "missing.sqlite3", tmp_path / "missing-git", release_core
        )
        is None
    )


def test_code_comparison_returns_explicit_checked_at_without_leaking_to_mr_or_snapshot(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "repo"
    _make_live_repo(root, violated=False)
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.delenv("ARCHKEEL_ALLOW_BUILD", raising=False)

    with ExitStack() as lease:
        code = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        local_impact = code.change_impact(mode="local")
        assert isinstance(local_impact.get("freshness_checked_at"), str)
        assert local_impact["freshness_checked_at"].endswith("Z")

        local_cmp = code.compare_graphs(mode="local")
        assert isinstance(local_cmp.get("freshness_checked_at"), str)
        assert local_cmp["freshness_checked_at"].endswith("Z")

        snap_id = code.code_search("VALUE")["snapshot"]
        snap_cmp = code.compare_graphs(mode="snapshot", base=snap_id, target=snap_id)
        assert "freshness_checked_at" not in snap_cmp

        mr_cmp = code.compare_graphs(mode="mr", base="HEAD", target="HEAD")
        assert "freshness_checked_at" not in mr_cmp
        mr_impact = code.change_impact(mode="mr", target="HEAD", head="HEAD")
        assert "freshness_checked_at" not in mr_impact
    with pytest.raises(ValueError, match="unknown or expired code snapshot"):
        code.index._bound(snap_id)


def test_ambiguous_snapshot_handle_is_refused(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "repo"
    _make_live_repo(root, violated=False)
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.setenv("ARCHKEEL_ALLOW_BUILD", "0")
    with ExitStack() as lease:
        code = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        handle = code.code_search("VALUE", answer="complete")["snapshot"]
        base, original = code.index.current(code.index.check())
        assert code.index._bound(handle) == (base, original)
        other = tmp_path / original.name
        other.touch()
        code.index._issue(base, other)
        with pytest.raises(ValueError, match="unknown or expired code snapshot"):
            code.index._bound(handle)


def test_a_verification_cursor_does_not_survive_a_rescan(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "repo"
    _make_live_repo(root, violated=False)
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.setattr(core_binary, "locate_core", lambda: release_core)
    refused = "stale or invalid verification cursor for this snapshot"
    with ExitStack() as lease:
        tools, _ = _open_tools(root, release_core, lease)
        first = tools["verification"](limit=1)
        cursor = first["next_cursor"]
        later = tools["verification"](limit=1, cursor=cursor)
        assert later["snapshot"] == first["snapshot"] and "freshness" not in later

        # The same inputs keep the cursor.
        assert tools["rescan"]()["outcome"] == "completed"
        assert tools["verification"](limit=1, cursor=cursor) == later

        # A new commit without an edit changes the revision that the first page stated.
        commit_tree(root)
        assert tools["rescan"]()["outcome"] == "completed"
        with pytest.raises(ValueError, match=refused):
            tools["verification"](limit=1, cursor=cursor)

        cursor = tools["verification"](limit=1)["next_cursor"]
        (root / "src/app/b/__init__.py").write_text("VALUE = 99\n", encoding="utf-8")
        assert tools["rescan"]()["outcome"] == "completed"
        with pytest.raises(ValueError, match=refused):
            tools["verification"](limit=1, cursor=cursor)


def test_a_discovery_has_no_later_verification_page(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "repo"
    _make_live_repo(root, violated=False)
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.setattr(core_binary, "locate_core", lambda: release_core)
    with ExitStack() as lease:
        active, resolved_root, fp = explorer_session._live_session(
            root, None, False, lease, discovery=True
        )
        registry = _ToolRegistry()
        explorer_mcp._verdict_tools(registry, active, resolved_root, fp)  # type: ignore[arg-type]
        first = registry.tools["verification"]()
        assert first["kind"] == "discovery" and first["freshness"] == "fresh"
        with pytest.raises(ValueError, match="stale or invalid verification cursor"):
            registry.tools["verification"](cursor="1")


def test_findings_unknowns_and_rules_cursors_bind_snapshot_table_and_filters(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "repo"
    _make_live_repo(root, violated=True)
    # Add two violations and two dynamic-import unknowns so every list has multiple pages.
    (root / "src/app/a/__init__.py").write_text(
        "from app.b import value\nVALUE = value()\neval('1')\nexec('x = 1')\n",
        encoding="utf-8",
    )
    contract_path = root / ".archkeel.json"
    doc = json.loads(contract_path.read_text(encoding="utf-8"))
    doc["rules"].append(
        {
            "id": "A-NO-B-2",
            "kind": "forbidden_dependency",
            "source": "app.a",
            "target": "app.b",
            "include_type_checking": False,
            "rationale": "Second rule so findings and rules both paginate.",
            "decided_by": "architect",
            "provenance": ["AD-1.md"],
        }
    )
    contract_path.write_text(json.dumps(doc, indent=2), encoding="utf-8")
    commit_tree(root)
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.setattr(core_binary, "locate_core", lambda: release_core)

    with ExitStack() as lease:
        tools, _ = _open_tools(root, release_core, lease)
        cases = (("findings", "violation"), ("unknowns", "gap"), ("rules", "rule_verdict"))
        # First page cursors use the scoped format and advance to a different row.
        unfiltered: dict[str, str] = {}
        for name, table in cases:
            first = tools[name](limit=1)
            cursor = first["next_cursor"]
            assert isinstance(cursor, str) and ":" in cursor, (name, first)
            unfiltered[name] = cursor
            second = tools[name](limit=1, cursor=cursor)
            assert second["snapshot"] == first["snapshot"] and second["items"] != first["items"]
            with pytest.raises(ValueError, match=f"stale or invalid {table} cursor"):
                tools[name](limit=1, cursor="00000000")

        # Cross-table cursors are refused.
        for target, source, table in (
            ("unknowns", "findings", "gap"),
            ("rules", "findings", "rule_verdict"),
            ("findings", "rules", "violation"),
        ):
            with pytest.raises(ValueError, match=f"stale or invalid {table} cursor"):
                tools[target](limit=1, cursor=unfiltered[source])

        # Filter changes invalidate cursors unconditionally.
        with pytest.raises(ValueError, match="stale or invalid violation cursor"):
            tools["findings"](limit=1, rule="A-NO-B", cursor=unfiltered["findings"])
        with pytest.raises(ValueError, match="stale or invalid gap cursor"):
            tools["unknowns"](limit=1, kind="source_resolution_gap", cursor=unfiltered["unknowns"])

        # Identical rescan preserves all three cursors.
        assert tools["rescan"]()["outcome"] == "completed"
        for name, _table in cases:
            assert tools[name](limit=1, cursor=unfiltered[name])["items"]

        # New commit (changed built_at_head) refuses all three old cursors.
        commit_tree(root)
        assert tools["rescan"]()["outcome"] == "completed"
        for name, table in cases:
            with pytest.raises(ValueError, match=f"stale or invalid {table} cursor"):
                tools[name](limit=1, cursor=unfiltered[name])

        # Changed source input refuses fresh cursors after rescan.
        fresh = {name: tools[name](limit=1)["next_cursor"] for name, _table in cases}
        (root / "src/app/b/__init__.py").write_text(
            "def value() -> int:\n    return 2\n", encoding="utf-8"
        )
        assert tools["rescan"]()["outcome"] == "completed"
        for name, table in cases:
            with pytest.raises(ValueError, match=f"stale or invalid {table} cursor"):
                tools[name](limit=1, cursor=fresh[name])
