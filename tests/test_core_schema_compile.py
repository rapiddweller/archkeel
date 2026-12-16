# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Oracle, differential, and fail-closed tests for the single-path Core JSON schema validator."""

from __future__ import annotations

import importlib.util
from typing import Any

import jsonschema
import pytest

from archkeel.cli import core_json, core_schema


def test_only_one_production_schema_validator_module_exists() -> None:
    assert importlib.util.find_spec("archkeel.cli.core_schema_compile") is None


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
            {"type": ["integer", "boolean", "null"]},
            [0, True, False, None],
            ["0", 1.5, []],
        ),
        (
            {"const": "exact"},
            ["exact"],
            ["other", 1, None],
        ),
        (
            {"const": 1},
            [1],
            [True, False, 2, "1"],
        ),
        (
            {"const": [1, {"k": False}]},
            [[1, {"k": False}]],
            [[True, {"k": False}], [1, {"k": 0}], [1]],
        ),
        (
            {"enum": ["a", "b"]},
            ["a", "b"],
            ["c", 1, None],
        ),
        (
            {"enum": [1, "x", None, False]},
            [1, "x", None, False],
            [True, 0, 2, "y"],
        ),
        (
            {"type": "string", "pattern": "^[a-z]+$"},
            ["abc"],
            ["ABC", "123", 1],
        ),
        (
            {"pattern": "^[a-z]+$"},
            ["abc", 123, None],
            ["ABC"],
        ),
        (
            {
                "type": "object",
                "required": ["a"],
                "properties": {"a": {"type": "string"}},
                "additionalProperties": False,
            },
            [{"a": "ok"}],
            [{}, {"a": 1}, {"a": "ok", "b": 2}, [], None],
        ),
        (
            {
                "type": "object",
                "properties": {"a": {"type": "string"}},
                "additionalProperties": {"type": "integer", "minimum": 0},
            },
            [{}, {"a": "ok", "n": 2}],
            [{"a": "ok", "n": -1}, {"a": "ok", "n": True}],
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
                "if": {"properties": {"operations": {"maxItems": 0}}},
                "then": {
                    "required": ["uses"],
                    "properties": {"uses": {"contains": {"minItems": 1}}},
                },
            },
            [{"operations": ["read"]}, {"operations": [], "uses": [[], ["id"]]}],
            [{"operations": []}, {"operations": [], "uses": []}, {"uses": [[], []]}],
        ),
        (
            {"type": "array", "uniqueItems": True},
            [[1, True], [{"a": 1}, {"a": True}]],
            [[1, 1.0], [{"a": 1, "b": 2}, {"b": 2, "a": 1}]],
        ),
        (
            {
                "type": "array",
                "prefixItems": [{"type": "string"}, {"type": "integer"}],
                "items": False,
            },
            [[], ["a"], ["a", 1]],
            [[1, 1], ["a", True], ["a", 1, "extra"]],
        ),
        (
            {"type": "array", "items": False},
            [[]],
            [["x"], [1]],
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
                "anyOf": [
                    {
                        "oneOf": [
                            {
                                "type": "object",
                                "required": ["a"],
                                "additionalProperties": False,
                                "properties": {"a": {"type": "string"}},
                            },
                            {
                                "type": "object",
                                "required": ["b"],
                                "additionalProperties": False,
                                "properties": {"b": {"type": "integer"}},
                            },
                        ]
                    },
                    {"type": "null"},
                ]
            },
            [{"a": "ok"}, {"b": 3}, None],
            [{"a": "ok", "b": 3}, {"a": 1}, {}],
        ),
        (
            {
                "$defs": {
                    "Leaf": {"type": "string"},
                    "Mid": {"$ref": "#/$defs/Leaf"},
                    "Node": {
                        "type": "object",
                        "required": ["name"],
                        "properties": {
                            "name": {"$ref": "#/$defs/Mid"},
                            "next": {"anyOf": [{"type": "null"}, {"$ref": "#/$defs/Node"}]},
                        },
                        "additionalProperties": False,
                    },
                },
                "$ref": "#/$defs/Node",
            },
            [{"name": "a", "next": {"name": "b", "next": None}}],
            [{"name": "a", "next": {"name": 1}}, {"name": "a", "extra": 1}],
        ),
        (
            {
                "$defs": {
                    "A": {
                        "type": "object",
                        "properties": {"b": {"$ref": "#/$defs/B"}},
                        "additionalProperties": False,
                    },
                    "B": {
                        "anyOf": [
                            {"type": "null"},
                            {
                                "type": "object",
                                "properties": {"a": {"$ref": "#/$defs/A"}},
                                "additionalProperties": False,
                            },
                        ]
                    },
                },
                "$ref": "#/$defs/A",
            },
            [{"b": None}, {"b": {"a": {"b": None}}}],
            [{"b": {"a": {"b": 1}}}],
        ),
        (True, [None, 1, "x", [], {}], []),
        (False, [], [None, 1, "x", [], {}]),
    ],
)
def test_single_validator_matches_jsonschema_oracle(
    schema: Any,
    valid: list[object],
    invalid: list[object],
) -> None:
    oracle = jsonschema.Draft202012Validator(schema)
    for item in valid:
        assert oracle.is_valid(item) is True, item
        assert (
            core_schema._problem(item, schema, schema if isinstance(schema, dict) else {}, "x")
            is None
        ), item
    for item in invalid:
        assert oracle.is_valid(item) is False, item
        problem = core_schema._problem(
            item, schema, schema if isinstance(schema, dict) else {}, "x"
        )
        assert problem is not None and problem.startswith("x"), (item, problem)


def test_python_non_json_values_and_nan_are_rejected() -> None:
    assert core_schema._problem((1, 2), {"type": "object"}, {}, "x") is not None
    assert core_schema._problem(float("nan"), {"type": "number", "minimum": 0}, {}, "x") is not None
    assert (
        core_schema._problem(float("nan"), {"type": "number", "maximum": 10}, {}, "x") is not None
    )


def test_diagnostics_report_nested_paths_and_causes() -> None:
    schema: dict[str, object] = {
        "type": "object",
        "required": ["rows"],
        "properties": {
            "rows": {
                "type": "array",
                "items": {
                    "type": "object",
                    "required": ["id"],
                    "properties": {"id": {"type": "integer", "minimum": 1}},
                    "additionalProperties": False,
                },
            }
        },
        "additionalProperties": False,
    }
    assert core_schema._problem({}, schema, schema, "frame") == "frame has no field rows"
    assert (
        core_schema._problem({"rows": [{"id": 1}, {"id": True}]}, schema, schema, "frame")
        == "frame.rows[1].id is not integer"
    )
    assert (
        core_schema._problem({"rows": [{"id": 1, "extra": 2}]}, schema, schema, "frame")
        == "frame.rows[0] has an unknown field extra"
    )


@pytest.mark.parametrize(
    ("bad_schema", "value"),
    [
        # Owner counter-example: `anyOf` with one valid branch and an unsupported keyword.
        ({"anyOf": [{"type": "string"}, {"type": "integer", "unsupportedKeyword": 1}]}, "ok"),
        # `anyOf` with one valid branch AND a bad `$ref` in another.
        ({"anyOf": [{"type": "string"}, {"$ref": "#/$defs/Missing"}]}, "ok"),
        # `oneOf` with one valid branch AND an unsupported keyword that would also match `"ok"`.
        ({"oneOf": [{"type": "string"}, {"type": "string", "minLength": 1}]}, "ok"),
        ({"oneOf": [{"type": "string"}, {"$ref": "#/$defs/Missing"}]}, "ok"),
        # Nested `anyOf` inside an object property where branch 0 matches `None`.
        (
            {
                "type": "object",
                "properties": {
                    "x": {"anyOf": [{"type": "null"}, {"type": "string", "minLength": 1}]}
                },
            },
            {"x": None},
        ),
        # Unvisited optional property with unsupported keyword or bad `$ref`.
        (
            {"type": "object", "properties": {"a": {"type": "string"}, "b": {"minLength": 1}}},
            {"a": "ok"},
        ),
        (
            {
                "type": "object",
                "properties": {"a": {"type": "string"}, "b": {"$ref": "#/$defs/Missing"}},
            },
            {"a": "ok"},
        ),
        # Empty array with unsupported keyword in `items`.
        ({"type": "array", "items": {"unknownKeyword": True}}, []),
        # Invalid `additionalProperties` even when no extra key is present.
        (
            {
                "type": "object",
                "properties": {"a": {"type": "string"}},
                "additionalProperties": 123,
            },
            {"a": "ok"},
        ),
        # External or non-string `$ref`, and unguarded recursive `$ref` cycles.
        ({"$ref": "https://example.com/frame.json"}, "ok"),
        ({"$ref": 42}, "ok"),
        ({"$defs": {"Loop": {"$ref": "#/$defs/Loop"}}, "$ref": "#/$defs/Loop"}, "ok"),
        (
            {
                "$defs": {"A": {"anyOf": [{"$ref": "#/$defs/B"}]}, "B": {"$ref": "#/$defs/A"}},
                "$ref": "#/$defs/A",
            },
            "ok",
        ),
        # Invalid schema bounds, booleans as ints, invalid types/patterns/choices/structures.
        ({"type": "integer", "minimum": True}, 1),
        ({"type": "integer", "maximum": False}, 0),
        ({"minimum": "0"}, "not-a-number"),
        ({"minimum": float("nan")}, 1),
        ({"type": "array", "minItems": True}, ["a"]),
        ({"type": "array", "maxItems": -1}, []),
        ({"type": "array", "uniqueItems": "yes"}, ["a", "a"]),
        ({"type": "int"}, 1),
        ({"type": []}, 1),
        ({"anyOf": [{"type": "integer"}, {"type": "string", "pattern": "["}]}, 42),
        ({"pattern": 123}, "ok"),
        ({"enum": "not-a-list"}, "a"),
        ({"anyOf": []}, "a"),
        ({"oneOf": []}, "a"),
        ({"properties": []}, {}),
        ({"required": [1]}, {}),
        ({"prefixItems": {}}, []),
        ({"anyOf": [{"type": "string"}, 123]}, "ok"),
    ],
)
def test_compile_time_fail_closed_refuses_all_bad_schemas(
    monkeypatch: pytest.MonkeyPatch,
    bad_schema: dict[str, object],
    value: object,
) -> None:
    monkeypatch.setattr(core_schema, "_schema", lambda _name, s=bad_schema: s)
    with pytest.raises(core_json.CoreError):
        core_schema.check_frame(value)
