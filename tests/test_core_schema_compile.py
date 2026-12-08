# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Equivalence and counter-example tests for the compiled Core JSON schema validator."""

from __future__ import annotations

import pytest

from archkeel.cli import core_json, core_schema
from archkeel.cli.core_schema_compile import compiled_root


@pytest.mark.parametrize(
    ("schema", "valid", "invalid"),
    [
        (
            {"type": "integer", "minimum": 0},
            [0, 42],
            [-1, True, False, 1.5, "0", None],
        ),
        (
            {"type": "number", "minimum": 1, "maximum": 5},
            [1, 3.5, 5],
            [0, 5.1, True, "3"],
        ),
        (
            {"type": ["string", "null"]},
            ["ok", None],
            [1, False, []],
        ),
        (
            {"const": "exact"},
            ["exact"],
            ["other", 1, None],
        ),
        (
            {"const": 1},
            [1],
            [True, 2, "1"],
        ),
        (
            {"enum": ["a", "b"]},
            ["a", "b"],
            ["c", 1, None],
        ),
        (
            {"enum": [1, "x"]},
            [1, "x"],
            [True, 2, "y"],
        ),
        (
            {"type": "string", "pattern": "^[a-z]+$"},
            ["abc"],
            ["ABC", "123", 1],
        ),
        (
            {
                "type": "object",
                "required": ["a"],
                "properties": {"a": {"type": "string"}},
                "additionalProperties": False,
            },
            [{"a": "ok"}],
            [{}, {"a": 1}, {"a": "ok", "b": 2}, []],
        ),
        (
            {
                "type": "array",
                "minItems": 1,
                "maxItems": 2,
                "uniqueItems": True,
                "items": {"type": "string"},
            },
            [["a"], ["a", "b"]],
            [[], ["a", "a"], ["a", "b", "c"], [1]],
        ),
        (
            {
                "type": "array",
                "prefixItems": [{"type": "string"}, {"type": "integer"}],
                "minItems": 2,
                "maxItems": 2,
            },
            [["a", 1]],
            [[1, 1], ["a", True], ["a", 1, "extra"]],
        ),
        (
            {"anyOf": [{"type": "string"}, {"type": "integer"}]},
            ["a", 1],
            [True, None, []],
        ),
        (
            {"oneOf": [{"type": "integer", "minimum": 0}, {"type": "integer", "maximum": 10}]},
            [-1, 11],
            [5, "x"],
        ),
        (
            {
                "$defs": {
                    "Node": {
                        "type": "object",
                        "required": ["name"],
                        "properties": {
                            "name": {"type": "string"},
                            "next": {"anyOf": [{"type": "null"}, {"$ref": "#/$defs/Node"}]},
                        },
                        "additionalProperties": False,
                    }
                },
                "$ref": "#/$defs/Node",
            },
            [{"name": "a", "next": {"name": "b", "next": None}}],
            [{"name": "a", "next": {"name": 1}}],
        ),
    ],
)
def test_compiled_validator_matches_problem_on_valid_and_counter_examples(
    schema: dict[str, object],
    valid: list[object],
    invalid: list[object],
) -> None:
    check = compiled_root(schema)
    for item in valid:
        assert check(item) is True, item
        assert core_schema._problem(item, schema, schema, "x") is None, item
    for item in invalid:
        assert check(item) is False, item
        assert core_schema._problem(item, schema, schema, "x") is not None, item


def test_compiled_validator_fails_closed_on_unknown_keyword_and_bad_ref(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    for bad in (
        {"type": "string", "unknownKeyword": True},
        {"$ref": "#/$defs/Missing"},
    ):
        monkeypatch.setattr(core_schema, "_schema", lambda _name, s=bad: s)
        with pytest.raises(core_json.CoreError):
            core_schema.check_frame("value")


def test_unique_fields_accepts_distinct_and_rejects_duplicates() -> None:
    assert core_json.unique_fields([("a", 1), ("b", 2)]) == {"a": 1, "b": 2}
    with pytest.raises(core_json.CoreError, match="repeats the key 'a'"):
        core_json.unique_fields([("a", 1), ("b", 2), ("a", 3)])
