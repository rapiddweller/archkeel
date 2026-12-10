# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""HTTP/MCP parity, `pair_cause` drill-down, boundary scopes, and benchmark for review queries."""

from __future__ import annotations

import json
import time
from collections.abc import Callable
from concurrent.futures import ThreadPoolExecutor
from http.client import HTTPConnection
from pathlib import Path
from typing import Any

import pytest
from test_explorer_review_query import (
    core_bin as core_bin,
)
from test_explorer_review_query import (
    dummy_assets as dummy_assets,
)
from test_explorer_review_query import (
    make_repo,
    provider_ops,
    req,
    scan_repo,
)
from test_explorer_review_query import (
    studio_assets as studio_assets,
)

from archkeel import explorer_mcp
from archkeel.cli.core_explorer_http import _ExplorerServer
from archkeel.explorer_finding import Basis, Finding
from archkeel.explorer_queries import populate, query
from archkeel.explorer_store import SnapshotIdentity, publish_snapshot
from archkeel.explorer_verdict import _ANSWER_BYTES, VerdictRows


def _assert_short(text: str) -> None:
    assert len(text) < 100_000, "relationship_review must never json.loads the full frame"


def test_http_mcp_parity_pair_cause_drilldown_and_freshness_fingerprinting(
    tmp_path: Path, core_bin: Path, monkeypatch: pytest.MonkeyPatch, dummy_assets: Path
) -> None:
    root = tmp_path / "parity"
    make_repo(
        root,
        "from app.provider.api import allowed_op, forbidden_op\n"
        "def run() -> int:\n    return allowed_op() + forbidden_op()\n",
        "def allowed_op() -> int:\n    return 1\n\ndef forbidden_op() -> int:\n    return 2\n",
        provider_ops(("allowed_op", None)),
        req(["api.allowed_op"]),
    )
    snap, fp = scan_repo(root, tmp_path / "cache", core_bin, monkeypatch)
    registered: dict[str, Callable[..., Any]] = {}

    class Server:
        def tool(self, fn: Callable[..., Any]) -> None:
            registered[fn.__name__] = fn

    explorer_mcp._verdict_tools(Server(), snap, root, fp)  # type: ignore[arg-type]
    with (
        _ExplorerServer(snap, root, 0, fingerprint=fp, assets_dir=dummy_assets) as server,
        ThreadPoolExecutor() as pool,
    ):
        running = pool.submit(server.serve_forever)
        try:
            client = HTTPConnection("127.0.0.1", server.server_port, timeout=3)
            mcp_rev = registered["relationship_review"](consumer="consumer", provider="provider")
            client.request("GET", "/api/v1/review?consumer=consumer&provider=provider")
            http_rev = json.loads(client.getresponse().read())
            assert http_rev == mcp_rev

            mcp_grp = registered["findings"](group_by="pair_cause")
            client.request("GET", "/api/v1/findings?group_by=pair_cause")
            http_grp = json.loads(client.getresponse().read())
            assert http_grp == mcp_grp
            assert http_grp["total_findings"] == 2 and http_grp["total"] == 2
            g0 = http_grp["items"][0]
            expanded = registered["findings"](
                rule=g0["rule_ids"][0],
                consumer=g0["consumer"],
                provider=g0["provider"],
                cause=g0["cause"],
            )
            assert [r["id"] for r in expanded["items"]] == g0["sample_finding_ids"]
            assert "group_by" not in registered["findings"]()

            (root / "src" / "app" / "consumer" / "use.py").write_text(
                "# edited\n", encoding="utf-8"
            )
            client.request("GET", "/api/v1/review?consumer=consumer&provider=provider")
            stale_http = json.loads(client.getresponse().read())
            assert stale_http["input_freshness"] == "stale"
            assert stale_http == registered["relationship_review"](
                consumer="consumer", provider="provider"
            )
        finally:
            server.shutdown()
            running.result(timeout=3)


def test_scoped_review_benchmark_skips_full_repo_findings_and_frame_parse(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    topology = {
        "version": 1,
        "components": [
            {"id": "comp_a", "name": "comp_a", "parent": None, "modules": ["app.a"]},
            {"id": "comp_b", "name": "comp_b", "parent": None, "modules": ["app.b"]},
        ],
        "modules": [
            {
                "name": "app.a",
                "path": "src/a.py",
                "component": "comp_a",
                "ownership": "owned",
                "language": "python",
            },
            {
                "name": "app.b",
                "path": "src/b.py",
                "component": "comp_b",
                "ownership": "owned",
                "language": "python",
            },
        ],
        "edges": [],
        "requires": [
            {
                "source": "comp_a",
                "target": "comp_b",
                "rationale": "Ok.",
                "through": ["app.b:ok"],
                "granted_operations": ["api.ok"],
            }
        ],
        "explorer": [
            {
                "part": None,
                "language": "python",
                "files": [],
                "symbols": [],
                "calls": [],
                "imports": [
                    {
                        "id": "IMP-target",
                        "source_module": "app.a",
                        "target_module": "app.b",
                        "symbol": "ok",
                        "resolution": "local",
                        "evidence_ids": ["EVD-1"],
                    },
                    *[
                        {
                            "id": f"IMP-n-{i}",
                            "source_module": "app.other",
                            "target_module": "app.else",
                            "symbol": "x",
                            "resolution": "local",
                            "evidence_ids": ["EVD-1"],
                        }
                        for i in range(1500)
                    ],
                ],
            }
        ],
        "locations": {"EVD-1": {"path": "src/a.py", "line": 1}},
    }
    findings = [
        Finding(
            "REQUIRES",
            "app.a -> app.b:bad",
            "src/a.py:2",
            Basis.PROVEN,
            ("comp_a", "comp_b"),
            None,
            {
                "id": "VIO-scoped",
                "rule": "REQUIRES",
                "source_component": "comp_a",
                "target_component": "comp_b",
                "source": "app.a",
                "observed_binding": "app.b:bad",
                "cause": "missing port",
                "evidence": ["EVD-1"],
                "locations": [{"path": "src/a.py", "line": 2}],
            },
        ),
        *[
            Finding(
                "REQUIRES",
                f"x{i} -> y{i}",
                "x.py:1",
                Basis.PROVEN,
                ("cx", "cy"),
                None,
                {
                    "id": f"VIO-{i}",
                    "rule": "REQUIRES",
                    "source_component": "cx",
                    "target_component": "cy",
                    "cause": "other",
                    "evidence": [],
                    "locations": [],
                },
            )
            for i in range(3000)
        ],
    ]
    verdict = VerdictRows(
        "FAIL", 1, 1, 0, None, {"REQUIRES": "Only granted."}, tuple(findings), (), {}
    )
    huge_frame = {
        "verification": {
            "mode": "verification",
            "revision": {"git_head": "a" * 40, "contract_revision": "b" * 64},
            "findings": [{"id": f"F-{i}", "text": "x" * 200} for i in range(5000)],
        }
    }
    snap = tmp_path / "bench.sqlite3"
    publish_snapshot(
        snap,
        SnapshotIdentity("a" * 40, "c", "s"),
        lambda db: (
            populate(db, topology, tmp_path, verdict),
            db.execute("CREATE TABLE frame(document TEXT NOT NULL)"),
            db.execute("INSERT INTO frame VALUES (?)", (json.dumps(huge_frame),)),
        ),
        "complete",
    )
    real_loads = json.loads
    monkeypatch.setattr(
        json, "loads", lambda t, *a, **kw: (_assert_short(t), real_loads(t, *a, **kw))[1]
    )
    t0 = time.perf_counter()
    reply = query(
        snap, tmp_path, "relationship_review", {"consumer": "comp_a", "provider": "comp_b"}
    )
    elapsed_ms = (time.perf_counter() - t0) * 1000
    assert elapsed_ms < 250.0 and len(json.dumps(reply).encode()) <= _ANSWER_BYTES
    assert [f["id"] for f in reply["findings"]] == ["VIO-scoped"]
    assert len(reply["observed_accesses"]) == 1
    grouped = query(snap, tmp_path, "findings", {"group_by": "pair_cause"})
    assert grouped["total_findings"] == 3001 and grouped["total"] == 2
    assert len(json.dumps(grouped).encode()) <= _ANSWER_BYTES


def test_grouped_findings_cursor_refusal_and_invalid_arguments(tmp_path: Path) -> None:
    topology = {"version": 1, "components": [], "modules": [], "edges": []}
    verdict = VerdictRows(
        "FAIL",
        1,
        1,
        0,
        None,
        {"R1": "R1", "R2": "R2"},
        (
            Finding(
                "R1",
                "a -> b",
                "a.py:1",
                Basis.PROVEN,
                ("a", "b"),
                None,
                {
                    "id": "VIO-1",
                    "rule": "R1",
                    "source_component": "a",
                    "target_component": "b",
                    "cause": "c1",
                },
            ),
            Finding(
                "R2",
                "c -> d",
                "c.py:1",
                Basis.PROVEN,
                ("c", "d"),
                None,
                {
                    "id": "VIO-2",
                    "rule": "R2",
                    "source_component": "c",
                    "target_component": "d",
                    "cause": "c2",
                },
            ),
        ),
        (),
        {},
    )
    s1, s2 = tmp_path / "g1.sqlite3", tmp_path / "g2.sqlite3"
    publish_snapshot(
        s1,
        SnapshotIdentity("r1", "c", "s1"),
        lambda db: populate(db, topology, tmp_path, verdict),
        "complete",
    )
    publish_snapshot(
        s2,
        SnapshotIdentity("r2", "c", "s2"),
        lambda db: populate(db, topology, tmp_path, verdict),
        "complete",
    )
    p1 = query(s1, tmp_path, "findings", {"group_by": "pair_cause", "limit": 1})
    p2 = query(
        s1,
        tmp_path,
        "findings",
        {"group_by": "pair_cause", "limit": 1, "cursor": p1["next_cursor"]},
    )
    assert len(p2["items"]) == 1 and p2["items"] != p1["items"]
    with pytest.raises(ValueError, match="stale or invalid"):
        query(
            s2,
            tmp_path,
            "findings",
            {"group_by": "pair_cause", "limit": 1, "cursor": p1["next_cursor"]},
        )
    with pytest.raises(ValueError, match="invalid group_by"):
        query(s1, tmp_path, "findings", {"group_by": "unknown"})
    with pytest.raises(ValueError, match="invalid direction"):
        query(s1, tmp_path, "relationship_review", {"direction": "sideways"})
    with pytest.raises(ValueError, match="invalid scope_only"):
        query(s1, tmp_path, "relationship_review", {"scope_only": "maybe"})


def test_component_boundary_directions_and_live_contract_revision_drift(
    tmp_path: Path, core_bin: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "boundary"
    make_repo(
        root,
        "from app.provider.api import allowed_op\ndef run() -> int:\n    return allowed_op()\n",
        "def helper() -> int:\n    return 1\n\ndef allowed_op() -> int:\n    return helper()\n",
        provider_ops(("allowed_op", None)),
        req(["api.allowed_op"]),
    )
    snap, fp = scan_repo(root, tmp_path / "cache", core_bin, monkeypatch)
    current, digests = fp() or (None, None)
    inbound = query(
        snap,
        root,
        "relationship_review",
        {"component": "provider", "direction": "in"},
        current=current,
        digests=digests,
    )
    assert inbound["component_boundary"]["inbound_grants"] == 1
    assert inbound["component_boundary"]["outbound_grants"] == 0
    assert inbound["component_boundary"]["cross_component_relationships"] >= 1
    internal = query(
        snap,
        root,
        "relationship_review",
        {"component": "provider", "scope_only": True},
        current=current,
        digests=digests,
    )
    assert internal["scope_only"] is True and internal["contract_grants"] == []
    assert internal["component_boundary"]["outside_view_relationships"] >= 1
    prov_file = root / "src" / "app" / "provider" / ".archkeel.json"
    prov_doc = json.loads(prov_file.read_text(encoding="utf-8"))
    prov_doc["responsibilities"] = ["Own provider and expose API."]
    prov_file.write_text(json.dumps(prov_doc), encoding="utf-8")
    cur2, dig2 = fp() or (None, None)
    drifted = query(
        snap,
        root,
        "relationship_review",
        {"consumer": "consumer", "provider": "provider"},
        current=cur2,
        digests=dig2,
    )
    assert drifted["input_freshness"] == "stale"
    assert drifted["evaluated_contract_revision"] == inbound["evaluated_contract_revision"]
    assert isinstance(drifted["live_contract_revision"], str)
    assert len(drifted["live_contract_revision"]) == 64
    assert drifted["live_contract_revision"] != drifted["evaluated_contract_revision"]
