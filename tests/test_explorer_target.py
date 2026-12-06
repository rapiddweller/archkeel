# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A declared architecture has no verification result."""

import json
import sqlite3
import sys
from dataclasses import fields
from pathlib import Path
from types import SimpleNamespace
from typing import get_type_hints

import pytest
from jsonschema import validate

from archkeel import explorer_agent, explorer_mcp
from archkeel.cli import core_explorer, core_only, core_target
from archkeel.cli.core_json import CoreError
from archkeel.explorer_queries import ContractRevision, populate, query
from archkeel.explorer_store import SnapshotIdentity, open_snapshot, publish_snapshot
from archkeel.explorer_stories import list_stories
from archkeel.explorer_verdict import VerdictRows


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
        "nodes": None,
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
            "measurement_budgets": 2,
            "facade_budgets": 3,
            "coupling_budgets": 4,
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


@pytest.mark.parametrize("violation", ["missing", "extra", "type", "nested_extra"])
def test_contract_result_rejects_schema_violations(tmp_path: Path, monkeypatch, violation) -> None:
    document = {
        "schema_version": "archkeel-core-contract-2",
        "outcome": "completed",
        "contract_schema": None,
        "contract": None,
        "nodes": None,
        "revision": {"digest": "a" * 64, "files": {}},
        "git_head": None,
        "dirty": None,
        "issues": [],
        "components": [],
        "requires": [],
        "layers": [],
        "rules": [],
        "declarations": None,
    }
    if violation == "missing":
        document.pop("requires")
    elif violation == "extra":
        document["unexpected"] = True
    elif violation == "type":
        document["dirty"] = "false"
    else:
        document["revision"]["extra"] = True
    monkeypatch.setattr(core_target, "confirm", lambda _: None)
    monkeypatch.setattr(
        core_target, "exchange", lambda *_, **__: (json.dumps(document).encode(), 0)
    )
    with pytest.raises(CoreError, match="schema"):
        core_target.read_contract(tmp_path, Path("/core"))


def test_target_accepts_full_contract_from_core(core_binary: Path) -> None:
    root = Path(__file__).parents[1] / "fixtures/target-shop"
    result = core_target.read_contract(root.resolve(), core_binary)
    assert len(result.components) == 5
    assert result.contract_schema == "archkeel-contract-5"
    assert result.contract is not None
    assert len(result.contract["components"]) == 5
    assert result.nodes is not None
    assert result.nodes[".archkeel.json"] == json.loads((root / ".archkeel.json").read_text())


def test_target_accepts_large_provenance_from_core(tmp_path: Path, core_binary: Path) -> None:
    node = {
        "schema": "archkeel-contract-5",
        "id": "root",
        "responsibilities": [],
        "forbidden_responsibilities": [],
        "rules": [
            {
                "id": "cycles",
                "kind": "no_component_cycles",
                "rationale": "Avoid cycles.",
                "decided_by": "architect",
                "provenance": ["a" * ((1 << 20) + 1)],
            }
        ],
    }
    (tmp_path / ".archkeel.json").write_text(json.dumps(node), encoding="utf-8")
    result = core_target.read_contract(tmp_path.resolve(), core_binary)
    assert result.rules[0]["id"] == "cycles"
    assert result.contract is not None
    rules = result.contract["rules"]
    assert isinstance(rules, list)
    assert rules[0]["value"]["head"]["provenance"] == node["rules"][0]["provenance"]


@pytest.mark.parametrize(
    "rule",
    [
        {"kind": "file_size", "source": {"include": ["src/**"], "exclude": []}, "max_lines": 500},
        {"kind": "unused_public", "source": "shop", "external_users": []},
        {"kind": "external_dependency_scope", "dependency": "serde", "allowed_sources": ["shop"]},
        {
            "kind": "forbidden_dependency",
            "source": "shop",
            "target": "other",
            "include_type_checking": False,
            "target_symbol": None,
        },
        {"kind": "forbidden_construct", "source": "shop", "constructs": ["getattr"]},
        {"kind": "complete_requires"},
        {"kind": "sibling_isolation", "members": ["shop.a", "shop.b"]},
        {"kind": "complete_assignment", "source": "shop"},
        {"kind": "complete_external_scope", "source": "shop"},
        {"kind": "root_layout", "root": "shop", "allowed_children": []},
        {"kind": "layer_order", "layers": ["app", "data"]},
        {"kind": "no_component_cycles", "level": None, "components": None},
        {"kind": "interface_boundary", "include_type_checking": True},
    ],
)
def test_real_core_node_rule_documents(tmp_path: Path, core_binary: Path, rule) -> None:
    rule.update(
        id="rule", rationale="Keep direction.", decided_by="architect", provenance=["design.md"]
    )
    node = {
        "schema": "archkeel-contract-5",
        "id": "shop",
        "responsibilities": [],
        "forbidden_responsibilities": [],
        "public": None,
        "planned": [],
        "layer": None,
        "requires": None,
        "scan": {"language": "python", "roots": ["src"], "namespace": "shop"},
        "rules": [rule],
        "declarations": {"public_api": []},
    }
    (tmp_path / ".archkeel.json").write_text(json.dumps(node), encoding="utf-8")
    try:
        result = core_target.read_contract(tmp_path.resolve(), core_binary)
    except core_target.TargetRefused as error:
        pytest.fail(str(error.issues))
    assert result.nodes == {".archkeel.json": node}


def test_real_core_refuses_invalid_node(tmp_path: Path, core_binary: Path) -> None:
    node = {
        "schema": "archkeel-contract-5",
        "id": "shop",
        "responsibilities": [],
        "forbidden_responsibilities": [],
        "rules": None,
    }
    (tmp_path / ".archkeel.json").write_text(json.dumps(node), encoding="utf-8")
    with pytest.raises(core_target.TargetRefused) as refused:
        core_target.read_contract(tmp_path.resolve(), core_binary)
    assert refused.value.issues[0]["kind"] == "invalid_node"


def test_real_core_reads_uml_and_checks_its_provenance(tmp_path: Path, core_binary: Path) -> None:
    node = {
        "schema": "archkeel-contract-5",
        "id": "shop",
        "responsibilities": ["Sell orders."],
        "forbidden_responsibilities": [],
        "requires": [{"component": "billing", "rationale": "Charge orders."}],
        "declarations": {
            "uml": {
                "schema_version": "1.3.0",
                "entities": [
                    {
                        "id": "thing",
                        "kind": "class",
                        "qualified_name": "shop.Thing",
                        "language": "python",
                        "presence": "planned",
                        "responsibilities": ["Represent a thing."],
                        "provenance": ["design.md"],
                    },
                    {
                        "id": "submit",
                        "kind": "function",
                        "qualified_name": "shop.submit",
                        "language": "python",
                        "presence": "planned",
                        "responsibilities": ["Submit an order."],
                        "visibility": {"kind": "public", "basis": "declared"},
                        "signature": {
                            "parameters": [
                                {"name": "order", "annotation": "shop.Thing", "kind": "positional"},
                                {
                                    "name": "attempts",
                                    "annotation": "int",
                                    "kind": "keyword_only",
                                    "default": "1",
                                    "default_known": True,
                                },
                            ],
                            "returns": "shop.Receipt",
                        },
                        "provenance": ["design.md"],
                    },
                    {
                        "id": "amount",
                        "kind": "attribute",
                        "qualified_name": "shop.Thing.amount",
                        "language": "python",
                        "parent_id": "thing",
                        "presence": "planned",
                        "annotation": "decimal.Decimal",
                        "visibility": {"kind": "private"},
                        "responsibilities": ["Hold the amount."],
                        "provenance": ["design.md"],
                    },
                    {
                        "id": "gateway",
                        "kind": "interface",
                        "qualified_name": "shop.Gateway",
                        "language": "python",
                        "presence": "planned",
                        "responsibilities": ["Accept orders."],
                        "provenance": ["design.md"],
                    },
                    {
                        "id": "accept",
                        "kind": "method",
                        "qualified_name": "shop.Gateway.accept",
                        "language": "python",
                        "parent_id": "gateway",
                        "presence": "planned",
                        "visibility": {"kind": "public"},
                        "signature": {
                            "parameters": [{"name": "item", "annotation": "shop.Thing"}],
                            "returns": "None",
                        },
                        "responsibilities": ["Accept an order."],
                        "provenance": ["design.md"],
                    },
                ],
                "relationships": [
                    {
                        "id": "relation",
                        "kind": "references",
                        "source_id": "submit",
                        "target_id": "thing",
                        "provenance": ["design.md"],
                    }
                ],
                "scopes": [
                    {
                        "scope_id": "thing",
                        "mode": "open",
                        "rationale": "Open scope.",
                        "entity_kinds": ["method"],
                        "provenance": ["design.md"],
                    }
                ],
            }
        },
    }
    (tmp_path / ".archkeel.json").write_text(json.dumps(node), encoding="utf-8")
    child = {
        "schema": "archkeel-contract-5",
        "id": "billing",
        "responsibilities": [],
        "forbidden_responsibilities": [],
    }
    (tmp_path / "billing").mkdir()
    (tmp_path / "billing" / ".archkeel.json").write_text(json.dumps(child), encoding="utf-8")
    try:
        result = core_target.read_contract(tmp_path.resolve(), core_binary)
    except core_target.TargetRefused as error:
        pytest.fail(str(error.issues))
    assert result.nodes == {".archkeel.json": node, "billing/.archkeel.json": child}
    path = tmp_path / "target.sqlite"
    core_target.publish_target(path, tmp_path, SnapshotIdentity("rev", "policy", "source"), result)
    scene = query(path, tmp_path, "map", {})
    assert scene["declared_uml"] == node["declarations"]["uml"]
    billing = query(path, tmp_path, "overview", {"parent": "component:billing"})
    assert billing["contract_marker"] == "archkeel-contract-5"
    assert billing["contract_node"] == child
    assert "contract_document" not in billing
    node["declarations"]["uml"]["entities"][0]["provenance"] = []
    (tmp_path / ".archkeel.json").write_text(json.dumps(node), encoding="utf-8")
    with pytest.raises(core_target.TargetRefused) as refused:
        core_target.read_contract(tmp_path.resolve(), core_binary)
    assert refused.value.issues[0]["kind"] == "invalid_node"
    assert "Target needs independent provenance" in refused.value.issues[0]["message"]
    node["declarations"]["uml"]["entities"][0]["provenance"] = ["design.md"]
    node["declarations"]["uml"]["relationships"][0]["provenance"] = []
    (tmp_path / ".archkeel.json").write_text(json.dumps(node), encoding="utf-8")
    with pytest.raises(core_target.TargetRefused) as refused:
        core_target.read_contract(tmp_path.resolve(), core_binary)
    assert "Target needs independent provenance" in refused.value.issues[0]["message"]
    node["declarations"]["uml"]["relationships"][0]["provenance"] = ["design.md"]
    node["declarations"]["uml"]["scopes"][0]["provenance"] = []
    (tmp_path / ".archkeel.json").write_text(json.dumps(node), encoding="utf-8")
    with pytest.raises(core_target.TargetRefused) as refused:
        core_target.read_contract(tmp_path.resolve(), core_binary)
    assert (
        "Target completeness needs rationale and provenance" in refused.value.issues[0]["message"]
    )
    node["provenance"] = ["design.md"]
    (tmp_path / ".archkeel.json").write_text(json.dumps(node), encoding="utf-8")
    with pytest.raises(core_target.TargetRefused) as refused:
        core_target.read_contract(tmp_path.resolve(), core_binary)
    assert "node fields mismatch" in refused.value.issues[0]["message"]


def test_real_core_node_preserves_declarations_and_optional_presence(
    tmp_path: Path, core_binary: Path
) -> None:
    node = {
        "schema": "archkeel-contract-5",
        "id": "shop",
        "responsibilities": [],
        "forbidden_responsibilities": [],
        "public": None,
        "planned": [],
        "scan": None,
        "declarations": {
            "public_api": [],
            "compat": [],
            "measurement_budgets": [],
            "facade_budgets": [],
            "coupling_budgets": [],
        },
    }
    (tmp_path / ".archkeel.json").write_text(json.dumps(node), encoding="utf-8")
    try:
        result = core_target.read_contract(tmp_path.resolve(), core_binary)
    except core_target.TargetRefused as error:
        pytest.fail(str(error.issues))
    assert result.nodes == {".archkeel.json": node}


def test_node_schema_rejects_invalid_rule_from_core(
    tmp_path: Path, core_binary: Path, monkeypatch
) -> None:
    node = {
        "schema": "archkeel-contract-5",
        "id": "shop",
        "responsibilities": [],
        "forbidden_responsibilities": [],
        "rules": [
            {
                "id": "cycles",
                "kind": "no_component_cycles",
                "rationale": "Avoid cycles.",
                "decided_by": "architect",
                "provenance": ["design.md"],
            }
        ],
    }
    (tmp_path / ".archkeel.json").write_text(json.dumps(node), encoding="utf-8")
    exchange = core_target.exchange

    def corrupt(*args, **kwargs):
        raw, status = exchange(*args, **kwargs)
        document = json.loads(raw)
        document["nodes"][".archkeel.json"]["rules"][0]["kind"] = "not_a_rule"
        return json.dumps(document).encode(), status

    monkeypatch.setattr(core_target, "exchange", corrupt)
    with pytest.raises(CoreError, match="schema"):
        core_target.read_contract(tmp_path.resolve(), core_binary)


def test_new_reader_rejects_old_response_version(
    tmp_path: Path, core_binary: Path, monkeypatch
) -> None:
    node = {
        "schema": "archkeel-contract-5",
        "id": "shop",
        "responsibilities": [],
        "forbidden_responsibilities": [],
    }
    (tmp_path / ".archkeel.json").write_text(json.dumps(node), encoding="utf-8")
    exchange = core_target.exchange

    def old_response(*args, **kwargs):
        raw, status = exchange(*args, **kwargs)
        document = json.loads(raw)
        document["schema_version"] = "archkeel-core-contract-1"
        return json.dumps(document).encode(), status

    monkeypatch.setattr(core_target, "exchange", old_response)
    with pytest.raises(CoreError, match="schema"):
        core_target.read_contract(tmp_path.resolve(), core_binary)


@pytest.mark.parametrize("components", [[], None, ["shop", "shop"]])
def test_node_schema_rejects_invalid_layer_components(
    tmp_path: Path, core_binary: Path, monkeypatch, components
) -> None:
    node = {
        "schema": "archkeel-contract-5",
        "id": "shop",
        "responsibilities": [],
        "forbidden_responsibilities": [],
        "rules": [
            {
                "id": "layers",
                "kind": "layer_order",
                "rationale": "Order layers.",
                "decided_by": "architect",
                "provenance": ["design.md"],
                "layers": ["app"],
                "components": ["shop"],
            }
        ],
    }
    (tmp_path / ".archkeel.json").write_text(json.dumps(node), encoding="utf-8")
    exchange = core_target.exchange

    def corrupt(*args, **kwargs):
        raw, status = exchange(*args, **kwargs)
        document = json.loads(raw)
        document["nodes"][".archkeel.json"]["rules"][0]["components"] = components
        return json.dumps(document).encode(), status

    monkeypatch.setattr(core_target, "exchange", corrupt)
    with pytest.raises(CoreError, match="schema"):
        core_target.read_contract(tmp_path.resolve(), core_binary)


def test_node_schema_rejects_empty_layer_name(
    tmp_path: Path, core_binary: Path, monkeypatch
) -> None:
    node = {
        "schema": "archkeel-contract-5",
        "id": "shop",
        "responsibilities": [],
        "forbidden_responsibilities": [],
        "rules": [
            {
                "id": "layers",
                "kind": "layer_order",
                "rationale": "Order layers.",
                "decided_by": "architect",
                "provenance": ["design.md"],
                "layers": ["app"],
            }
        ],
    }
    (tmp_path / ".archkeel.json").write_text(json.dumps(node), encoding="utf-8")
    exchange = core_target.exchange

    def corrupt(*args, **kwargs):
        raw, status = exchange(*args, **kwargs)
        document = json.loads(raw)
        document["nodes"][".archkeel.json"]["rules"][0]["layers"] = [""]
        return json.dumps(document).encode(), status

    monkeypatch.setattr(core_target, "exchange", corrupt)
    with pytest.raises(CoreError, match="schema"):
        core_target.read_contract(tmp_path.resolve(), core_binary)


@pytest.mark.parametrize("include", [[], ["../outside"], ["src/x**y"]])
def test_node_schema_rejects_invalid_file_patterns(
    tmp_path: Path, core_binary: Path, monkeypatch, include
) -> None:
    node = {
        "schema": "archkeel-contract-5",
        "id": "shop",
        "responsibilities": [],
        "forbidden_responsibilities": [],
        "rules": [
            {
                "id": "size",
                "kind": "file_size",
                "rationale": "Limit size.",
                "decided_by": "architect",
                "provenance": ["design.md"],
                "source": {"include": ["src/**"]},
                "max_lines": 500,
            }
        ],
    }
    (tmp_path / ".archkeel.json").write_text(json.dumps(node), encoding="utf-8")
    exchange = core_target.exchange

    def corrupt(*args, **kwargs):
        raw, status = exchange(*args, **kwargs)
        document = json.loads(raw)
        document["nodes"][".archkeel.json"]["rules"][0]["source"]["include"] = include
        return json.dumps(document).encode(), status

    monkeypatch.setattr(core_target, "exchange", corrupt)
    with pytest.raises(CoreError, match="schema"):
        core_target.read_contract(tmp_path.resolve(), core_binary)


def test_node_schema_rejects_empty_budget_provenance(
    tmp_path: Path, core_binary: Path, monkeypatch
) -> None:
    node = {
        "schema": "archkeel-contract-5",
        "id": "shop",
        "responsibilities": [],
        "forbidden_responsibilities": [],
        "declarations": {
            "measurement_budgets": [{"name": "cycle_edges", "provenance": ["design.md"]}]
        },
    }
    (tmp_path / ".archkeel.json").write_text(json.dumps(node), encoding="utf-8")
    exchange = core_target.exchange

    def corrupt(*args, **kwargs):
        raw, status = exchange(*args, **kwargs)
        document = json.loads(raw)
        document["nodes"][".archkeel.json"]["declarations"]["measurement_budgets"][0][
            "provenance"
        ] = []
        return json.dumps(document).encode(), status

    monkeypatch.setattr(core_target, "exchange", corrupt)
    with pytest.raises(CoreError, match="schema"):
        core_target.read_contract(tmp_path.resolve(), core_binary)


@pytest.mark.parametrize(
    ("field", "value"),
    [
        ("id", "invalid/name"),
        ("responsibilities", ["same", "same"]),
        ("responsibilities", ["  "]),
        ("scan", {"language": "python", "roots": [], "namespace": "shop"}),
        ("scan", {"language": "python", "roots": ["../outside"], "namespace": "shop"}),
        ("scan", {"language": "python", "roots": ["src"], "namespace": "shop", "tsconfig": None}),
    ],
)
def test_node_schema_rejects_invalid_node_fields(
    tmp_path: Path, core_binary: Path, monkeypatch, field, value
) -> None:
    node = {
        "schema": "archkeel-contract-5",
        "id": "shop",
        "responsibilities": [],
        "forbidden_responsibilities": [],
    }
    (tmp_path / ".archkeel.json").write_text(json.dumps(node), encoding="utf-8")
    exchange = core_target.exchange

    def corrupt(*args, **kwargs):
        raw, status = exchange(*args, **kwargs)
        document = json.loads(raw)
        document["nodes"][".archkeel.json"][field] = value
        return json.dumps(document).encode(), status

    monkeypatch.setattr(core_target, "exchange", corrupt)
    with pytest.raises(CoreError, match="schema"):
        core_target.read_contract(tmp_path.resolve(), core_binary)


def test_node_schema_accepts_nested_uml_presence() -> None:
    from archkeel.cli.core_schema import _problem

    schema = json.loads(
        (Path(__file__).parents[1] / "schema/archkeel-core-contract-2.schema.json").read_text()
    )
    node = {
        "schema": "archkeel-contract-5",
        "id": "shop",
        "responsibilities": [],
        "forbidden_responsibilities": [],
        "declarations": {
            "uml": {
                "schema_version": "1.3.0",
                "entities": [
                    {
                        "id": "thing",
                        "kind": "class",
                        "qualified_name": "shop.Thing",
                        "language": "python",
                        "parent_id": None,
                        "visibility": {"spelling": None},
                        "signature": {
                            "parameters": [
                                {
                                    "name": "x",
                                    "annotation": None,
                                    "default": None,
                                    "default_known": False,
                                }
                            ],
                            "returns": None,
                        },
                        "provenance": ["design.md"],
                        "responsibilities": [],
                    }
                ],
                "relationships": [],
                "scopes": [],
            }
        },
    }
    node_schema = schema["$defs"]["Node"]
    assert _problem(node, node_schema, schema, "node") is None
    node["declarations"]["uml"]["entities"][0]["provenance"] = ["design.md", "design.md"]
    assert _problem(node, node_schema, schema, "node") is not None
    node["declarations"]["uml"]["entities"][0]["provenance"] = ["design.md"]
    node["declarations"]["uml"]["entities"][0]["annotation"] = ""
    assert _problem(node, node_schema, schema, "node") is not None
    node["declarations"]["uml"]["entities"][0]["annotation"] = None
    node["declarations"]["uml"]["entities"][0]["signature"]["parameters"] = None
    assert _problem(node, node_schema, schema, "node") is not None


def test_contract_decoder_covers_schema_properties() -> None:
    path = Path(__file__).parents[1] / "schema/archkeel-core-contract-2.schema.json"
    schema = json.loads(path.read_text())
    assert set(schema["properties"]) == {
        field.name for field in fields(core_target.ContractResult)
    } | {"schema_version", "outcome", "issues"}
    for name in (
        "Component",
        "Require",
        "LayerOrder",
        "ScanSummary",
        "Issue",
        "RuleSummary",
        "DeclarationSummary",
        "PremiseSummary",
    ):
        property_name = {"Component": "components", "LayerOrder": "layers"}.get(name)
        definition = (
            schema["properties"][property_name]["items"]["$ref"].split("/")[-1]
            if property_name
            else name
        )
        assert set(schema["$defs"][definition]["properties"]) == set(
            get_type_hints(vars(core_target)[name])
        )
    assert set(schema["$defs"]["Revision"]["properties"]) == {
        field.name for field in fields(ContractRevision)
    }


def test_contract_result_rejects_repeated_json_keys(tmp_path: Path, monkeypatch) -> None:
    monkeypatch.setattr(core_target, "confirm", lambda _: None)
    monkeypatch.setattr(
        core_target,
        "exchange",
        lambda *_, **__: (b'{"outcome":"refused","outcome":"completed"}', 0),
    )
    with pytest.raises(CoreError, match="repeats the key"):
        core_target.read_contract(tmp_path, Path("/core"))


def test_contract_reader_rejects_a_32_mib_digest(tmp_path: Path, monkeypatch) -> None:
    document = {
        "schema_version": "archkeel-core-contract-2",
        "outcome": "completed",
        "contract_schema": None,
        "contract": None,
        "nodes": None,
        "git_head": None,
        "dirty": None,
        "declarations": None,
        "revision": {"digest": "a" * (32 << 20), "files": {}},
        "issues": [],
        "components": [],
        "requires": [],
        "layers": [],
        "rules": [],
    }
    data = json.dumps(document).encode()
    monkeypatch.setattr(core_target, "confirm", lambda _: None)
    monkeypatch.setattr(core_target, "exchange", lambda *_, **__: (data, 0))
    with pytest.raises(CoreError, match="limit|invalid revision digest"):
        core_target.read_contract(tmp_path, Path("/core"))


@pytest.mark.parametrize("digest", ["a" * 63, "g" * 64, "A" * 64])
def test_contract_reader_rejects_invalid_digests(tmp_path: Path, monkeypatch, digest: str) -> None:
    document = {
        "schema_version": "archkeel-core-contract-2",
        "outcome": "completed",
        "contract_schema": None,
        "contract": None,
        "nodes": None,
        "git_head": None,
        "dirty": None,
        "declarations": None,
        "revision": {"digest": digest, "files": {}},
        "issues": [],
        "components": [],
        "requires": [],
        "layers": [],
        "rules": [],
    }
    monkeypatch.setattr(core_target, "confirm", lambda _: None)
    monkeypatch.setattr(
        core_target, "exchange", lambda *_, **__: (json.dumps(document).encode(), 0)
    )
    with pytest.raises(CoreError, match="invalid revision digest"):
        core_target.read_contract(tmp_path, Path("/core"))


@pytest.mark.skipif(sys.platform == "win32", reason="executable test script uses a POSIX shebang")
@pytest.mark.parametrize("kind", ["large_digest", "large_response"])
def test_oversized_core_result_is_refused_without_artifact(tmp_path, monkeypatch, capsys, kind):
    root = tmp_path / "project"
    root.mkdir()
    cache = tmp_path / "cache"
    binary = tmp_path / "core"
    if kind == "large_digest":
        body = (
            "doc={'schema_version':'archkeel-core-contract-2','outcome':'completed','revision':{'digest':'a'*(32<<20),'files':{}},"
            "'contract':None,'nodes':None,'contract_schema':None,'git_head':None,'dirty':None,"
            "'declarations':None,'issues':[],'components':[],'requires':[],'layers':[],'rules':[]}\n"
            "sys.stdout.write(json.dumps(doc))\n"
        )
    else:
        body = "sys.stdout.buffer.write(b'x'*((64<<20)+1))\n"
    binary.write_text(f"#!{sys.executable}\nimport json, sys\nsys.stdin.read()\n{body}")
    binary.chmod(0o755)
    monkeypatch.setenv("XDG_CACHE_HOME", str(cache))
    monkeypatch.setattr(core_only, "locate_core", lambda: binary)
    assert core_only.run(["studio", "--target", "--root", str(root), "--json"]) == 2
    result = json.loads(capsys.readouterr().out)
    assert result["refusal"]["kind"] == "core_error"
    expected = "invalid revision digest" if kind == "large_digest" else "limit"
    assert expected in result["refusal"]["message"]
    assert not list(cache.rglob("*.sqlite3"))


@pytest.mark.parametrize(
    "kind", ["duplicate_id", "unknown_reference", "invalid_node", "unsafe_path", "missing_root"]
)
def test_refused_contract_never_publishes(tmp_path: Path, monkeypatch, capsys, kind: str) -> None:
    root = tmp_path / "empty"
    root.mkdir()
    cache = tmp_path / "cache"
    binary = tmp_path / "core"
    binary.write_bytes(b"core")
    request_log = []
    issue = {"kind": kind, "path": ".archkeel.json", "component_id": None, "message": "bad"}
    response = {
        "schema_version": "archkeel-core-contract-2",
        "outcome": "refused",
        "contract_schema": None,
        "contract": None,
        "nodes": None,
        "revision": None,
        "git_head": None,
        "dirty": None,
        "issues": [issue],
        "components": [],
        "requires": [],
        "layers": [],
        "rules": [],
        "declarations": None,
    }

    def exchange(_binary, command, payload, **kwargs):
        request_log.append((command, json.loads(payload)))
        return json.dumps(response).encode(), 0

    monkeypatch.setenv("XDG_CACHE_HOME", str(cache))
    monkeypatch.setattr(core_only, "locate_core", lambda: binary)
    monkeypatch.setattr(core_target, "confirm", lambda _: None)
    monkeypatch.setattr(core_target, "exchange", exchange)
    assert core_only.run(["studio", "--target", "--root", str(root), "--json"]) == 2
    result = json.loads(capsys.readouterr().out)
    assert result["issues"] == [issue]
    assert not list(cache.rglob("*.sqlite3"))
    assert [request["mode"] for _, request in request_log] == ["contract_v2"]


def test_mcp_starts_from_target_without_snapshot(tmp_path: Path, monkeypatch) -> None:
    root = tmp_path / "empty"
    root.mkdir()
    binary = tmp_path / "core"
    binary.write_bytes(b"core")
    requests = []
    response = {
        "schema_version": "archkeel-core-contract-2",
        "outcome": "completed",
        "contract_schema": None,
        "contract": None,
        "nodes": None,
        "revision": {"digest": "a" * 64, "files": {}},
        "git_head": None,
        "dirty": None,
        "issues": [],
        "components": [],
        "requires": [],
        "layers": [],
        "rules": [],
        "declarations": None,
    }

    def exchange(_binary, command, payload, **kwargs):
        requests.append((command, json.loads(payload)))
        return json.dumps(response).encode(), 0

    class Server:
        def __init__(self, _name):
            self.tools = {}

        def tool(self, function):
            self.tools[function.__name__] = function

        def run(self, transport):
            assert transport == "stdio"
            assert self.tools["overview"]()["artifact"]["kind"] == "target"
            assert self.tools["verdict"]()["reason"] == "no verification"

    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.setitem(sys.modules, "fastmcp", SimpleNamespace(FastMCP=Server))
    monkeypatch.setattr(sys, "argv", ["archkeel-mcp", "--target", "--root", str(root)])
    monkeypatch.setattr(core_explorer, "locate_core", lambda: binary)
    monkeypatch.setattr(core_target, "confirm", lambda _: None)
    monkeypatch.setattr(core_target, "exchange", exchange)
    explorer_mcp.main()
    assert [request["mode"] for _, request in requests] == ["contract_v2"]


@pytest.mark.parametrize("command", ["studio", "explore"])
def test_target_command_serves_without_git_or_scan(tmp_path: Path, monkeypatch, capsys, command):
    root = tmp_path / "empty"
    root.mkdir()
    binary = tmp_path / "core"
    binary.write_bytes(b"core")
    requests = []
    response = {
        "schema_version": "archkeel-core-contract-2",
        "outcome": "completed",
        "contract_schema": None,
        "contract": None,
        "nodes": None,
        "revision": {"digest": "a" * 64, "files": {}},
        "git_head": None,
        "dirty": None,
        "issues": [],
        "components": [],
        "requires": [],
        "layers": [],
        "rules": [],
        "declarations": None,
    }

    def exchange(_binary, kind, payload, **kwargs):
        requests.append((kind, json.loads(payload)))
        return json.dumps(response).encode(), 0

    class Server:
        server_port = 1234

        def __init__(self, path, served_root, report, port, confirm, fingerprint):
            assert served_root == root
            assert report is None and fingerprint is None
            assert query(path, root, "overview", {})["artifact"]["kind"] == "target"

        def __enter__(self):
            return self

        def __exit__(self, *args):
            return None

        def serve_forever(self):
            pass

    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.setattr(core_only, "locate_core", lambda: binary)
    monkeypatch.setattr(core_target, "confirm", lambda _: None)
    monkeypatch.setattr(core_target, "exchange", exchange)
    monkeypatch.setattr(core_explorer, "_ExplorerServer", Server)
    assert core_only.run([command, "--target", "--root", str(root), "--json", "--no-open"]) == 0
    result = json.loads(capsys.readouterr().out)
    assert result["root"] == str(root)
    assert [request["mode"] for _, request in requests] == ["contract_v2"]


def test_target_keeps_the_marker_6_documents_and_holds_through_shared_query(
    tmp_path: Path, core_binary: Path
) -> None:
    """The v6 documents travel whole, from the Core result to the queries."""
    api = {
        "schema": "archkeel-contract-6",
        "id": "api",
        "responsibilities": ["Serve one call."],
        "provides": [
            {
                "id": "calls",
                "operations": [
                    {
                        "name": "fetch",
                        "binding": "pkg.api:fetch",
                        "async": True,
                        "signature": {
                            "parameters": [{"name": "cursor", "type": {"optional": "text"}}],
                            "returns": "bool",
                        },
                        "errors": ["Failure"],
                    }
                ],
            }
        ],
        "types": [
            {"kind": "record", "name": "Failure", "fields": [{"name": "message", "type": "text"}]}
        ],
    }
    root = {
        "schema": "archkeel-contract-6",
        "id": "app",
        "responsibilities": ["Use the api."],
        "requires": [
            {
                "component": "api",
                "rationale": "Fetch.",
                "through": ["calls.fetch"],
                "obligation": "required",
            }
        ],
    }
    (tmp_path / ".archkeel.json").write_text(json.dumps(root), encoding="utf-8")
    (tmp_path / "api").mkdir()
    (tmp_path / "api" / ".archkeel.json").write_text(json.dumps(api), encoding="utf-8")
    result = core_target.read_contract(tmp_path.resolve(), core_binary)
    assert result.contract_schema == "archkeel-contract-6"
    assert result.nodes is None
    assert result.documents == {".archkeel.json": root, "api/.archkeel.json": api}
    path = tmp_path / "target.sqlite"
    core_target.publish_target(path, tmp_path, SnapshotIdentity("rev", "policy", "source"), result)
    scene = query(path, tmp_path, "map", {})
    overview = query(path, tmp_path, "overview", {"parent": "component:api"})
    assert overview["contract_marker"] == "archkeel-contract-6"
    assert overview["contract_document"] == api
    assert "contract_node" not in overview, "a marker-6 body is never a marker-5 node"
    assert overview["contract_path"] == "api/.archkeel.json"
    assert "declared_uml" not in scene, "the schema never allows declared_uml: null"
    held = {(hold["capability"], hold["item"]) for hold in scene["declared_hold"]}
    assert ("X9 obligation", "requires api") in held
    assert ("S8 signature conformity", "calls.fetch") in held
