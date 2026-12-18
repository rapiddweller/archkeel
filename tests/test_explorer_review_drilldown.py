# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""HTTP/MCP parity, `pair_cause` drill-down, boundary scopes, and benchmark for review queries."""

from __future__ import annotations

import json
import time
from collections.abc import Callable
from concurrent.futures import ThreadPoolExecutor
from functools import partial
from http.client import HTTPConnection
from pathlib import Path
from typing import Any

import pytest
from test_explorer_review_query import (
    create_dummy_assets,
    make_repo,
    provider_ops,
    req,
    resolve_core_bin,
    scan_repo,
)

from archkeel.explorer.http.server import _ExplorerServer
from archkeel.explorer.mcp import server as explorer_mcp
from archkeel.explorer.query.dispatch import populate, query
from archkeel.explorer.records.pages import ANSWER_BYTES
from archkeel.explorer.review.budget import project_conformance_site
from archkeel.explorer.snapshot.core_explorer_identity import snapshot_identity
from archkeel.explorer.snapshot.store import SnapshotIdentity, publish_snapshot
from archkeel.explorer.verification.finding import Basis, Finding, VerdictRows


@pytest.fixture(scope="session")
def studio_assets() -> None:
    return


@pytest.fixture(scope="session")
def core_bin() -> Path:
    return resolve_core_bin()


@pytest.fixture(scope="session")
def dummy_assets(tmp_path_factory: pytest.TempPathFactory) -> Path:
    return create_dummy_assets(tmp_path_factory)


def _pub(
    tmp_path: Path,
    name: str,
    topo: dict[str, Any],
    verdict: VerdictRows | None = None,
    post: Any = None,
) -> Path:
    snap = tmp_path / name
    publish_snapshot(
        snap,
        SnapshotIdentity("a" * 40, "c", name),
        lambda db: (populate(db, topo, tmp_path, verdict), post(db) if post else None),
        "complete",
    )
    return snap


def _finding(rule: str, fid: str, src: str, dst: str, cause: str) -> Finding:
    return Finding(
        rule,
        f"{src} -> {dst}",
        f"{src}.py:1",
        Basis.PROVEN,
        (src, dst),
        None,
        {"id": fid, "rule": rule, "source_component": src, "target_component": dst, "cause": cause},
    )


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
    source_path = root / "src/app/consumer/écrit.py"
    (root / "src/app/consumer/use.py").rename(source_path)
    snap, _ = scan_repo(root, tmp_path / "cache", core_bin, monkeypatch)
    fp = partial(snapshot_identity, snap, root, core_bin, include_checked_at=True)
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

            def _same_reply(left: dict[str, Any], right: dict[str, Any]) -> None:
                for side in (left, right):
                    assert isinstance(ts := side.get("freshness_checked_at"), str) and ts.endswith(
                        "Z"
                    )
                assert left | {"freshness_checked_at": ""} == right | {"freshness_checked_at": ""}

            mcp_rev = registered["relationship_review"](consumer="consumer", provider="provider")
            client.request("GET", "/api/v1/review?consumer=consumer&provider=provider")
            _same_reply(json.loads(client.getresponse().read()), mcp_rev)

            mcp_grp = registered["findings"](group_by="pair_cause")
            client.request("GET", "/api/v1/findings?group_by=pair_cause")
            http_grp = json.loads(client.getresponse().read())
            _same_reply(http_grp, mcp_grp)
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
            place = expanded["items"][0]["locations"][0]
            assert place["path"] == "src/app/consumer/écrit.py"
            reference = expanded["items"][0]["source_references"][0]
            assert "reference" not in place
            source = query(snap, root, "source", {"reference": reference})
            assert source["path"] == place["path"] and source["line"] == place["line"]

            source_path.write_text("# edited\n", encoding="utf-8")
            client.request("GET", "/api/v1/review?consumer=consumer&provider=provider")
            stale_http = json.loads(client.getresponse().read())
            assert stale_http["input_freshness"] == "stale"
            _same_reply(
                stale_http,
                registered["relationship_review"](consumer="consumer", provider="provider"),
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
        _finding("REQUIRES", "VIO-scoped", "comp_a", "comp_b", "missing port"),
        *[_finding("REQUIRES", f"VIO-{i}", "cx", "cy", "other") for i in range(3000)],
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
    assert elapsed_ms < 250.0 and len(json.dumps(reply).encode()) <= ANSWER_BYTES
    assert [f["id"] for f in reply["findings"]] == ["VIO-scoped"]
    assert len(reply["observed_accesses"]) == 1
    grouped = query(snap, tmp_path, "findings", {"group_by": "pair_cause"})
    assert grouped["total_findings"] == 3001 and grouped["total"] == 2
    assert len(json.dumps(grouped).encode()) <= ANSWER_BYTES


def test_grouped_findings_cursor_refusal_and_invalid_arguments(tmp_path: Path) -> None:
    topology = {"version": 1, "components": [], "modules": [], "edges": []}
    verdict = VerdictRows(
        "FAIL",
        1,
        1,
        0,
        None,
        {"R1": "R1", "R2": "R2"},
        (_finding("R1", "VIO-1", "a", "b", "c1"), _finding("R2", "VIO-2", "c", "d", "c2")),
        (),
        {},
    )
    s1 = _pub(tmp_path, "g1.sqlite3", topology, verdict)
    s2 = _pub(tmp_path, "g2.sqlite3", topology, verdict)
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
    for op, args, msg in (
        ("findings", {"group_by": "unknown"}, "invalid group_by"),
        ("relationship_review", {"direction": "sideways"}, "invalid direction"),
        ("relationship_review", {"scope_only": "maybe"}, "invalid scope_only"),
    ):
        with pytest.raises(ValueError, match=msg):
            query(s1, tmp_path, op, args)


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
    review = partial(query, snap, root, "relationship_review", current=current, digests=digests)
    inbound = review({"component": "provider", "direction": "in"})
    assert inbound["component_boundary"]["inbound_grants"] == 1
    assert inbound["component_boundary"]["outbound_grants"] == 0
    assert inbound["component_boundary"]["cross_component_relationships"] >= 1
    internal = review({"component": "provider", "scope_only": True})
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


def test_planned_grant_import_fallback_boundary_budget_new_contract_and_definition_target(
    tmp_path: Path, core_bin: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    site = {
        "source_component": "consumer",
        "target_component": "provider",
        "target_module": "app.provider.api",
        "symbol": "future",
        "binding": "app.provider.api:future",
    }
    cond_missing, row_missing = project_conformance_site(site, None, {}, [])
    assert cond_missing == "undecided"
    assert row_missing["condition"] == "undecided"
    cond_held, row_held = project_conformance_site(
        site | {"binding": "app.provider.api:Item.secret", "symbol": "Item.secret"},
        {"verdict": "undecided", "reason": "unresolved member reference cannot verify grant.uses"},
        {("consumer", "provider", "component:consumer#requires.provider"): "g1"},
        [],
    )
    assert cond_held == "undecided"
    assert "grant.uses" in str(row_held["reason"])

    # B3, C5, C6, C8: direction filtering on import fallback, boundary unit parity, budget cap,
    # and definition target resolution.
    topo: dict[str, Any] = {
        "version": 1,
        "components": [
            {"id": n, "name": n, "parent": None} for n in ("consumer", "provider", "leaf")
        ],
        "modules": [
            {
                "id": f"module:{s}",
                "name": f"app.{s}",
                "path": f"{s}.py",
                "component": c,
                "ownership": "owned",
                "language": "python",
            }
            for s, c in (("c", "consumer"), ("p", "provider"), ("l", "leaf"))
        ],
        "edges": [
            {"id": f"e{i}", "source": s, "target": t, "kind": "import", "resolution": "local"}
            for i, (s, t) in enumerate((("app.c", "app.p"), ("app.p", "app.l")), 1)
        ],
    }
    snap = _pub(tmp_path, "fallback.sqlite3", topo)
    pin = query(snap, tmp_path, "relationship_review", {"component": "provider", "direction": "in"})
    pout = query(
        snap, tmp_path, "relationship_review", {"component": "provider", "direction": "out"}
    )
    assert [s["source_component"] for s in pin["observed_accesses"]] == ["consumer"]
    assert [s["target_component"] for s in pout["observed_accesses"]] == ["leaf"]
    assert pin["component_boundary"]["outside_view_relationships"] == 1
    assert pout["component_boundary"]["outside_view_relationships"] == 1
    def_topo: dict[str, Any] = {
        "version": 1,
        "components": [{"id": n, "name": n, "parent": None} for n in ("consumer", "provider")],
        "modules": [
            {
                "id": f"module:{s}",
                "name": n,
                "path": f"{s}.py",
                "component": c,
                "ownership": "owned",
                "language": "python",
            }
            for s, n, c in (("c", "app.c", "consumer"), ("p", "app.provider.api", "provider"))
        ],
        "edges": [],
    }

    def _seed_call(db: Any, reason: str | None = None) -> None:
        db.executemany(
            "INSERT INTO element VALUES (?,?,?,?,'{}')",
            [
                ("definition:Item", "app.provider.api.Item", "class", "module:app.provider.api"),
                (
                    "definition:secret",
                    "app.provider.api.Item.secret",
                    "attribute",
                    "definition:Item",
                ),
            ],
        )
        body = {
            "source_module": "app.c",
            "target_owner": "definition:Item",
            "target_name": "app.provider.api.Item.secret",
            "resolution": "resolved",
            **({"reason": reason} if reason else {}),
        }
        db.execute(
            "INSERT INTO relation VALUES ('c1','module:app.c','definition:secret','call',?)",
            (json.dumps(body),),
        )

    def_snap = _pub(tmp_path, "def.sqlite3", def_topo, post=_seed_call)
    pair: dict[str, object] = {"consumer": "consumer", "provider": "provider"}
    def_rev = query(def_snap, tmp_path, "relationship_review", pair)
    assert def_rev["observed_accesses"][0]["target_module"] == "app.provider.api"
    assert def_rev["observed_accesses"][0]["binding"] == "app.provider.api:Item.secret"
    huge_snap = _pub(
        tmp_path, "huge.sqlite3", def_topo, post=lambda db: _seed_call(db, "x" * 20_000)
    )
    with pytest.raises(ValueError, match="snapshot answer limit"):
        query(huge_snap, tmp_path, "relationship_review", pair)

    # C7: newly created .archkeel.json on disk invalidates live_contract_revision.
    repo = tmp_path / "new_contract"
    make_repo(
        repo,
        "from app.provider.api import allowed_op\ndef run() -> int:\n    return allowed_op()\n",
        "def allowed_op() -> int:\n    return 1\n",
        provider_ops(("allowed_op", None)),
        req(["api.allowed_op"]),
    )
    s_new, fp_new = scan_repo(repo, tmp_path / "cache_new", core_bin, monkeypatch)
    base_rev = query(s_new, repo, "relationship_review", pair)["evaluated_contract_revision"]
    extra_dir = repo / "src/app/extra"
    extra_dir.mkdir(parents=True)
    extra_doc = {"schema": "archkeel-contract-6", "id": "extra", "responsibilities": ["Extra."]}
    (extra_dir / ".archkeel.json").write_text(json.dumps(extra_doc), encoding="utf-8")
    c_new, d_new = fp_new() or (None, None)
    st_new = query(s_new, repo, "relationship_review", pair, current=c_new, digests=d_new)
    assert st_new["input_freshness"] == "stale"
    assert st_new["live_contract_revision"] and st_new["live_contract_revision"] != base_rev


def test_exact_pair_cause_keeps_unresolved_endpoints_and_empty_cause(tmp_path: Path) -> None:
    topology = {"version": 1, "components": [], "modules": [], "edges": []}
    findings = tuple(
        Finding("R", "unknown", None, Basis.PROVEN, (), canonical={"id": f"U{i}", "cause": ""})
        for i in range(26)
    ) + (
        _finding("R", "known", "a", "b", ""),
        _finding("R", "empty", "", "", ""),
        Finding("R", "other", None, Basis.PROVEN, (), canonical={"id": "other", "cause": "x"}),
    )
    verdict = VerdictRows("FAIL", 1, 1, 0, None, {"R": "R"}, findings, (), {})
    snap = _pub(tmp_path, "groups.sqlite3", topology, verdict)
    args = {"match": "pair_cause", "cause": ""}
    first = query(snap, tmp_path, "findings", args)
    assert first["total"] == 26 and first["truncated"]
    second = query(snap, tmp_path, "findings", {**args, "cursor": first["next_cursor"]})
    assert not second["truncated"]
    assert {row["id"] for row in first["items"] + second["items"]} == {f"U{i}" for i in range(26)}
    blank = query(snap, tmp_path, "findings", {**args, "consumer": "", "provider": ""})
    assert [row["id"] for row in blank["items"]] == ["empty"]
    assert query(snap, tmp_path, "findings", {"cause": ""})["total"] == 29
    with pytest.raises(ValueError, match="match"):
        query(snap, tmp_path, "findings", {"match": "other"})
