# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Compile a Core JSON schema once into a fast boolean validator.

On a valid frame this avoids re-checking static schema keywords, re-resolving `$ref`, and
formatting error paths for every node; any `False` result falls back to `core_schema._problem`
so the raised `CoreError` message and failing path stay identical.
"""

from __future__ import annotations

import json
import re
from collections.abc import Callable, Mapping
from typing import Final

# Keywords that describe and never constrain.
NOTES: Final = frozenset({"$schema", "title", "description", "format", "$defs", "x-tag"})
CHECKS: Final = frozenset(
    {
        "$ref",
        "type",
        "properties",
        "required",
        "additionalProperties",
        "items",
        "prefixItems",
        "minItems",
        "maxItems",
        "uniqueItems",
        "minimum",
        "maximum",
        "enum",
        "const",
        "pattern",
        "anyOf",
        "oneOf",
    }
)

_CheckFn = Callable[[object], bool]
_COMPILED: dict[int, tuple[Mapping[str, object], dict[str, _CheckFn], _CheckFn]] = {}


def kind(value: object) -> str:
    """The JSON Schema type name of one decoded Python value."""
    if value is None:
        return "null"
    if isinstance(value, bool):
        return "boolean"
    if isinstance(value, int):
        return "integer"
    if isinstance(value, float):
        return "number"
    if isinstance(value, str):
        return "string"
    if isinstance(value, list):
        return "array"
    return "object"


def _always_true(_value: object) -> bool:
    return True


def _always_false(_value: object) -> bool:
    return False


def _is_null(value: object) -> bool:
    return value is None


def _is_bool(value: object) -> bool:
    return type(value) is bool


def _is_int(value: object) -> bool:
    return type(value) is int or (isinstance(value, int) and not isinstance(value, bool))


def _is_num(value: object) -> bool:
    return type(value) in (int, float) or (
        isinstance(value, (int, float)) and not isinstance(value, bool)
    )


def _is_str(value: object) -> bool:
    return type(value) is str or isinstance(value, str)


def _is_arr(value: object) -> bool:
    return type(value) is list or isinstance(value, list)


def _is_obj(value: object) -> bool:
    return type(value) is dict or kind(value) == "object"


_TYPE_CHECKS: Final[dict[str, _CheckFn]] = {
    "null": _is_null,
    "boolean": _is_bool,
    "integer": _is_int,
    "number": _is_num,
    "string": _is_str,
    "array": _is_arr,
    "object": _is_obj,
}


def _compiled_state(root: Mapping[str, object]) -> tuple[dict[str, _CheckFn], _CheckFn]:
    cached = _COMPILED.get(id(root))
    if cached is not None and cached[0] is root:
        return cached[1], cached[2]
    defs: dict[str, _CheckFn] = {}
    root_fn = _compile_node(root, root, defs, set())
    _COMPILED[id(root)] = (root, defs, root_fn)
    return defs, root_fn


def compiled_root(root: Mapping[str, object]) -> _CheckFn:
    """Return a cached fast validator for `root`."""
    return _compiled_state(root)[1]


def compiled_entry(root: Mapping[str, object], def_name: str) -> _CheckFn:
    """Return a cached fast validator for `#/$defs/{def_name}` inside `root`."""
    defs, _ = _compiled_state(root)
    return defs.get(def_name) or _compile_ref(f"#/$defs/{def_name}", root, defs, set())


def _compile_ref(
    ref: object, root: Mapping[str, object], defs: dict[str, _CheckFn], active: set[str]
) -> _CheckFn:
    if not isinstance(ref, str) or not ref.startswith("#/$defs/"):
        return _always_false
    found = root.get("$defs")
    name = ref.removeprefix("#/$defs/")
    if not isinstance(found, dict) or name not in found:
        return _always_false
    if name in defs:
        return defs[name]
    if name in active:

        def recursive(value: object) -> bool:
            return defs[name](value)

        return recursive
    active.add(name)
    compiled = _compile_node(found[name], root, defs, active)
    active.discard(name)
    defs[name] = compiled
    return compiled


def _compile_type(rule: object) -> _CheckFn:
    if isinstance(rule, str):
        return _TYPE_CHECKS.get(rule, _always_false)
    if not isinstance(rule, list):
        return _always_false
    if len(rule) == 2 and "null" in rule:
        other = rule[1] if rule[0] == "null" else rule[0]
        other_fn = (
            _TYPE_CHECKS.get(other, _always_false) if isinstance(other, str) else _always_false
        )

        def nullable(value: object) -> bool:
            return value is None or other_fn(value)

        return nullable
    preds = tuple(
        _TYPE_CHECKS.get(item, _always_false) if isinstance(item, str) else _always_false
        for item in rule
    )

    def any_type(value: object) -> bool:
        return any(pred(value) for pred in preds)

    return any_type


def _compile_one_of(branches: tuple[_CheckFn, ...]) -> _CheckFn:
    def check(value: object) -> bool:
        matched = False
        for branch in branches:
            if branch(value):
                if matched:
                    return False
                matched = True
        return matched

    return check


def _compile_object(
    schema: Mapping[str, object],
    root: Mapping[str, object],
    defs: dict[str, _CheckFn],
    active: set[str],
    *,
    require_dict: bool,
) -> _CheckFn | None:
    if not any(key in schema for key in ("properties", "required", "additionalProperties")):
        return _is_obj if require_dict else None
    raw_props, raw_req = schema.get("properties", {}), schema.get("required", [])
    if not isinstance(raw_props, dict) or not isinstance(raw_req, list):
        return _always_false
    req = tuple(raw_req)
    props = {name: _compile_node(sub, root, defs, active) for name, sub in raw_props.items()}
    raw_extra = schema.get("additionalProperties", True)
    extra_fn = None if isinstance(raw_extra, bool) else _compile_node(raw_extra, root, defs, active)
    forbid_extra = raw_extra is False
    if not req and not props and extra_fn is None and not forbid_extra:
        return _is_obj if require_dict else None
    props_get = props.get

    def check(value: object) -> bool:
        if type(value) is not dict and not isinstance(value, dict):
            return not require_dict
        for name in req:
            if name not in value:
                return False
        if not props and extra_fn is not None:
            return all(map(extra_fn, value.values()))
        for name, item in value.items():
            fn = props_get(name)
            if fn is not None:
                if not fn(item):
                    return False
            elif forbid_extra or (extra_fn is not None and not extra_fn(item)):
                return False
        return True

    return check


def _compile_array(
    schema: Mapping[str, object],
    root: Mapping[str, object],
    defs: dict[str, _CheckFn],
    active: set[str],
    *,
    require_list: bool,
) -> _CheckFn | None:
    array_keys = ("minItems", "maxItems", "uniqueItems", "prefixItems", "items")
    if not any(key in schema for key in array_keys):
        return _is_arr if require_list else None
    low, high = schema.get("minItems", 0), schema.get("maxItems")
    if not isinstance(low, int) or (high is not None and not isinstance(high, int)):
        return _always_false
    unique = schema.get("uniqueItems") is True
    raw_prefix = schema.get("prefixItems", [])
    if not isinstance(raw_prefix, list):
        return _always_false
    prefix = tuple(_compile_node(sub, root, defs, active) for sub in raw_prefix)
    raw_rest = schema.get("items", True)
    rest_fn = None if raw_rest is True else _compile_node(raw_rest, root, defs, active)
    if require_list and low == 0 and high is None and not unique and not prefix:
        if rest_fn is None:
            return _is_arr

        def typed_list(value: object) -> bool:
            if type(value) is not list and not isinstance(value, list):
                return False
            return all(map(rest_fn, value))

        return typed_list

    prefix_len = len(prefix)

    def check(value: object) -> bool:
        if not isinstance(value, list):
            return not require_list
        size = len(value)
        if size < low or (high is not None and size > high):
            return False
        if unique:
            if all(type(item) is str for item in value):
                if len(set(value)) != size:
                    return False
            elif len({json.dumps(item, sort_keys=True) for item in value}) != size:
                return False
        if prefix_len == 0:
            return rest_fn is None or all(map(rest_fn, value))
        for index, item in enumerate(value):
            fn = prefix[index] if index < prefix_len else rest_fn
            if fn is not None and not fn(item):
                return False
        return True

    return check


def _compile_scalars(schema: Mapping[str, object], checks: list[_CheckFn]) -> bool:
    raw_type = schema.get("type")
    fused_min = (
        raw_type == "integer"
        and "minimum" in schema
        and "maximum" not in schema
        and isinstance(schema["minimum"], int | float)
    )
    if fused_min:
        low_int = schema["minimum"]
        assert isinstance(low_int, int | float)

        def check_int_min(value: object) -> bool:
            return (
                type(value) is int or (isinstance(value, int) and not isinstance(value, bool))
            ) and value >= low_int

        checks.append(check_int_min)
    elif "type" in schema and raw_type not in ("object", "array"):
        checks.append(_compile_type(raw_type))
    if "const" in schema:
        rule = schema["const"]
        rule_kind = kind(rule)
        if type(rule) is str and isinstance(rule, str):

            def check_str_const(value: object) -> bool:
                return _is_str(value) and value == rule

            checks.append(check_str_const)
        else:

            def check_const(
                value: object, target: object = rule, expected: str = rule_kind
            ) -> bool:
                return value == target and kind(value) == expected

            checks.append(check_const)
    if "enum" in schema:
        rule = schema["enum"]
        if not isinstance(rule, list):
            return False
        if all(type(item) is str for item in rule):
            words = frozenset(rule)

            def check_str_enum(value: object, allowed: frozenset[str] = words) -> bool:
                return _is_str(value) and value in allowed

            checks.append(check_str_enum)
        else:
            pairs = tuple((item, kind(item)) for item in rule)

            def check_enum(value: object, allowed: tuple[tuple[object, str], ...] = pairs) -> bool:
                return any(value == item and kind(value) == expected for item, expected in allowed)

            checks.append(check_enum)
    if "minimum" in schema and not fused_min:
        low_num = schema["minimum"]
        if isinstance(low_num, int | float):

            def check_min(value: object) -> bool:
                if type(value) is int or type(value) is float:
                    return value >= low_num
                if isinstance(value, (int, float)) and not isinstance(value, bool):
                    return value >= low_num
                return True

            checks.append(check_min)
        else:
            checks.append(lambda v: not _is_num(v))
    if "maximum" in schema:
        high_num = schema["maximum"]
        if isinstance(high_num, int | float):

            def check_max(value: object) -> bool:
                if type(value) is int or type(value) is float:
                    return value <= high_num
                if isinstance(value, (int, float)) and not isinstance(value, bool):
                    return value <= high_num
                return True

            checks.append(check_max)
        else:
            checks.append(lambda v: not _is_num(v))
    if "pattern" in schema:
        rule = schema["pattern"]
        if not isinstance(rule, str):
            return False
        try:
            search = re.compile(rule).search
        except re.error:
            return False

        def check_pattern(
            value: object, matcher: Callable[[str], re.Match[str] | None] = search
        ) -> bool:
            if type(value) is str or isinstance(value, str):
                return matcher(value) is not None
            return True

        checks.append(check_pattern)
    return True


def _compile_node(
    schema: object, root: Mapping[str, object], defs: dict[str, _CheckFn], active: set[str]
) -> _CheckFn:
    if schema is True:
        return _always_true
    if not isinstance(schema, dict) or (schema.keys() - CHECKS - NOTES):
        return _always_false
    checks: list[_CheckFn] = []
    if "$ref" in schema:
        checks.append(_compile_ref(schema["$ref"], root, defs, active))
    if not _compile_scalars(schema, checks):
        return _always_false
    for key in ("anyOf", "oneOf"):
        if key in schema:
            rule = schema[key]
            if not isinstance(rule, list) or not rule:
                return _always_false
            branches = tuple(_compile_node(branch, root, defs, active) for branch in rule)
            if key == "anyOf":

                def check_any(value: object, forms: tuple[_CheckFn, ...] = branches) -> bool:
                    return any(branch(value) for branch in forms)

                checks.append(check_any)
            else:
                checks.append(_compile_one_of(branches))
    raw_type = schema.get("type")
    obj = _compile_object(schema, root, defs, active, require_dict=raw_type == "object")
    if obj is not None:
        checks.append(obj)
    arr = _compile_array(schema, root, defs, active, require_list=raw_type == "array")
    if arr is not None:
        checks.append(arr)
    if not checks:
        return _always_true
    if len(checks) == 1:
        return checks[0]
    compiled = tuple(checks)

    def check_all(value: object, steps: tuple[_CheckFn, ...] = compiled) -> bool:
        return all(step(value) for step in steps)

    return check_all
