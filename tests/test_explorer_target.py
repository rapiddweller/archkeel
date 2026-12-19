# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A declared architecture has no verification result."""

import json
import sqlite3
from pathlib import Path

import pytest
from archkeel.exchange.native_scan import SCAN_PROTOCOL
from archkeel.explorer.publish import current_store
from archkeel.explorer.query.dispatch import query
from archkeel.explorer.records.rows import ContractRevision
from archkeel.explorer.snapshot.store import SnapshotIdentity, open_snapshot
from archkeel.explorer.stories import agent as explorer_agent
from archkeel.explorer.stories.library import list_stories
from archkeel.explorer.verification.finding import VerdictRows
from store_fixture import populate, publish_snapshot


def test_target_queries_keep_declarations_without_verification(tmp_path: Path) -> None:
    path = tmp_path / "target.sqlite"
    revision = ContractRevision("digest", {".archkeel.json": "file-digest"})
    topology = {
        "version": 1,
        "components": [{"id": "shop", "name": "Shop", "parent": None, "is_planned": True}],
        "modules": [],
        "edges": [],
    }

    def build(db: sqlite3.Connection) -> None:
        populate(db, topology, tmp_path, contract_revision=revision)

    publish_snapshot(
        path, SnapshotIdentity("rev", "cache-policy", "source"), build, "not collected"
    )
    overview = query(path, tmp_path, "overview", {})
    assert overview["artifact"] == {"kind": "target", "contract_revision": "digest"}
    assert overview["items"][0]["is_planned"] is True
    assert overview["coverage"] is None
    for operation in ("overview", "children", "search"):
        args = {"text": "shop"} if operation == "search" else {}
        for item in query(path, tmp_path, operation, args)["items"]:
            assert all(
                item[field] is None
                for field in ("module_count", "recorded_calls", "unresolved_calls")
            )
    for view in ("components", "modules", "hierarchy"):
        scene = query(path, tmp_path, "map", {"view": view})
        assert scene["module_total"] is None
        if view != "components":
            assert scene["total"] is None
        for item in scene["items"] + scene["groups"]:
            assert all(
                item[field] is None
                for field in ("module_count", "recorded_calls", "unresolved_calls")
            )
    aggregate = json.dumps(["system", "components", "", "x", "y", "call", "resolved"])
    result = query(path, tmp_path, "relations", {"aggregate": aggregate})
    assert result["total"] is None and result["count"] is None
    with pytest.raises(ValueError, match="without collected evidence"):
        list_stories(tmp_path, path)
    with pytest.raises(ValueError, match="without collected evidence"):
        explorer_agent._facts(tmp_path, path, "", "shop")
    with open_snapshot(path) as db:
        tables = {row[0] for row in db.execute("SELECT name FROM sqlite_schema WHERE type='table'")}
        assert not tables.intersection({"verdict", "frame"})
        for empty_tbl in ("verification_summary", "violation", "gap"):
            assert db.execute(f"SELECT count(*) FROM {empty_tbl}").fetchone()[0] == 0
        assert (
            db.execute("SELECT digest, files_json FROM contract_revision").fetchone()[0]
            == "digest"
        )
    for operation in ("verdict", "verify", "findings", "unknowns", "windows", "rules"):
        assert query(path, tmp_path, operation, {}) == {
            "snapshot": path.stem,
            "status": "not_available",
            "reason": "no verification",
        }


@pytest.mark.parametrize("verified", [False, True])
def test_scanned_artifacts_keep_measured_counts(tmp_path: Path, verified: bool) -> None:
    path = tmp_path / "scanned.sqlite"
    topology = {
        "version": 1,
        "components": [{"id": "shop", "name": "Shop", "parent": None, "planned": True}],
        "modules": [],
        "edges": [],
    }
    verdict = VerdictRows("PASS", 0, 0, 0, None, {}, (), (), {}) if verified else None
    publish_snapshot(
        path,
        SnapshotIdentity("rev", "policy", "source"),
        lambda db: populate(
            db, topology | {"observed_only": not verified}, tmp_path, verdict
        ),
        "complete",
        discovery=not verified,
    )
    item = query(path, tmp_path, "map", {})["items"][0]
    assert item["planned"] is True
    assert (item["module_count"], item["recorded_calls"], item["unresolved_calls"]) == (0, 0, 0)


def test_contract_exchange_and_projection_do_not_scan(
    tmp_path: Path, core_binary: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    import hashlib

    root = tmp_path / "project"
    (root / "cart").mkdir(parents=True)
    root_doc = {
        "schema": "archkeel-contract-6",
        "id": "shop",
        "name": "Shop",
        "responsibilities": ["Sell goods"],
        "forbidden_responsibilities": [],
        "decided_by": "architect",
        "provides": [
            {
                "id": "api",
                "operations": [
                    {"name": "open", "binding": "shop:open", "lifecycle": "planned"}
                ],
            }
        ],
        "requires": [
            {
                "component": "cart",
                "rationale": "Use cart",
                "through": [],
                "decided_by": "architect",
            }
        ],
        "rules": [
            {
                "id": "layers",
                "kind": "layer_order",
                "layers": ["api", "domain"],
                "rationale": "Order",
                "decided_by": "architect",
                "provenance": ["README.md"],
            }
        ],
        "declarations": {
            "premises": [
                {
                    "id": "p",
                    "name": "conditional",
                    "statement": "Conditional premise.",
                    "decided_by": "architect",
                }
            ],
            "window_patterns": [
                {
                    "id": "wp-1",
                    "window_kind": "python_import_system",
                    "rationale": "Known pattern.",
                    "decided_by": "architect",
                }
            ],
        },
    }
    cart_doc = {
        "schema": "archkeel-contract-6",
        "id": "cart",
        "responsibilities": ["Hold cart items"],
    }
    (root / ".archkeel.json").write_text(json.dumps(root_doc), encoding="utf-8")
    (root / "cart" / ".archkeel.json").write_text(json.dumps(cart_doc), encoding="utf-8")
    root_sha = hashlib.sha256((root / ".archkeel.json").read_bytes()).hexdigest()
    cart_sha = hashlib.sha256((root / "cart" / ".archkeel.json").read_bytes()).hexdigest()

    request_log = []
    real_exchange = current_store.exchange

    def spy_exchange(binary, command, payload, **kwargs):
        request_log.append((command, json.loads(payload)))
        return real_exchange(binary, command, payload, **kwargs)

    monkeypatch.setattr(current_store, "exchange", spy_exchange)
    path, _, _ = current_store.publish_rust_store(
        root.resolve(),
        core_binary,
        {
            "protocol": SCAN_PROTOCOL,
            "mode": "contract_v2",
            "root": str(root.resolve()),
            "config": "archkeel.toml",
        },
        cache=tmp_path / "cache",
    )
    assert [entry[1]["mode"] for entry in request_log] == ["contract_v2"]
    assert all(entry[0] == "scan" for entry in request_log)
    overview = query(path, root, "overview", {})
    assert len(overview["artifact"]["contract_revision"]) == 64
    assert overview["layers"] == [{"rule": "layers", "layers": ["api", "domain"]}]
    with open_snapshot(path) as db:
        assert json.loads(
            db.execute("SELECT files_json FROM contract_revision").fetchone()[0]
        ) == {
            ".archkeel.json": root_sha,
            "cart/.archkeel.json": cart_sha,
        }
    shop = overview["items"][0]
    assert shop["is_planned"] and shop["planned"] == ["shop:open"]
    assert shop["decided_by"] == "architect"
    assert overview["declared_rules"][0]["id"] == "layers"
    assert overview["declarations"]["premises"] == [{"id": "p", "name": "conditional"}]
    assert overview["declarations"]["window_patterns"] == 1
    assert query(path, root, "map", {})["items"][0]["is_planned"] is True
    relation = query(path, root, "relations", {"element": shop["id"]})["items"][0]
    assert relation["origin"] == "declared"
    assert relation["decided_by"] == "architect"
