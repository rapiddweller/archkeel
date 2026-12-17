# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Describe Writer requests for clients. Only Core accepts or refuses an edit."""

from __future__ import annotations

import json
from dataclasses import dataclass
from functools import cache
from typing import Final

from .core_json import as_object, as_text_list
from .core_schema import contract_definitions

_Schema = dict[str, object]


@dataclass(frozen=True)
class _Field:
    key: str
    definition: str
    array: bool = False
    nullable: bool = False


_INIT = "init_contract"
_SET_INTERFACE_MEMBERS = "set_interface_members"
_COMPONENT = _Field("component", "Slug")
_ID = _Field("id", "Slug")
_INTERFACE = _Field("interface", "Slug")
_NAME = _Field("name", "Name")
_RESPONSIBILITIES = _Field("responsibilities", "Text", array=True)
_TEXT = _Field("text", "Text")
_OPERATION = _Field("operation", "Operation")
_TYPE = _Field("data_type", "DataType")
_GRANT = _Field("grant", "Grant")
_RULE = _Field("rule", "Rule")

# The tagged requests of writer_edit.rs. Payloads use the generated marker-6 definitions.
EDIT_FIELDS: Final[dict[str, tuple[_Field, ...]]] = {
    _INIT: (_ID, _RESPONSIBILITIES),
    "add_component": (_Field("directory", "SafePath"), _ID, _RESPONSIBILITIES),
    "add_responsibility": (_COMPONENT, _TEXT),
    "remove_responsibility": (_COMPONENT, _TEXT),
    "add_forbidden_responsibility": (_COMPONENT, _TEXT),
    "remove_forbidden_responsibility": (_COMPONENT, _TEXT),
    "add_interface": (_COMPONENT, _ID, _OPERATION),
    _SET_INTERFACE_MEMBERS: (_COMPONENT, _INTERFACE, _Field("uses", "Use", array=True)),
    "remove_interface": (_COMPONENT, _ID),
    "add_operation": (_COMPONENT, _INTERFACE, _OPERATION),
    "set_operation": (_COMPONENT, _INTERFACE, _OPERATION),
    "remove_operation": (_COMPONENT, _INTERFACE, _NAME),
    "add_type": (_COMPONENT, _TYPE),
    "set_type": (_COMPONENT, _TYPE),
    "remove_type": (_COMPONENT, _NAME),
    "add_grant": (_COMPONENT, _GRANT),
    "set_grant": (_COMPONENT, _GRANT),
    "remove_grant": (_COMPONENT, _Field("provider", "Slug")),
    "add_window_class": (
        _Field("id", "NodeDocumentItemId"),
        _Field("premise_id", "NodeDocumentItemId"),
        _Field("rationale", "Text"),
        _Field("site", "NodeDocumentWindowClass"),
    ),
    "add_rule": (_RULE,),
    "set_rule": (_RULE,),
    "remove_rule": (_Field("id", "NodeDocumentItemId"),),
    "set_layer": (_COMPONENT, _Field("layer", "Text", nullable=True)),
    "set_lifecycle": (_COMPONENT, _Field("lifecycle", "Lifecycle", nullable=True)),
    "set_layout": (_Field("positions", "Position", array=True),),
}


@cache
def _definitions() -> dict[str, _Schema]:
    definitions = contract_definitions()
    properties = as_object(definitions["RootNode"]["properties"], "RootNode.properties")
    rules = as_object(properties["rules"], "RootNode.rules")
    return {**definitions, "Rule": as_object(rules["items"], "RootNode.rules.items")}


def _required(definition: _Schema) -> tuple[str, ...]:
    variants = definition.get("oneOf")
    if isinstance(variants, list):
        # A compact hint can require only the fields common to every variant.
        sets = [_required(as_object(v, "oneOf")) for v in variants]
        return tuple(key for key in sets[0] if all(key in fields for fields in sets))
    return as_text_list(definition.get("required", []), "required")


def _field_label(field: _Field) -> str:
    definition = _definitions()[field.definition]
    required = _required(definition)
    if required:
        keys = list(required)
        properties = definition.get("properties")
        if isinstance(properties, dict):
            keys.extend(f"{key}?" for key in properties if key not in required)
        else:
            keys.append("...")
        value = "{" + ", ".join(keys) + "}"
    elif definition.get("enum"):
        value = " | ".join(json.dumps(item) for item in as_text_list(definition["enum"], field.key))
    elif not field.array and not field.nullable:
        return field.key
    else:
        value = "str"
    if field.array:
        value = f"[{value}, ...]"
    if field.nullable:
        value += " | null"
    return f"{field.key}: {value}"


def edit_operations(initial_revision: str) -> list[dict[str, str]]:
    """List complete request shapes for the CLI and the session summary."""
    operations = []
    for op, fields in EDIT_FIELDS.items():
        shape = "{op, " + ", ".join(_field_label(field) for field in fields) + "}"
        row = {"op": op, "shape": shape}
        if op == _INIT:
            row["note"] = f'(expected_revision: "{initial_revision}")'
        elif op == _SET_INTERFACE_MEMBERS:
            row["note"] = (
                "Replace the interface's uses and keep its operations. "
                "A nonempty uses list creates a missing interface with operations: []. "
                "An empty list clears uses on an existing interface if the contract stays valid."
            )
        operations.append(row)
    return operations


def _request(op: str, *, detailed: bool) -> _Schema:
    if op not in EDIT_FIELDS:
        raise ValueError("Unknown edit operation. See session_info().contract_edit_schema.")
    properties: _Schema = {"op": {"type": "string", "const": op}}
    required = ["op"]
    for field in EDIT_FIELDS[op]:
        definition = _definitions()[field.definition]
        if detailed:
            value: _Schema = {"$ref": f"#/$defs/{field.definition}"}
        elif required_keys := _required(definition):
            value = {"type": "object", "required": list(required_keys)}
        else:
            value = definition
        if field.array:
            value = {"type": "array", "items": value}
        if field.nullable:
            # Writer Option fields clear the value when omitted or null.
            value = {"anyOf": [value, {"type": "null"}]}
        else:
            required.append(field.key)
        properties[field.key] = value
    return {
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": False,
    }


def edit_input_schema() -> _Schema:
    """Describe the tagged envelope without sending recursive types with every tool list."""
    return {"type": "object", "oneOf": [_request(op, detailed=False) for op in EDIT_FIELDS]}


def contract_edit_schema(op: str) -> _Schema:
    """Read the JSON Schema of one edit, including nested fields. Core checks semantics."""
    request = _request(op, detailed=True)
    definitions = _definitions()
    used: dict[str, _Schema] = {}
    pending: list[object] = [request]
    while pending:
        item = pending.pop()
        if isinstance(item, list):
            pending.extend(item)
        elif isinstance(item, dict):
            pending.extend(item.values())
            ref = item.get("$ref")
            if isinstance(ref, str):
                name = ref.removeprefix("#/$defs/")
                if name not in used:
                    used[name] = definitions[name]
                    pending.append(used[name])
    return {"$schema": "https://json-schema.org/draft/2020-12/schema", **request, "$defs": used}


class EditInput:
    """Describe the wire schema without intercepting the Writer's structured refusals."""

    @classmethod
    def __get_pydantic_json_schema__(cls, _schema: object, _handler: object) -> _Schema:
        return edit_input_schema()


def identifier_formats() -> dict[str, str]:
    """Give each client its own schema fragment so it cannot change another reply."""
    return {
        "ItemBinding (`binding`)": "module.path:Symbol (example: app.orders:create_order)",
        "Grant selector (`through[]`)": (
            "interface or interface.operation (e.g. ownership or topology.cycle_path)"
        ),
    }
