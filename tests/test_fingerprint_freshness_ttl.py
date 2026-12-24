# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Counter-examples and burst tests for the one session freshness owner (OD-H)."""

from __future__ import annotations

import json
import subprocess
from collections.abc import Callable
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
from datetime import UTC, datetime, timedelta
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


def _fake_clock(
    monkeypatch: pytest.MonkeyPatch, start_mono: float = 1000.0
) -> Callable[[float], None]:
    mono = [start_mono]
    utc = [datetime(2026, 12, 18, 6, 0, 0, tzinfo=UTC)]
    monkeypatch.setattr(identity, "_monotonic", lambda: mono[0])
    monkeypatch.setattr(identity, "_utc_now", lambda: utc[0])

    def advance(seconds: float) -> None:
        mono[0] += seconds
        utc[0] += timedelta(seconds=seconds)

    return advance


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


def test_call_burst_50_checks_each_mode_once(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "repo"
    _make_live_repo(root, violated=False)
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.setenv("ARCHKEEL_ALLOW_BUILD", "0")
    monkeypatch.setattr(core_binary, "locate_core", lambda: release_core)
    advance = _fake_clock(monkeypatch)
    calls = _spy_fingerprint(monkeypatch)

    with ExitStack() as lease:
        tools, code = _open_tools(root, release_core, lease)
        # First code_search builds the code index; advance clock past startup TTL.
        first_code = code.code_search("VALUE", answer="complete")
        advance(5.0)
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
            advance(0.02)

        assert sorted(calls) == [(False, False), (True, False)]
        assert len(checked_times) == 2
        base_path, code_path, code_checked_at = code.index.current(include_checked_at=True)
        assert code.index._bound(first_code["snapshot"]) == (base_path, code_path)
        assert code_checked_at in checked_times
        first_item = first_code["items"][0]
        excerpt = tools["code_source"](first_code["snapshot"], first_item["reference"])
        assert excerpt["snapshot"] == first_code["snapshot"]
        assert excerpt["freshness_checked_at"] == code_checked_at
        assert (
            tools["call_paths"](first_item["id"], first_code["snapshot"])["freshness_checked_at"]
            == code_checked_at
        )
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
    advance = _fake_clock(monkeypatch)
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
        advance(2.1)
        again = code.check_index_coverage(paths=["src/app/a/__init__.py"])
        assert again["snapshot"] == first["snapshot"]
        assert again["freshness_checked_at"] != first["freshness_checked_at"]
        assert again["coverage"]["test_definitions"] == 0
        assert "no_test_definitions_observed" in again["gaps"]
        assert "missing_definition_evidence" not in again["gaps"]
        assert reads.call_count == 1

        (root / "src/app/test_value.py").write_text("def test_value(): pass\n", encoding="utf-8")
        advance(2.1)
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
    advance = _fake_clock(monkeypatch)

    with ExitStack() as lease:
        tools, code = _open_tools(root, release_core, lease)
        t0 = tools["verdict"]()["freshness_checked_at"]
        snap0 = code.code_search("VALUE", answer="complete")["snapshot"]

        # 1. Edit within 2s stays cached with original check time; after 2s reports stale.
        target = root / "src" / "app" / "b" / "__init__.py"
        target.write_text("VALUE = 99\n", encoding="utf-8")
        advance(0.5)
        within = tools["verdict"]()
        assert within["freshness"] == "fresh"
        assert within["freshness_checked_at"] == t0
        assert tools["code_search"]("VALUE", answer="complete")["snapshot"] == snap0

        advance(1.6)  # total 2.1s elapsed
        stale_edit = tools["verdict"]()
        assert stale_edit["freshness"] == "stale"
        assert "src/app/b/__init__.py" in stale_edit["changed_inputs"]
        t1 = stale_edit["freshness_checked_at"]
        assert t1 != t0
        # Subsequent cached read stays stale, never reverts to fresh.
        advance(0.2)
        assert tools["verdict"]()["freshness"] == "stale"
        assert tools["verdict"]()["freshness_checked_at"] == t1

        # Rescan inside 2s window forces a fresh check immediately.
        rescanned = tools["rescan"]()
        assert rescanned["outcome"] == "completed"
        assert rescanned["freshness"] == "fresh"
        t2 = rescanned["freshness_checked_at"]
        assert t2 != t1

        # 2. Delete a tracked file -> stale after 2s, rescan restores fresh.
        extra = root / "src" / "app" / "b" / "extra.py"
        extra.write_text("EXTRA = 1\n", encoding="utf-8")
        subprocess.run(["git", "add", "."], cwd=root, check=True)
        commit_tree(root)
        assert tools["rescan"]()["outcome"] == "completed"
        extra.unlink()
        advance(2.1)
        stale_del = tools["verdict"]()
        assert stale_del["freshness"] == "stale"
        assert "src/app/b/extra.py" in stale_del["changed_inputs"]
        assert tools["rescan"]()["outcome"] == "completed"

        # 3. Change the contract -> stale after 2s.
        contract_file = root / ".archkeel.json"
        doc = json.loads(contract_file.read_text(encoding="utf-8"))
        doc["responsibilities"] = ["Updated responsibility"]
        contract_file.write_text(json.dumps(doc), encoding="utf-8")
        advance(2.1)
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
        advance(2.1)
        assert tools["verdict"]()["freshness"] == "stale"
        assert tools["code_search"]("VALUE", answer="complete")["snapshot"] == snap_before_branch
        refreshed = tools["rescan"]()
        assert refreshed["outcome"] == "completed"
        assert tools["verdict"]()["freshness"] == "fresh"
        assert tools["verification"]()["kind"] == "current"
        assert tools["code_search"]("VALUE", answer="complete")["snapshot"] == snap_before_branch


def test_file_changed_during_pair_comparison_is_not_hidden_by_ttl(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "repo"
    _make_live_repo(root, violated=False)
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.delenv("ARCHKEEL_ALLOW_BUILD", raising=False)
    advance = _fake_clock(monkeypatch)

    with ExitStack() as lease:
        code = open_code_tools(ProjectRoot.of(root, None), release_core, False, None, lease)
        # Warm the 2s TTL cache first.
        code.code_search("VALUE")
        advance(0.1)

        target = root / "src" / "app" / "a" / "__init__.py"
        real_paths = code.index.impact

        from archkeel.explorer.code import impact as impact_mod

        real_fn = impact_mod.paths

        def mutate_mid_comparison(*args: Any, **kwargs: Any) -> dict[str, Any]:
            target.write_text("VALUE = 777\n", encoding="utf-8")
            return real_fn(*args, **kwargs)

        monkeypatch.setattr(impact_mod, "paths", mutate_mid_comparison)
        with pytest.raises(ValueError, match="worktree changed during the comparison"):
            real_paths("local", None, None, None, 6)


def test_all_freshness_checked_snapshot_operations_emit_checked_at(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "repo"
    _make_live_repo(root, violated=True)
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.delenv("ARCHKEEL_ALLOW_BUILD", raising=False)
    monkeypatch.setattr(core_binary, "locate_core", lambda: release_core)
    _fake_clock(monkeypatch)

    with ExitStack() as lease:
        tools, _ = _open_tools(root, release_core, lease)
        expected_ts = tools["verdict"]()["freshness_checked_at"]
        assert expected_ts.endswith("Z")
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
            assert reply.get("freshness_checked_at") == expected_ts, (name, kwargs, reply)
        assert "freshness_checked_at" not in tools["engineering_review"](view="catalog")


def test_rescan_reuses_publish_fingerprint_and_never_fabricates_timestamps(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "repo"
    _make_live_repo(root, violated=False)
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.setenv("ARCHKEEL_ALLOW_BUILD", "0")
    monkeypatch.setattr(core_binary, "locate_core", lambda: release_core)
    advance = _fake_clock(monkeypatch)

    identity_calls = _spy_fingerprint(monkeypatch)

    with ExitStack() as lease:
        active, resolved_root, fp = explorer_session._live_session(root, None, False, lease)
        registry = _ToolRegistry()
        explorer_mcp._verdict_tools(registry, active, resolved_root, fp)  # type: ignore[arg-type]
        tools = registry.tools

        advance(5.0)
        identity_calls.clear()

        rescanned = tools["rescan"]()
        assert rescanned["outcome"] == "completed"
        assert rescanned["freshness"] == "fresh"
        ts = rescanned["freshness_checked_at"]
        assert isinstance(ts, str) and ts.endswith("Z")
        # The rescan summary can reuse the probe within its TTL.
        assert len(identity_calls) == 1

        # Subsequent read within TTL also avoids extra fingerprints and keeps the exact timestamp.
        assert tools["verdict"]()["freshness_checked_at"] == ts
        assert len(identity_calls) == 1

        # A caller on another thread must see the same check time.
        snap_path = active.current().path
        with ThreadPoolExecutor(max_workers=1) as pool:
            cross = pool.submit(
                identity.check_store_identity,
                snap_path,
                resolved_root,
                release_core,
                cached=True,
            ).result()
        assert cross is not None and cross.checked_at == ts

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
    _fake_clock(monkeypatch)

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
        base, original = code.index.current()
        assert code.index._bound(handle) == (base, original)
        other = tmp_path / original.name
        other.touch()
        code.index._issue(base, other)
        with pytest.raises(ValueError, match="unknown or expired code snapshot"):
            code.index._bound(handle)
