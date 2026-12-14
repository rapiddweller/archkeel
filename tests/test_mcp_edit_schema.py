# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Compare the agent's edit examples with the actual Writer and both discovery surfaces."""

import hashlib
import json
from pathlib import Path

from jsonschema import Draft202012Validator

from archkeel.cli.core_contract import INITIAL_REVISION, run_edit
from archkeel.cli.core_edit_schema import contract_edit_schema, edit_input_schema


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
        {"op": "set_rule", "rule": {**rule, "rationale": "Keep dependencies acyclic."}},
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
        revision = result.revision


def test_nested_edits_expose_the_generated_field_constraints() -> None:
    for op, payload in (
        ("add_operation", {"interface": "data", "operation": {"name": "read", "binding": "db"}}),
        ("add_grant", {"grant": {"component": "db", "rationale": "Read.", "through": ["read"]}}),
        ("set_lifecycle", {"lifecycle": "retired"}),
    ):
        schema = contract_edit_schema(op)
        assert not Draft202012Validator(schema).is_valid({"op": op, "component": "a", **payload})
    layout = Draft202012Validator(contract_edit_schema("set_layout"))
    assert not layout.is_valid({"op": "set_layout", "positions": [{"id": "ui", "x": "1", "y": 2}]})
