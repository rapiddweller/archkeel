# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A Facts 13 shaped section is a valid Facts 15 section (AD-3429).

The published schema file of Facts 13 stays a historical reference. The sample below is a part of
a real Facts 13 reply of the Rust collector (a function with its written callable evidence, a call
that stays unresolved), taken from the frozen reply before it was deleted. The check validates the
INSTANCE against the schema of each version; it does not compare field names.
"""

import copy
import json
from pathlib import Path
from typing import Any

import jsonschema
import pytest

SCHEMAS = Path(__file__).parents[1] / "src" / "native" / "facts" / "schema"

SYMBOLS = {
    "name": "symbols",
    "records": [
        {
            "id": "RSDEF-07b6753bd46b9df9",
            "evidence_class": "FACT",
            "area": "source",
            "kind": "function",
            "title": "app.example.second declaration",
            "subjects": ["app.example.second"],
            "evidence_ids": ["EVD-a6d603d8587d790a"],
            "rule_ids": [],
            "fact_ids": [],
            "provenance": [],
            "data": {
                "decorators": [],
                "lexical_parent_id": None,
                "module": "app.example",
                "name": "second",
                "overload_signature": False,
                "package": "app.example",
                "parameters": [],
                "parameter_list_evidence_id": "RSSPAN-d4ed08de34237632",
                "parent": None,
                "qualified_name": "app.example.second",
                "returns": None,
                "signature_complete": True,
                "signature_evidence_id": "RSSPAN-8c8a65c8e46131bd",
                "source_binding_unique": True,
                "symbol_category": "function",
                "visibility_detail": {"basis": "language", "kind": "private", "spelling": "second"},
            },
        }
    ],
}
CALLS = {
    "name": "calls",
    "records": [
        {
            "id": "RSCALL-4775dce1573d28b9",
            "evidence_class": "FACT",
            "area": "source",
            "kind": "calls",
            "title": "Call to f",
            "subjects": ["app.example"],
            "evidence_ids": ["RSSPAN-e1f46b68806d3ffd", "RSSPAN-7a3bf03b646c3d50"],
            "rule_ids": [],
            "fact_ids": [],
            "provenance": [],
            "data": {
                "candidate_count": 0,
                "candidates_truncated": False,
                "expression": "f",
                "reason": "A lexical binding can hide the function",
                "source_definition_id": "RSDEF-905d47b97d9a7576",
                "source_file": "src/lib.rs",
                "source_module": "app.example",
                "source_scope": "app.example.run",
                "status": "unresolved",
                "targets": [],
            },
        }
    ],
}


def _validator(version: int) -> jsonschema.Draft202012Validator:
    schema = json.loads(
        (SCHEMAS / f"archkeel-facts-{version}.schema.json").read_text(encoding="utf-8")
    )
    return jsonschema.Draft202012Validator({"$ref": "#/$defs/Section", "$defs": schema["$defs"]})


@pytest.mark.parametrize("version", [13, 15])
@pytest.mark.parametrize("section", [SYMBOLS, CALLS], ids=["symbols", "calls"])
def test_a_facts_13_section_is_valid_under_both_schemas(version: int, section: dict) -> None:
    assert not list(_validator(version).iter_errors(section))


def _broken() -> list[tuple[str, dict[str, Any]]]:
    no_id = copy.deepcopy(SYMBOLS)
    del no_id["records"][0]["id"]
    wrong_kind = copy.deepcopy(SYMBOLS)
    wrong_kind["records"][0]["kind"] = "calls"
    unknown_key = copy.deepcopy(CALLS)
    unknown_key["records"][0]["surprise"] = 1
    wrong_type = copy.deepcopy(CALLS)
    wrong_type["records"][0]["data"]["targets"] = "none"
    return [
        ("a record without an id", no_id),
        ("a symbol record of the kind calls", wrong_kind),
        ("an unknown key on a record", unknown_key),
        ("a value of the wrong type", wrong_type),
    ]


@pytest.mark.parametrize("label,section", _broken(), ids=[label for label, _ in _broken()])
def test_a_broken_section_is_refused_by_the_facts_15_schema(label: str, section: dict) -> None:
    assert list(_validator(15).iter_errors(section)), label
