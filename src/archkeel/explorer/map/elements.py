# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Signature definition links and component module counts for snapshot map elements."""

import sqlite3
from collections.abc import Iterable, Iterator, Mapping
from json import dumps

from ..records.locations import Row
from ..records.rows import record_key, row_iter
from .nodes import MapNode, StructuralKind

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


def count_component_modules(db: sqlite3.Connection, items: list[MapNode]) -> None:
    """Populate recursive subtree, direct module, and direct child component counts.

    Each module and child component row is counted once per owner via SQL `UNION` or
    direct parent grouping. Components inside unscanned parts stay `None` for source
    module counts so unknown coverage is never reported as zero.
    """
    needed = (
        "module_count",
        "direct_module_count",
        "direct_child_count",
    )
    owners = [
        item["id"]
        for item in items
        if item["kind"] is StructuralKind.COMPONENT and any(key not in item for key in needed)
    ]
    if not owners:
        return
    marks = ",".join("?" for _ in owners)
    subtree_counts = dict(
        db.execute(
            "WITH RECURSIVE children(owner,id,kind) AS ("
            f"SELECT id,id,kind FROM element WHERE id IN ({marks}) UNION "
            "SELECT children.owner,element.id,element.kind FROM children JOIN element "
            "ON element.parent=children.id WHERE children.kind='component') "
            "SELECT owner,count(*) FROM children WHERE kind='module' GROUP BY owner",
            owners,
        )
    )
    direct_modules = dict(
        db.execute(
            f"SELECT parent,count(*) FROM element WHERE kind='module' "
            f"AND parent IN ({marks}) GROUP BY parent",
            owners,
        )
    )
    direct_children = dict(
        db.execute(
            f"SELECT parent,count(*) FROM element WHERE kind='component' "
            f"AND parent IN ({marks}) GROUP BY parent",
            owners,
        )
    )
    # Only components in scanned parts have a measured 0 count; unscanned parts stay None.
    scanned_parts: set[str] = {
        str(row[0])
        for row in db.execute(
            "SELECT DISTINCT part FROM coverage_part WHERE part IS NOT NULL AND part!=''"
        )
    }
    scanned_parts.update(
        str(row[0])
        for row in db.execute(
            "SELECT DISTINCT part FROM element WHERE kind='module' AND part IS NOT NULL"
        )
    )
    owner_parts: dict[str, str] = {}
    if scanned_parts:
        for owner, part in db.execute(
            "WITH RECURSIVE ancestors(owner,id,parent,kind,part) AS ("
            f"SELECT id,id,parent,kind,part FROM element WHERE id IN ({marks}) "
            "UNION "
            "SELECT ancestors.owner,element.id,element.parent,element.kind,element.part "
            "FROM ancestors JOIN element ON element.id=ancestors.parent "
            "WHERE ancestors.kind!='part') "
            "SELECT owner,coalesce(part, CASE WHEN kind='part' THEN substr(id,6) END) "
            "FROM ancestors WHERE part IS NOT NULL OR kind='part'",
            owners,
        ):
            if isinstance(owner, str) and isinstance(part, str) and owner not in owner_parts:
                owner_parts[owner] = part
    owner_set = set(owners)
    for item in items:
        owner_id = item["id"]
        if item["kind"] is not StructuralKind.COMPONENT or owner_id not in owner_set:
            continue
        unscanned = bool(scanned_parts) and owner_parts.get(owner_id) not in scanned_parts
        if "module_count" not in item:
            if owner_id in subtree_counts:
                item["module_count"] = subtree_counts[owner_id]
            elif unscanned:
                item["module_count"] = None
            else:
                item["module_count"] = 0
        if "direct_module_count" not in item:
            if owner_id in direct_modules:
                item["direct_module_count"] = direct_modules[owner_id]
            elif unscanned:
                item["direct_module_count"] = None
            else:
                item["direct_module_count"] = 0
        if "direct_child_count" not in item:
            item["direct_child_count"] = direct_children.get(owner_id, 0)
