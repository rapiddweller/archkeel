# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT

"""The published Facts 13 schema is a historical reference; Facts 15 holds each 13 shape (AD-3426).

The core writes and reads Facts 15 only. A Facts 13 record stays a valid Facts 15 record when the
newer schema adds no required key, drops no key and no word of a closed vocabulary.
"""

import json
from pathlib import Path

SCHEMAS = Path(__file__).parents[1] / "native" / "facts" / "schema"


def _defs(version: int) -> dict[str, dict]:
    text = (SCHEMAS / f"archkeel-facts-{version}.schema.json").read_text(encoding="utf-8")
    return json.loads(text)["$defs"]


def _words(node: object) -> set[str]:
    """The words of the closed vocabularies below `node` (`enum` and `const`)."""
    found: set[str] = set()
    if isinstance(node, dict):
        found.update(str(word) for word in node.get("enum", []))
        if "const" in node:
            found.add(str(node["const"]))
        for value in node.values():
            found |= _words(value)
    elif isinstance(node, list):
        for value in node:
            found |= _words(value)
    return found


def test_facts_15_holds_every_facts_13_shape() -> None:
    old, new = _defs(13), _defs(15)
    assert set(old) <= set(new), sorted(set(old) - set(new))
    for name, shape in old.items():
        current = new[name]
        assert set(current.get("required", [])) <= set(shape.get("required", [])), name
        assert set(shape.get("properties", {})) <= set(current.get("properties", {})), name
        assert _words(shape) <= _words(current), name


def test_the_check_sees_a_key_that_becomes_required() -> None:
    old, new = _defs(13), _defs(15)
    name = next(n for n, shape in old.items() if shape.get("properties"))
    broken = {**new[name], "required": [*new[name].get("required", []), "invented"]}
    assert not set(broken["required"]) <= set(old[name].get("required", []))
