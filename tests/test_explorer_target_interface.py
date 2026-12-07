# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Run the real Core on the owner target and read the declared Evaluation interface.

The interface is a modelling proposal. Only the signature of `evaluate` is real.
"""

import json
import shutil
from pathlib import Path

import pytest

from archkeel.cli import core_target
from archkeel.explorer_queries import query
from archkeel.explorer_store import SnapshotIdentity

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / "fixtures" / "archkeel-target"
SOURCE = ROOT / "native" / "eval" / "src" / "lib.rs"
SOURCE_LINE = 162


def _publish(tmp_path: Path, release_core: Path, root: Path) -> dict:
    contract = core_target.read_contract(root, release_core)
    snapshot = tmp_path / "target.sqlite"
    core_target.publish_target(snapshot, root, SnapshotIdentity("rev", "policy", "tree"), contract)
    scene = query(snapshot, root, "map", {"parent": "component:eval", "view": "components"})
    return scene["declared_uml"]


def _copy(tmp_path: Path) -> Path:
    return Path(shutil.copytree(FIXTURE, tmp_path / "archkeel-target"))


def _by_id(uml: dict) -> dict[str, dict]:
    return {entity["id"]: entity for entity in uml["entities"]}


@pytest.mark.skip(
    reason="fixtures/archkeel-target is still marker-5: the Contract owner migrates it to marker-6 (S1); the test then runs unchanged"
)
def test_published_uml_holds_the_interface_and_the_real_signature(
    tmp_path: Path, release_core: Path
) -> None:
    uml = _publish(tmp_path, release_core, _copy(tmp_path))
    entities = _by_id(uml)

    interface = entities["evaluation"]
    assert interface["kind"] == "interface"
    assert interface["presence"] == "planned"
    assert "signature" not in interface

    operation = entities["evaluation-evaluate"]
    assert (operation["kind"], operation["parent_id"]) == ("method", "evaluation")
    assert operation["visibility"] == {"kind": "public", "basis": "declared"}
    assert [(p["name"], p["annotation"]) for p in operation["signature"]["parameters"]] == [
        ("model", "&Model"),
        ("hold", "Option<&Reason>"),
    ]
    assert operation["signature"]["returns"] == "Vec<Outcome>"

    assert {
        id_: entities[id_]["qualified_name"]
        for id_ in ("type-model", "type-reason", "type-outcome")
    } == {
        "type-model": "native.archkeel_model.model.Model",
        "type-reason": "native.archkeel_model.reason.Reason",
        "type-outcome": "native.archkeel_eval.decide.Outcome",
    }
    assert {entities[id_]["kind"] for id_ in ("type-model", "type-reason", "type-outcome")} == {
        "class"
    }
    assert all(entity["provenance"] for entity in uml["entities"])


@pytest.mark.skip(
    reason="fixtures/archkeel-target is still marker-5: the Contract owner migrates it to marker-6 (S1); the test then runs unchanged"
)
def test_declared_signature_is_the_signature_in_the_source(
    tmp_path: Path, release_core: Path
) -> None:
    operation = _by_id(_publish(tmp_path, release_core, _copy(tmp_path)))["evaluation-evaluate"]
    signature = operation["signature"]
    arguments = ", ".join(f"{p['name']}: {p['annotation']}" for p in signature["parameters"])
    declared = f"pub fn evaluate({arguments}) -> {signature['returns']} {{"
    assert SOURCE.read_text().splitlines()[SOURCE_LINE - 1] == declared


@pytest.mark.skip(
    reason="fixtures/archkeel-target is still marker-5: the Contract owner migrates it to marker-6 (S1); the test then runs unchanged"
)
def test_published_uml_binds_provider_consumer_and_types(
    tmp_path: Path, release_core: Path
) -> None:
    uml = _publish(tmp_path, release_core, _copy(tmp_path))
    entities = _by_id(uml)
    edges = uml["relationships"]
    operations = [
        entity["id"]
        for entity in uml["entities"]
        if entity.get("parent_id") == "evaluation" and entity["kind"] == "method"
    ]
    assert operations == ["evaluation-evaluate"]
    provider = {
        edge["source_id"]
        for edge in edges
        if edge["kind"] == "publishes" and edge["target_id"] == "evaluation"
    }
    consumers = {
        edge["source_id"]
        for edge in edges
        if edge["kind"] == "calls" and edge["target_id"] in operations
    }
    types = {
        edge["target_id"]
        for edge in edges
        if edge["kind"] == "references" and edge["source_id"] in operations
    }
    assert provider == {"eval"}
    assert consumers == {"orchestration"}
    assert types == {"type-model", "type-reason", "type-outcome"}
    # A component id is not a declared entity: the Core resolves it against the contract.
    assert provider.isdisjoint(entities) and consumers.isdisjoint(entities)


@pytest.mark.skip(
    reason="fixtures/archkeel-target is still marker-5: the Contract owner migrates it to marker-6 (S1); the test then runs unchanged"
)
def test_entity_without_signature_publishes_no_signature(
    tmp_path: Path, release_core: Path
) -> None:
    root = _copy(tmp_path)
    path = root / ".archkeel.json"
    node = json.loads(path.read_text())
    operation = next(
        entity
        for entity in node["declarations"]["uml"]["entities"]
        if entity["id"] == "evaluation-evaluate"
    )
    del operation["signature"]
    path.write_text(json.dumps(node))
    published = _by_id(_publish(tmp_path, release_core, root))["evaluation-evaluate"]
    assert "signature" not in published


@pytest.mark.parametrize("invalid", ["unknown_component", "requires_kind", "child_node"])
def test_core_refuses_a_binding_the_grammar_does_not_support(
    tmp_path: Path, release_core: Path, invalid: str
) -> None:
    root = _copy(tmp_path)
    path = root / ".archkeel.json"
    node = json.loads(path.read_text())
    uml = node["declarations"]["uml"]
    if invalid == "unknown_component":
        uml["relationships"][0]["source_id"] = "no-such-component"
    elif invalid == "requires_kind":
        uml["relationships"][0].update(kind="requires", target_id="orchestration")
    else:
        child = root / "core/eval/.archkeel.json"
        document = json.loads(child.read_text())
        document["declarations"] = {"uml": node["declarations"].pop("uml")}
        child.write_text(json.dumps(document))
    path.write_text(json.dumps(node))
    with pytest.raises(core_target.TargetRefused) as refused:
        core_target.read_contract(root, release_core)
    assert refused.value.issues[0]["kind"] == core_target.IssueKind.INVALID_NODE
