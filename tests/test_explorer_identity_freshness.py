# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Deterministic counter and parity tests for snapshot identity, freshness and Studio requests."""

from __future__ import annotations

import hashlib
import json
from collections.abc import Callable
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
from http.client import HTTPConnection
from pathlib import Path
from typing import Any

import pytest
from corpus_support import commit_tree

from archkeel import explorer_mcp, explorer_queries, explorer_verdict
from archkeel.cli import core_explorer, core_explorer_http, core_explorer_identity
from archkeel.cli.core_arguments import Options, OutputMode
from archkeel.cli.core_binding import ProjectRoot
from archkeel.cli.core_frame import CoreError, CoreFrame, Status
from archkeel.cli.core_topology import LIMITS, frame_topology
from archkeel.explorer_queries import query
from archkeel.explorer_store import (
    SnapshotIdentity,
    open_snapshot,
)


def _init_repo(tmp_path: Path) -> tuple[Path, Path]:
    root = tmp_path / "repo"
    (root / "src").mkdir(parents=True)
    (root / "alt").mkdir(parents=True)
    (root / "archkeel.toml").write_text("[scan]\nlanguage = 'python'\n", encoding="utf-8")
    (root / "alt" / "archkeel.toml").write_text("[scan]\nlanguage = 'python'\n", encoding="utf-8")
    (root / ".archkeel.json").write_text(
        json.dumps({"schema": "archkeel-contract-6", "id": "app", "responsibilities": ["Demo"]}),
        encoding="utf-8",
    )
    (root / "src" / "a.py").write_text("import src.b\nvalue = 1\n", encoding="utf-8")
    (root / "src" / "b.py").write_text("value = 2\n", encoding="utf-8")
    commit_tree(root)
    binary = tmp_path / "core"
    binary.write_bytes(b"fake-core-binary")
    return root.resolve(), binary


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


def _discovery_frame() -> dict[str, object]:
    return {
        "explorer": [],
        "locations": {},
    }


def _mcp_tools(
    path: Path, root: Path, fingerprint: Callable[[], Any] | None
) -> dict[str, Callable[..., Any]]:
    registered: dict[str, Callable[..., Any]] = {}

    class Server:
        def tool(self, operation: Callable[..., Any]) -> None:
            registered[operation.__name__] = operation

    explorer_mcp._verdict_tools(Server(), path, root, fingerprint)  # type: ignore[arg-type]
    return registered


@pytest.mark.usefixtures("studio_assets")
def test_startup_fingerprints_twice_and_populate_reuses_file_digests(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Startup runs 2 fingerprints (pre/post TOCTOU) and populate does 0 location disk hashes."""
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    root, binary = _init_repo(tmp_path)
    project = ProjectRoot.of(root, None)

    fp_calls = 0
    real_fp = core_explorer._fingerprint

    def spy_fp(*args: Any, **kwargs: Any) -> tuple[SnapshotIdentity, dict[str, str]]:
        nonlocal fp_calls
        fp_calls += 1
        return real_fp(*args, **kwargs)

    populate_disk_reads = 0
    real_source_path = explorer_queries._source_path

    def spy_source_path(*args: Any, **kwargs: Any) -> Path:
        nonlocal populate_disk_reads
        populate_disk_reads += 1
        return real_source_path(*args, **kwargs)

    captured_confirm: list[Callable[[], None] | None] = []
    captured_snapshot: list[Path] = []

    def stop_immediately(server: core_explorer_http._ExplorerServer) -> None:
        captured_confirm.append(server.confirm)
        captured_snapshot.append(server.snapshot)

    monkeypatch.setattr(core_explorer, "_fingerprint", spy_fp)
    monkeypatch.setattr(core_explorer_identity, "_fingerprint", spy_fp)
    monkeypatch.setattr(explorer_queries, "_source_path", spy_source_path)
    monkeypatch.setattr(core_explorer_http._ExplorerServer, "serve_forever", stop_immediately)

    code = core_explorer.launch(
        Options(port=0, no_open=True),
        OutputMode.JSON,
        project,
        binary,
        lambda _proj: (b"", _verification_frame(root)),
        verified=True,
    )
    assert code == 0
    assert fp_calls == 2, f"expected 2 startup fingerprints (pre+post scan), got {fp_calls}"
    assert populate_disk_reads == 0, f"expected 0 populate disk hashes, got {populate_disk_reads}"

    # Location table still carries the exact SHA-256 digest reused from `_fingerprint`.
    expected_sha = hashlib.sha256((root / "src" / "a.py").read_bytes()).hexdigest()
    with open_snapshot(captured_snapshot[0]) as db:
        stored = db.execute("SELECT digest FROM location WHERE path='src/a.py'").fetchone()
        assert stored is not None and stored["digest"] == expected_sha

    # Mutation gate (`confirm_snapshot`) remains intact and rejects post-scan file edits.
    confirm = captured_confirm[0]
    assert confirm is not None
    confirm()
    (root / "src" / "a.py").write_text("value = 999\n", encoding="utf-8")
    with pytest.raises(CoreError, match="changed after the Explorer scan"):
        confirm()


@pytest.mark.usefixtures("studio_assets")
def test_query_freshness_reuses_fingerprint_digests_without_same_input_disk_reads(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Freshness checks via HTTP and MCP do 0 `_same_input` disk reads when digests are passed."""
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    root, binary = _init_repo(tmp_path)
    project = ProjectRoot.of(root, None)

    with ExitStack() as lease:
        path, identity = core_explorer._prepare_snapshot(
            project,
            binary,
            lambda _proj: (b"", _verification_frame(root, status=Status.PASS, finding_count=0)),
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
        probe = lambda: core_explorer_identity.snapshot_identity(path, root, binary)  # noqa: E731

        # Exercise MCP tools with shared `snapshot_identity`.
        tools = _mcp_tools(path, root, probe)
        verdict = tools["verdict"]()
        verify = tools["verify"]()
        verification = tools["verification"]()
        assert verdict["freshness"] == "fresh" and verdict["status"] == "PASS"
        # Historical PASS can never become current verification.
        assert verify["exit_code"] == 2
        assert verification["kind"] == "current" and verification["freshness"] == "fresh"
        assert same_input_calls == 0

        # Exercise Studio HTTP server with shared `snapshot_identity`.
        with (
            core_explorer_http._ExplorerServer(path, root, 0, fingerprint=probe) as server,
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

        # Mutate a source file: freshness flips to stale/historical with 0 disk re-hashes.
        (root / "src" / "a.py").write_text("value = 42\n", encoding="utf-8")
        stale_verdict = tools["verdict"]()
        stale_verification = tools["verification"]()
        assert stale_verdict["freshness"] == "stale"
        assert "src/a.py" in stale_verdict["changed_inputs"]
        assert stale_verification["kind"] == "historical"
        assert tools["verify"]()["exit_code"] == 2
        assert same_input_calls == 0

        # Fallback path when legacy callers pass only `SnapshotIdentity` without `digests`.
        fallback = query(path, root, "verdict", {}, current=identity)
        assert fallback["freshness"] == "stale"
        assert same_input_calls >= 1
