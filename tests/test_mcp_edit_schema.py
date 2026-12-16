# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Compare the agent's edit examples with the actual Writer and both discovery surfaces."""

import hashlib
import json
from pathlib import Path

from jsonschema import Draft202012Validator

from archkeel.exchange.core_contract import INITIAL_REVISION, Cause, run_edit
from archkeel.exchange.core_edit_schema import contract_edit_schema, edit_input_schema


def test_each_discoverable_edit_works_with_the_writer(tmp_path: Path, release_core: Path) -> None:
    core = {"component": "core"}
    api = {"component": "api"}
    service = {**api, "interface": "store"}
    grant = {**api, "through": ["store.load"], "rationale": "Read."}
    rule = {
        "id": "NO-CYCLES",
        "kind": "no_component_cycles",
        "rationale": "Stay acyclic.",
        "decided_by": "agent",
        "provenance": ["AD-1"],
    }
    sites = [
        {
            "path": "src/api.py",
            "caller": "app.api",
            "witness": {
                "python_writer": {"anchor": "a" * 64, "statement": "self.x = x", "modules": []}
            },
        }
    ]
    encoded = json.dumps([sites, []], sort_keys=True, separators=(",", ":")).encode()
    edits = [
        {"op": "init_contract", "id": "app", "responsibilities": ["Run."]},
        {"op": "add_component", "id": "api", "directory": "api", "responsibilities": ["Read."]},
        {"op": "add_component", "id": "core", "directory": "core", "responsibilities": ["Run."]},
        {"op": "add_responsibility", **core, "text": "Test."},
        {"op": "remove_responsibility", **core, "text": "Test."},
        {"op": "add_forbidden_responsibility", **core, "text": "Test."},
        {"op": "remove_forbidden_responsibility", **core, "text": "Test."},
        {
            "op": "add_interface",
            **api,
            "id": "store",
            "operation": {"name": "load", "binding": "db:load"},
        },
        {"op": "add_operation", **service, "operation": {"name": "save"}},
        {"op": "set_operation", **service, "operation": {"name": "save", "binding": "db:save"}},
        {"op": "remove_operation", **service, "name": "save"},
        {"op": "add_type", **api, "data_type": {"kind": "opaque", "name": "Item"}},
        {
            "op": "set_type",
            **api,
            "data_type": {"kind": "alias", "name": "Item", "binding": "db:Item"},
        },
        {"op": "set_interface_members", **service, "uses": []},
        {"op": "remove_type", **api, "name": "Item"},
        {"op": "add_grant", **core, "grant": grant},
        {"op": "set_grant", **core, "grant": {**grant, "rationale": "Load."}},
        {"op": "remove_grant", **core, "provider": "api"},
        {"op": "remove_interface", **api, "id": "store"},
        {"op": "set_lifecycle", **core, "lifecycle": "planned"},
        {"op": "set_lifecycle", **core, "lifecycle": None},
        {"op": "set_layer", **core, "layer": "business"},
        {"op": "set_layer", **core, "layer": None},
        {"op": "set_layout", "positions": [{"id": "core", "x": 1.0, "y": 2.0}]},
        {
            "op": "add_window_class",
            "id": "WRITES",
            "premise_id": "P",
            "rationale": "Review these writes.",
            "site": {
                "component": "api",
                "cause": "own_state_not_proven",
                "sites": sites,
                "excluded": [],
                "set_digest": hashlib.sha256(encoded).hexdigest(),
            },
        },
        {"op": "add_rule", "rule": rule},
        {
            "op": "set_rule",
            "rule": {**rule, "effect": "warn", "rationale": "Keep dependencies acyclic."},
        },
        {"op": "remove_rule", "id": "NO-CYCLES"},
    ]
    (tmp_path / "AD-1").write_text("Decision.", encoding="utf-8")
    overview = edit_input_schema()
    assert {row["properties"]["op"]["const"] for row in overview["oneOf"]} == {
        edit["op"] for edit in edits
    }
    revision = INITIAL_REVISION
    for edit in edits:
        Draft202012Validator(overview).validate(edit)
        schema = contract_edit_schema(edit["op"])
        Draft202012Validator.check_schema(schema)
        validator = Draft202012Validator(schema)
        validator.validate(edit)
        assert not validator.is_valid({**edit, "unrecognized": True})
        result = run_edit(tmp_path, release_core, revision, edit)
        assert result.applied, (edit, result)
        if edit["op"] == "set_rule":
            assert json.loads((tmp_path / ".archkeel.json").read_text())["rules"] == [edit["rule"]]
            assert not validator.is_valid({**edit, "rule": {**rule, "effect": "measure"}})
        revision = result.revision


def test_nested_edits_expose_the_generated_field_constraints() -> None:
    for op, payload in (
        ("add_operation", {"interface": "data", "operation": {"name": "read", "binding": "db"}}),
        ("add_grant", {"grant": {"component": "db", "rationale": "Read.", "through": ["store."]}}),
        ("set_lifecycle", {"lifecycle": "retired"}),
        ("set_interface_members", {"interface": "store", "uses": [{"type": "Item"}]}),
    ):
        schema = contract_edit_schema(op)
        assert not Draft202012Validator(schema).is_valid({"op": op, "component": "a", **payload})
    layout = Draft202012Validator(contract_edit_schema("set_layout"))
    assert not layout.is_valid({"op": "set_layout", "positions": [{"id": "ui", "x": "1", "y": 2}]})


def test_interface_members_edit_uses_the_generated_member_schema() -> None:
    schema = contract_edit_schema("set_interface_members")
    assert schema["properties"]["uses"] == {"type": "array", "items": {"$ref": "#/$defs/Use"}}
    validator = Draft202012Validator(schema)
    edit = {"op": "set_interface_members", "component": "api", "interface": "store"}
    assert not validator.is_valid(edit)
    validator.validate({**edit, "uses": []})
    validator.validate({**edit, "uses": [{"type": "Item", "members": ["key"]}]})
    validator.validate({**edit, "uses": [{"type": "Item", "projection": True}]})
    assert not validator.is_valid({**edit, "uses": [{"type": "Item", "projection": False}]})


def test_record_projection_schema_and_writer_round_trip(tmp_path: Path, release_core: Path) -> None:
    record = {"kind": "record", "name": "Item", "binding": "db:Item", "projection": []}
    use = {"type": "Item", "projection": True}
    edit = {"op": "add_type", "component": "app", "data_type": record}
    validator = Draft202012Validator(contract_edit_schema("add_type"))
    validator.validate(edit)
    for invalid in (
        {**record, "fields": [{"name": "id", "type": "text"}]},
        {**record, "lifecycle": "planned"},
        {**record, "kind": "opaque"},
        {**record, "projection": ["Id", "Id"]},
    ):
        assert not validator.is_valid({**edit, "data_type": invalid})
    revision = INITIAL_REVISION
    for request in (
        {"op": "init_contract", "id": "app", "responsibilities": ["Run."]},
        edit,
        {"op": "set_interface_members", "component": "app", "interface": "items", "uses": [use]},
    ):
        result = run_edit(tmp_path, release_core, revision, request)
        assert result.applied, (request, result)
        revision = result.revision
    document = json.loads((tmp_path / ".archkeel.json").read_bytes())
    assert document["types"] == [record]
    assert document["provides"] == [{"id": "items", "operations": [], "uses": [use]}]


def test_interface_members_edit_preserves_operations_and_refuses_invalid_changes(
    tmp_path: Path, release_core: Path
) -> None:
    operation = {"name": "load", "binding": "db:load"}
    uses = [{"type": "Item", "members": ["key"]}]
    edit = {"op": "set_interface_members", "component": "api"}
    revision = INITIAL_REVISION
    for request in (
        {"op": "init_contract", "id": "app", "responsibilities": ["Run."]},
        {"op": "add_component", "id": "api", "directory": "api", "responsibilities": ["Read."]},
        {
            "op": "add_type",
            "component": "api",
            "data_type": {
                "kind": "record",
                "name": "Item",
                "binding": "db:Item",
                "fields": [{"name": "key", "type": "text"}],
            },
        },
        {"op": "add_interface", "component": "api", "id": "store", "operation": operation},
        {**edit, "interface": "store", "uses": uses},
        {**edit, "interface": "identifiers", "uses": uses},
    ):
        result = run_edit(tmp_path, release_core, revision, request)
        assert result.applied, (request, result)
        revision = result.revision

    path = tmp_path / "api" / ".archkeel.json"
    before = path.read_bytes()
    assert json.loads(before)["provides"] == [
        {"id": "store", "operations": [operation], "uses": uses},
        {"id": "identifiers", "operations": [], "uses": uses},
    ]
    for request in (
        {**edit, "interface": "missing", "uses": []},
        {**edit, "interface": "identifiers", "uses": []},
        {**edit, "interface": "store", "uses": [{"type": "Item", "members": ["missing"]}]},
    ):
        result = run_edit(tmp_path, release_core, revision, request)
        assert not result.applied and result.cause == Cause.INVALID, (request, result)
        assert path.read_bytes() == before

    result = run_edit(tmp_path, release_core, revision, {**edit, "interface": "store", "uses": []})
    assert result.applied, result
    assert json.loads(path.read_bytes())["provides"] == [
        {"id": "store", "operations": [operation]},
        {"id": "identifiers", "operations": [], "uses": uses},
    ]
