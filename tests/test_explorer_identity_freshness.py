# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Deterministic counter and parity tests for snapshot identity, freshness and Studio requests."""

from __future__ import annotations

import hashlib
import json
from collections.abc import Callable
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack, closing
from http.client import HTTPConnection
from pathlib import Path
from typing import Any

import pytest
from corpus_support import commit_tree, rust_compiler_repo
from test_explorer_mcp_workflow import _make_live_repo

from archkeel.cli import core_explorer
from archkeel.cli.core_arguments import Options, OutputMode
from archkeel.exchange.core_binary import locate_core
from archkeel.exchange.core_binding import ProjectRoot
from archkeel.exchange.core_frame import CoreError, CoreFrame, Status
from archkeel.exchange.core_topology import LIMITS, frame_topology
from archkeel.exchange.scan import ScanOptions
from archkeel.explorer.http import server as core_explorer_http
from archkeel.explorer.mcp import server as explorer_mcp
from archkeel.explorer.publish import current_store
from archkeel.explorer.publish import prepare as publisher
from archkeel.explorer.query.dispatch import query
from archkeel.explorer.records import locations
from archkeel.explorer.snapshot.store import (
    SnapshotIdentity,
    open_snapshot,
)
from archkeel.explorer.verification import verdict as explorer_verdict


def _init_repo(tmp_path: Path) -> tuple[Path, Path]:
    root = tmp_path / "repo"
    (root / "src").mkdir(parents=True)
    (root / "alt/src").mkdir(parents=True)
    (root / "alt/src/example.py").write_text("value = 1\n", encoding="utf-8")
    for folder, name in [(root, "app"), (root / "alt", "alt")]:
        (folder / "archkeel.toml").write_text(
            f"[scan]\nlanguage = 'python'\nroots = ['src']\nnamespace = '{name}'\n",
            encoding="utf-8",
        )
        (folder / ".archkeel.json").write_text(
            json.dumps({"schema": "archkeel-contract-6", "id": name, "responsibilities": ["Demo"]}),
            encoding="utf-8",
        )
    (root / "src" / "a.py").write_text("import src.b\nvalue = 1\n", encoding="utf-8")
    (root / "src" / "b.py").write_text("value = 2\n", encoding="utf-8")
    commit_tree(root)
    return root.resolve(), locate_core()


def _verification_frame(
    root: Path, *, finding_count: int = 2, status: Status = Status.FAIL
) -> CoreFrame:
    contract_digest = hashlib.sha256((root / ".archkeel.json").read_bytes()).hexdigest()
    findings = [
        {
            "id": f"F-{index:03d}",
            "rule": "NO-B",
            "status": "FAIL",
            "source_component": "comp-a",
            "target_component": "comp-b",
            "source": "src.a",
            "target": "src.b",
            "cause": f"violation {index}",
            "evidence": [f"E-{index:03d}"],
            "locations": [{"path": "src/a.py", "line": 1, "column": 1, "end_line": 1}],
            "guidance": "Remove import.",
            "from_declared_reach": False,
        }
        for index in range(finding_count)
    ]
    document: dict[str, Any] = {
        "scope": "complete",
        "contract_digest": contract_digest,
        "rule_rationales": {"NO-B": "Keep components decoupled."},
        "collection_gaps": [],
        "coverage": [
            {
                "part": None,
                "snapshot": {"root": ".", "git_head": "a" * 40, "dirty": False},
                "source_digest": "b" * 64,
            }
        ],
        "self_test": {"collect": {"contract_files": {".archkeel.json": contract_digest}}},
        "explorer": [],
        "locations": {},
        "topology": {
            "version": 1,
            "complete": True,
            "truncated": False,
            "gaps": [],
            "budgets": dict(LIMITS),
            "total": {
                **{key: 0 for key in LIMITS},
                "components": 2,
                "modules": 2,
                "edges": 1,
                "component_edges": 1,
            },
            "components": [
                {
                    "id": "comp-a",
                    "name": "comp-a",
                    "parent": None,
                    "exact_modules": ["src.a"],
                    "planned": False,
                    "layer": None,
                    "public": [],
                    "responsibilities": ["A"],
                    "forbidden_responsibilities": [],
                    "planned_public": [],
                },
                {
                    "id": "comp-b",
                    "name": "comp-b",
                    "parent": None,
                    "exact_modules": ["src.b"],
                    "planned": False,
                    "layer": None,
                    "public": [],
                    "responsibilities": ["B"],
                    "forbidden_responsibilities": [],
                    "planned_public": [],
                },
            ],
            "modules": [
                {
                    "name": "src.a",
                    "path": "src/a.py",
                    "component": "comp-a",
                    "ownership": "owned",
                    "language": "python",
                },
                {
                    "name": "src.b",
                    "path": "src/b.py",
                    "component": "comp-b",
                    "ownership": "owned",
                    "language": "python",
                },
            ],
            "edges": [
                {
                    "id": "edge-a-b",
                    "source": "src.a",
                    "target": "src.b",
                    "resolution": "resolved",
                    "count": 1,
                    "evidence": [{"path": "src/a.py", "line": 1}],
                    "evidence_total": 1,
                    "rules": [],
                }
            ],
            "component_edges": [
                {
                    "id": "cedge-a-b",
                    "source": "comp-a",
                    "target": "comp-b",
                    "resolution": "resolved",
                    "count": 1,
                    "evidence": [{"path": "src/a.py", "line": 1}],
                    "evidence_total": 1,
                    "rules": [],
                }
            ],
            "requires": [],
            "layers": [],
        },
        "verification": {
            "kind": "current",
            "mode": "verification",
            "status": status.value,
            "scope": "complete",
            "revision": {
                "git_head": "a" * 40,
                "dirty": False,
                "contract_revision": "c" * 64,
            },
            "counts": {
                "PASS": 1 if status is Status.PASS else 0,
                "CONDITIONAL_PASS": 0,
                "UNKNOWN": 0,
                "FAIL": 1 if status is Status.FAIL else 0,
            },
            "findings_count": len(findings),
            "gaps_count": 0,
            "findings": findings,
            "gaps": [],
            "unknown": [],
            "premises": [],
            "rules": [
                {
                    "id": "NO-B",
                    "kind": "forbidden_dependency",
                    "status": status.value,
                    "rationale": "Keep components decoupled.",
                }
            ],
        },
    }
    return CoreFrame(
        document=document,
        engine="core",
        status=status,
        scope="complete",
        rules={},
        violations={"NO-B": len(findings)} if status is Status.FAIL else {},
        explained={},
        beyond={},
        gaps=(),
        missing=(),
        topology=frame_topology(document, {}),
    )


def _mcp_tools(
    path: Path, root: Path, fingerprint: Callable[[], Any] | None
) -> dict[str, Callable[..., Any]]:
    registered: dict[str, Callable[..., Any]] = {}

    class Server:
        def tool(self, operation: Callable[..., Any]) -> None:
            registered[operation.__name__] = operation

    explorer_mcp._verdict_tools(Server(), path, root, fingerprint)  # type: ignore[arg-type]
    return registered


def _probe_snapshot(
    path: Path, root: Path, binary: Path, *, config: str | None = None
) -> tuple[SnapshotIdentity, str | None] | None:
    store = current_store.check_store_identity(path, root, binary, config=config)
    return None if store is None else (store.identity(), store.checked_at)


@pytest.mark.usefixtures("studio_assets")
def test_startup_checks_identity_once_and_preserves_rust_file_digests(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Startup preserves Rust file digests without reading source files in Python."""
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    root = tmp_path / "repo"
    _make_live_repo(root, violated=False)
    binary = locate_core()
    project = ProjectRoot.of(root, None)

    check_calls = 0
    real_check = current_store._call_check_identity

    def spy_check(*args: Any, **kwargs: Any) -> Any:
        nonlocal check_calls
        check_calls += 1
        return real_check(*args, **kwargs)

    source_reads = 0
    real_source_path = locations.source_path

    def spy_source_path(*args: Any, **kwargs: Any) -> Path:
        nonlocal source_reads
        source_reads += 1
        return real_source_path(*args, **kwargs)

    captured_confirm: list[Callable[[], None] | None] = []
    captured_snapshot: list[Path] = []

    def stop_immediately(server: core_explorer_http.StudioServer) -> None:
        captured_confirm.append(server.state.confirm)
        captured_snapshot.append(server.snapshot)

    monkeypatch.setattr(current_store, "_call_check_identity", spy_check)
    monkeypatch.setattr(locations, "source_path", spy_source_path)
    monkeypatch.setattr(core_explorer_http.StudioServer, "serve_forever", stop_immediately)

    code = core_explorer.launch(
        Options(port=0, no_open=True),
        OutputMode.JSON,
        project,
        binary,
        ScanOptions(),
    )
    assert code == 0
    assert check_calls == 1
    assert source_reads == 0, f"expected 0 source reads, got {source_reads}"

    # The source_file table keeps the SHA-256 digest from the Rust scan inventory.
    expected_sha = hashlib.sha256((root / "src/app/a/__init__.py").read_bytes()).hexdigest()
    with open_snapshot(captured_snapshot[0]) as db:
        stored = db.execute(
            "SELECT digest FROM source_file WHERE path='src/app/a/__init__.py'"
        ).fetchone()
        assert stored is not None and stored["digest"] == expected_sha

    # Mutation gate (`confirm_snapshot`) remains intact and rejects post-scan file edits.
    confirm = captured_confirm[0]
    assert confirm is not None
    confirm()
    (root / "src/app/a/__init__.py").write_text("value = 999\n", encoding="utf-8")
    with pytest.raises(CoreError, match="changed after the Explorer scan"):
        confirm()


@pytest.mark.usefixtures("studio_assets")
def test_query_freshness_reuses_fingerprint_digests_without_same_input_disk_reads(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Freshness checks via HTTP and MCP do 0 `_same_input` disk reads while keys match."""
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    root = tmp_path / "repo"
    _make_live_repo(root, violated=False)
    binary = locate_core()
    project = ProjectRoot.of(root, None)

    with ExitStack() as lease:
        path, _ = publisher._prepare_snapshot(
            project,
            binary,
            observed=False,
            lease=lease,
        )
        same_input_calls = 0
        real_same_input = explorer_verdict._same_input

        def spy_same_input(*args: Any, **kwargs: Any) -> bool:
            nonlocal same_input_calls
            same_input_calls += 1
            return real_same_input(*args, **kwargs)

        monkeypatch.setattr(explorer_verdict, "_same_input", spy_same_input)
        probe = lambda: _probe_snapshot(path, root, binary)  # noqa: E731

        tools = _mcp_tools(path, root, probe)
        verdict = tools["verdict"]()
        verify = tools["verify"]()
        verification = tools["verification"]()
        assert verdict["freshness"] == "fresh" and verdict["status"] == "PASS"
        assert verify["exit_code"] == 2
        assert verification["kind"] == "current" and verification["freshness"] == "fresh"
        assert same_input_calls == 0

        with (
            core_explorer_http.StudioServer(path, root, 0, fingerprint=probe) as server,
            ThreadPoolExecutor(1) as pool,
        ):
            running = pool.submit(server.serve_forever)
            try:
                for route in ("/api/v1/verdict", "/api/v1/verify", "/api/v1/verification"):
                    client = HTTPConnection("127.0.0.1", server.server_port, timeout=5)
                    try:
                        client.request("GET", route)
                        body = json.loads(client.getresponse().read())
                    finally:
                        client.close()
                    if route.endswith("verify"):
                        assert body["exit_code"] == 2
                        assert body["verdict"]["freshness"] == "fresh"
                    else:
                        assert body["freshness"] == "fresh"
            finally:
                server.shutdown()
                running.result(timeout=5)
        assert same_input_calls == 0

        # Mutate a source file: freshness flips to stale/historical and identifies changed input.
        (root / "src/app/a/__init__.py").write_text("value = 42\n", encoding="utf-8")
        stale_verdict = tools["verdict"]()
        stale_verification = tools["verification"]()
        assert stale_verdict["freshness"] == "stale"
        assert "src/app/a/__init__.py" in stale_verdict["changed_inputs"]
        assert stale_verification["kind"] == "historical"
        assert tools["verify"]()["exit_code"] == 2
        assert same_input_calls >= 1


def test_empty_commit_git_head_change_makes_snapshot_stale_and_historical(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """An empty or amended commit changes git_head while file digests stay identical."""
    import subprocess

    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    root, binary = _init_repo(tmp_path)
    project = ProjectRoot.of(root, None)
    with ExitStack() as lease:
        path, before = publisher._prepare_snapshot(
            project,
            binary,
            observed=False,
            lease=lease,
        )
        probe = lambda: _probe_snapshot(path, root, binary)  # noqa: E731
        probed = probe()
        assert probed is not None and probed[0] == before
        assert query(path, root, "verdict", {}, current=probed[0])["freshness"] == "fresh"

        # Empty commit changes HEAD without touching any tracked file bytes.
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
                "empty commit",
            ],
            cwd=root,
            check=True,
        )
        after = probe()
        assert after is not None
        assert after[0].revision != before.revision
        assert after[0].source == before.source
        assert after[0].contract == before.contract
        verdict = query(path, root, "verdict", {}, current=after[0])
        verification = query(path, root, "verification", {}, current=after[0])
        assert verdict["freshness"] == "stale"
        assert verification["freshness"] == "stale"
        assert verification["kind"] == "historical"


def test_explicit_compiler_permission_changes_decision_key(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.delenv("ARCHKEEL_ALLOW_BUILD", raising=False)
    root, binary = rust_compiler_repo(tmp_path), locate_core()
    project = ProjectRoot.of(root, None)
    cache_root = tmp_path / "cache"
    e_without = current_store._call_check_identity(
        project, binary, discovery=False, system=False, cache_root=cache_root
    )
    monkeypatch.setenv("ARCHKEEL_ALLOW_BUILD", "1")
    e_with = current_store._call_check_identity(
        project,
        binary,
        discovery=False,
        system=False,
        cache_root=cache_root,
        allow_build=True,
    )
    assert e_with.decision_key != e_without.decision_key
    assert e_with.git_head == e_without.git_head
    assert e_with.evidence_key == e_without.evidence_key


def test_verification_projection_cache_key_includes_device_and_inode(
    tmp_path: Path,
    release_core: Path,
) -> None:
    """Replacing a snapshot file with a different inode invalidates the projection cache."""
    import os
    import shutil
    import sqlite3

    from archkeel.explorer.query.projections import ProjectionCache

    root = tmp_path / "repo"
    _make_live_repo(root, violated=False)
    store = current_store.current_store(
        ProjectRoot.of(root, None), release_core, discovery=False, cache=tmp_path / "cache"
    )
    first = tmp_path / "snap.sqlite3"
    second = tmp_path / "snap-replacement.sqlite3"
    for target, status in ((first, "PASS"), (second, "FAIL")):
        shutil.copyfile(store.base_path, target)
        with closing(sqlite3.connect(target)) as db:
            db.execute("UPDATE verification_summary SET status=?", (status,))
            db.commit()
    # Keep path, size and mtime identical so only file identity distinguishes the replacement.
    st1 = first.stat()
    os.utime(second, ns=(st1.st_atime_ns, st1.st_mtime_ns))
    assert second.stat().st_size == st1.st_size
    assert second.stat().st_mtime_ns == st1.st_mtime_ns

    cache = ProjectionCache()
    with open_snapshot(first) as db:
        original = cache.for_snapshot(first)
        published = original.verification(db).published
    assert published is not None and published["status"] == "PASS"
    assert cache.for_snapshot(first) is original

    os.replace(second, first)
    assert first.stat().st_ino != st1.st_ino
    with open_snapshot(first) as db:
        replaced = cache.for_snapshot(first).verification(db).published
    assert replaced is not None and replaced["status"] == "FAIL"


def test_page_context_cache_invalidates_on_replaced_snapshot_and_does_not_stick_on_error(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    release_core: Path,
) -> None:
    """Replacing a snapshot in place invalidates `_PAGE_CONTEXTS`, and read errors never stick."""
    import os
    import shutil
    import sqlite3

    from archkeel.explorer.publish import _page_confirm as pc

    pc._PAGE_CONTEXTS.clear()
    root = tmp_path / "repo"
    _make_live_repo(root, violated=False)
    store1 = current_store.current_store(
        ProjectRoot.of(root, None), release_core, discovery=False, cache=tmp_path / "cache"
    )
    (root / "src/app/a/__init__.py").write_text("value = 999\n", encoding="utf-8")
    store2 = current_store.current_store(
        ProjectRoot.of(root, None), release_core, discovery=False, cache=tmp_path / "cache"
    )
    assert store1.identity() != store2.identity()

    page = tmp_path / "shown.sqlite3"
    replacement = tmp_path / "replacement.sqlite3"
    shutil.copyfile(store2.base_path, page)
    shutil.copyfile(store1.base_path, replacement)

    # (a) Transient read error returns None and must NOT stick in `_PAGE_CONTEXTS`.
    real_open = pc.open_snapshot
    fail_once = [True]

    def flaky_open(path: Path) -> Any:
        if fail_once[0]:
            fail_once[0] = False
            raise sqlite3.OperationalError("database is locked")
        return real_open(path)

    monkeypatch.setattr(pc, "open_snapshot", flaky_open)
    assert pc.read_page_context(page) is None
    monkeypatch.setattr(pc, "open_snapshot", real_open)
    ctx_live = pc.read_page_context(page)
    assert ctx_live is not None and ctx_live.identity == store2.identity()
    assert (
        pc.confirm_page_change(
            ctx_live,
            store2.identity(),
            store2.identity(),
            system=False,
            config_path="archkeel.toml",
            fallback_check=lambda: None,
        )
        is None
    )

    # (b) Replace snapshot at the same path with an older snapshot; must NOT return stale "current".
    st = page.stat()
    os.utime(replacement, ns=(st.st_atime_ns, st.st_mtime_ns))
    os.replace(replacement, page)
    ctx_replaced = pc.read_page_context(page)
    assert ctx_replaced is not None and ctx_replaced.identity == store1.identity()
    assert (
        pc.confirm_page_change(
            ctx_replaced,
            store2.identity(),
            store2.identity(),
            system=False,
            config_path="archkeel.toml",
            fallback_check=lambda: store2.identity(),
        )
        == pc._PAGE_CHANGED
    )


def test_page_confirm_falls_back_when_config_path_differs() -> None:
    """Mismatched `config_path` bypasses shared discovery keys and uses `fallback_check`."""
    from archkeel.explorer.publish import _page_confirm as pc
    from archkeel.explorer.snapshot.store import SnapshotContext

    ident = SnapshotIdentity("a" * 40, "b" * 64, "c" * 64)
    other = SnapshotIdentity("a" * 40, "d" * 64, "c" * 64)
    ctx = SnapshotContext(
        config_path="alt/archkeel.toml",
        discovery=False,
        system_mode=False,
        identity=ident,
        code_key=None,
    )
    assert pc.needs_verification_identity(ctx, system=False, config_path="archkeel.toml") is False
    assert (
        pc.needs_verification_identity(ctx, system=False, config_path="alt/archkeel.toml") is True
    )

    calls = 0

    def fallback_match() -> SnapshotIdentity:
        nonlocal calls
        calls += 1
        return ident

    assert (
        pc.confirm_page_change(
            ctx,
            other,
            other,
            system=False,
            config_path="archkeel.toml",
            fallback_check=fallback_match,
        )
        is None
    )
    assert calls == 1
    assert (
        pc.confirm_page_change(
            ctx,
            ident,
            ident,
            system=False,
            config_path="archkeel.toml",
            fallback_check=lambda: other,
        )
        == pc._PAGE_CHANGED
    )
