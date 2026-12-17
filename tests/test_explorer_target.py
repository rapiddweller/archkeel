# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A declared architecture has no verification result."""

import json
import sqlite3
from pathlib import Path

import pytest
from jsonschema import validate

from archkeel.explorer.publish import target as core_target
from archkeel.explorer.query.dispatch import populate, query
from archkeel.explorer.records.rows import ContractRevision
from archkeel.explorer.snapshot.store import SnapshotIdentity, open_snapshot, publish_snapshot
from archkeel.explorer.stories import agent as explorer_agent
from archkeel.explorer.stories.library import list_stories
from archkeel.explorer.verification.finding import VerdictRows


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
        assert not tables.intersection({"verdict", "violation", "gap", "frame"})
        assert db.execute("SELECT digest,files FROM contract_revision").fetchone()[0] == "digest"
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
        lambda db: populate(db, topology, tmp_path, verdict),
        "complete",
    )
    item = query(path, tmp_path, "map", {})["items"][0]
    assert item["planned"] is True
    assert (item["module_count"], item["recorded_calls"], item["unresolved_calls"]) == (0, 0, 0)


def test_contract_exchange_and_projection_do_not_scan(tmp_path: Path, monkeypatch) -> None:
    request_log = []
    result = {
        "schema_version": "archkeel-core-contract-2",
        "outcome": "completed",
        "contract_schema": None,
        "contract": None,
        "revision": {"digest": "a" * 64, "files": {".archkeel.json": "b" * 64}},
        "git_head": "head",
        "dirty": True,
        "issues": [],
        "components": [
            {
                "id": "shop",
                "path": ".",
                "parent": None,
                "name": "Shop",
                "responsibilities": ["Sell goods"],
                "forbidden_responsibilities": [],
                "layer": None,
                "is_planned": True,
                "planned": ["shop:open"],
                "decided_by": "architect",
                "public": [],
                "scan": {
                    "language": "typescript",
                    "roots": ["src"],
                    "namespace": "shop",
                    "tsconfig": "tsconfig.json",
                },
            },
            {
                "id": "cart",
                "path": "cart",
                "parent": "shop",
                "name": "cart",
                "responsibilities": [],
                "forbidden_responsibilities": [],
                "layer": None,
                "is_planned": False,
                "planned": None,
                "decided_by": None,
                "public": ["cart"],
                "scan": None,
            },
        ],
        "requires": [
            {
                "source": "shop",
                "target": "cart",
                "rationale": "Use cart",
                "through": [],
                "effective_uses": [],
                "decided_by": "architect",
            }
        ],
        "layers": [{"rule": "layers", "layers": ["api", "domain"]}],
        "rules": [
            {
                "id": "layers",
                "kind": "layer_order",
                "rationale": "Order",
                "decided_by": "architect",
                "components": ["shop"],
            }
        ],
        "declarations": {
            "premises": [{"id": "p", "name": "conditional"}],
            "window_patterns": 1,
        },
    }
    schema = Path(__file__).parents[1] / "schema/archkeel-core-contract-2.schema.json"
    validate(result, json.loads(schema.read_text()))

    def exchange(binary, command, payload, **kwargs):
        request_log.append((command, json.loads(payload)))
        return json.dumps(result).encode(), 0

    monkeypatch.setattr(core_target, "exchange", exchange)
    monkeypatch.setattr(core_target, "confirm", lambda binary: None)
    contract = core_target.read_contract(tmp_path, Path("/core"))
    assert (contract.git_head, contract.dirty) == ("head", True)
    assert contract.components[0] == {
        "id": "shop",
        "path": ".",
        "parent": None,
        "name": "Shop",
        "responsibilities": ("Sell goods",),
        "forbidden_responsibilities": (),
        "layer": None,
        "is_planned": True,
        "planned": ("shop:open",),
        "decided_by": "architect",
        "public": (),
        "scan": {
            "language": "typescript",
            "roots": ("src",),
            "namespace": "shop",
            "tsconfig": "tsconfig.json",
        },
    }
    assert contract.requires[0] == {
        "source": "shop",
        "target": "cart",
        "rationale": "Use cart",
        "through": (),
        "effective_uses": [],
        "decided_by": "architect",
    }
    assert contract.layers[0] == {"rule": "layers", "layers": ("api", "domain")}
    path = tmp_path / "target.sqlite"
    identity = SnapshotIdentity("rev", "cache-policy", "source")
    core_target.publish_target(path, tmp_path, identity, contract)
    assert [entry[1]["mode"] for entry in request_log] == ["contract_v2"]
    assert all(entry[0] == "scan" for entry in request_log)
    overview = query(path, tmp_path, "overview", {})
    assert overview["artifact"]["contract_revision"] == "a" * 64
    assert overview["layers"] == [{"rule": "layers", "layers": ["api", "domain"]}]
    with open_snapshot(path) as db:
        assert json.loads(db.execute("SELECT files FROM contract_revision").fetchone()[0]) == {
            ".archkeel.json": "b" * 64
        }
    shop = overview["items"][0]
    assert shop["is_planned"] and shop["planned"] == ["shop:open"]
    assert shop["decided_by"] == "architect"
    assert overview["declared_rules"] == result["rules"]
    assert overview["declarations"] == result["declarations"]
    assert query(path, tmp_path, "map", {})["items"][0]["is_planned"] is True
    relation = query(path, tmp_path, "relations", {"element": shop["id"]})["items"][0]
    assert relation["origin"] == "declared"
    assert relation["decided_by"] == "architect"
