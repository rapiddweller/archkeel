# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Choose the nodes and groups that one map scope shows."""

import sqlite3
from pathlib import PurePosixPath

from .hierarchy import (
    hierarchy_groups,
    module_hierarchy,
    scope_id,
)
from .layers import layer_cards, scope_order
from .nodes import (
    MapLayout,
    MapNode,
    MapView,
    StructuralKind,
    display_group,
    map_node,
    structural_kind,
)
from .slim import SLIM_ELEMENT_COLS, element_bodies_json, is_slim


def map_layout(
    db: sqlite3.Connection, parent: str, view: MapView, orders: dict[str, list[str]]
) -> tuple[MapLayout, list[tuple[str, str]]]:
    """Read the layout for a map scope."""
    scope = db.execute("SELECT kind FROM element WHERE id=?", (parent,)).fetchone()
    scope_kind = structural_kind(scope[0]) if scope is not None else None
    has_parts = db.execute(
        "SELECT 1 FROM element WHERE parent='system' AND kind='part' LIMIT 1"
    ).fetchone()
    layer_scope = view in {MapView.HIERARCHY, MapView.CONTENTS} and parent.startswith(
        ('["layer","part:', '["layer","system",')
    )
    if not layer_scope and (
        view in {MapView.HIERARCHY, MapView.CONTENTS}
        and parent.startswith("[")
        or view is MapView.HIERARCHY
        and not has_parts
        and (scope is None or scope_kind is StructuralKind.COMPONENT)
        or view is MapView.CONTENTS
        and scope is not None
        and scope_kind is StructuralKind.COMPONENT
        and _dense_multi_package_component(db, parent)
    ):
        return module_hierarchy(db, parent, view=view)
    if parent != "system" and scope is None and not layer_scope:
        raise ValueError("unknown map parent")
    module_total, overview = None, False
    params: tuple[object, ...] = (parent,)
    slim = is_slim(db)
    layer_expr = "layer" if slim else "json_extract(body,'$.layer')"
    ecols = SLIM_ELEMENT_COLS if slim else "id,body"
    if view is MapView.MODULES and (scope is None or scope_kind is StructuralKind.COMPONENT):
        base = (
            "WITH RECURSIVE scope(id) AS (SELECT ? UNION SELECT element.id FROM element "
            "JOIN scope ON element.parent=scope.id WHERE element.kind='component') "
            f"SELECT {ecols} FROM element WHERE kind='module' AND parent IN (SELECT id FROM scope)"
        )
        module_total = db.execute("SELECT count(*) FROM (" + base + ")", params).fetchone()[0]
        if (parent == "system" or module_total > 36) and db.execute(
            "SELECT 1 FROM element WHERE parent=? AND kind='component' LIMIT 1", params
        ).fetchone():
            base = f"SELECT {ecols} FROM element WHERE parent=? AND kind IN ('component','module')"
            overview = True
    elif layer_scope:
        _, owner, layer = scope_id(db, parent)
        base = f"SELECT {ecols} FROM element WHERE parent=? AND kind='component' AND {layer_expr}=?"
        params = (owner, layer)
    else:
        if parent == "system":
            # Progressive disclosure: when architecture parts or components exist at system scope,
            # show only top-level containers rather than leaking unassigned leaf modules.
            if has_parts:
                base = (
                    f"SELECT {ecols} FROM element WHERE parent=? AND kind IN ('part','component')"
                )
            elif db.execute(
                "SELECT 1 FROM element WHERE parent='system' AND kind='component' LIMIT 1"
            ).fetchone():
                base = f"SELECT {ecols} FROM element WHERE parent=? AND kind='component'"
            else:
                base = f"SELECT {ecols} FROM element WHERE parent=? AND kind='module'"
        elif scope is not None and scope_kind is StructuralKind.PART:
            base = f"SELECT {ecols} FROM element WHERE parent=? AND kind='component'"
        elif view is not MapView.CONTENTS and (
            scope is None or scope_kind is StructuralKind.COMPONENT
        ):
            base = f"SELECT {ecols} FROM element WHERE parent=? AND kind='component'"
            if not db.execute(base + " LIMIT 1", params).fetchone():
                base = f"SELECT {ecols} FROM element WHERE parent=? AND kind='module'"
        else:
            base = f"SELECT {ecols} FROM element WHERE parent=?"
    raw_items = db.execute(base + " ORDER BY id", params).fetchall()
    items = (
        [map_node(b) for b in element_bodies_json(db, raw_items)]
        if slim
        else [map_node(row[1]) for row in raw_items]
    )
    aliases: list[tuple[str, str]] = []
    if layer_scope:
        order = scope_order(db, owner, orders)
        if not items and layer not in order:
            raise ValueError("unknown map parent")
        for item in items:
            # Keep architectural `parent`; record visual layer membership separately.
            item["layer_group"] = parent
            if layer in order:
                item["layer_rank"] = order.index(layer)
    elif view is MapView.HIERARCHY and scope is not None and scope_kind is StructuralKind.PART:
        items, aliases = layer_cards(db, orders, parent, items)
    if view in {MapView.COMPONENTS, MapView.MODULES, MapView.CONTENTS} and not layer_scope:
        groups = hierarchy_groups(db, parent, items, orders)
    else:
        groups = []
    return {
        "parent": parent,
        "view": view,
        "module_overview": overview,
        "module_total": module_total,
        "items": items,
        "groups": groups,
        "total": len(items),
    }, aliases


def _dense_multi_package_component(db: sqlite3.Connection, parent: str) -> bool:
    if db.execute(
        "SELECT 1 FROM element WHERE parent=? AND kind='component' LIMIT 1", (parent,)
    ).fetchone():
        return False
    path_expr = "path" if is_slim(db) else "json_extract(body,'$.path')"
    rows = db.execute(
        f"SELECT {path_expr} FROM element WHERE parent=? AND kind='module'",
        (parent,),
    ).fetchall()
    if len(rows) <= 20:
        return False
    return len({PurePosixPath(r[0]).parent for r in rows if isinstance(r[0], str)}) >= 2


def _visible(items: list[MapNode], groups: list[MapNode]) -> list[str]:
    return [item["id"] for item in [*items, *groups] if not display_group(item)]


def focus_projection(
    layout: MapLayout, aliases: list[tuple[str, str]], focus: str
) -> tuple[list[str], list[tuple[str, str]]]:
    """Select the visible nodes and aliases for a focus."""
    items, groups = layout["items"], layout["groups"]
    visible = _visible(items, groups)
    if not focus:
        return visible, aliases
    if not any(group["id"] == focus for group in groups):
        raise ValueError("unknown map focus")
    by_parent: dict[str, list[str]] = {}
    for item in [*items, *groups]:
        by_parent.setdefault(item.get("layer_group", item["parent"]), []).append(item["id"])
    pending = [focus]
    inside: set[str] = set()
    while pending:
        key = pending.pop()
        if key not in inside:
            inside.add(key)
            pending.extend(by_parent.get(key, []))
    seeds = [(focus, item) for item in visible if item in inside]
    for group, member in aliases:
        seeds.append((focus if group in inside else group, member))
    return [item for item in visible if item not in inside], seeds
