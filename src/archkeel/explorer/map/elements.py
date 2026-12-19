# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Signature definition link helper for snapshot map elements."""

import sqlite3
from collections.abc import Iterable, Iterator, Mapping
from json import dumps

from ..records.locations import Row
from ..records.rows import record_key, row_iter

LINE_LIMIT = 500


def _defined_bindings(shape: object) -> Iterator[tuple[str, Row]]:
    if not isinstance(shape, dict):
        return
    binding = shape.get("binding")
    if isinstance(binding, dict):
        match binding:
            case {"binding": "defined", "definition_id": str(definition)}:
                yield definition, binding
    for field in ("head", "inner"):
        yield from _defined_bindings(shape.get(field))
    for field in ("args", "arms"):
        children = shape.get(field)
        if isinstance(children, list):
            for child in children:
                yield from _defined_bindings(child)


def add_signature_links(db: sqlite3.Connection, items: Iterable[Mapping[str, object]]) -> None:
    """Add source links to published signatures."""
    bindings: dict[str, list[Row]] = {}
    for item in items:
        shapes = [item.get("returns_shape")]
        shapes.extend(row.get("shape") for row in row_iter(item.get("parameters")))
        for shape in shapes:
            for fact, binding in _defined_bindings(shape):
                key = record_key("definition", fact, item.get("part"))
                bindings.setdefault(key, []).append(binding)
    if not bindings:
        return
    for (key,) in db.execute(
        "SELECT id FROM element WHERE id IN (SELECT value FROM json_each(?))",
        (dumps(list(bindings)),),
    ):
        for binding in bindings[key]:
            binding["definition_element"] = key
