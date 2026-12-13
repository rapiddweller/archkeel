# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Choose the nodes and groups that one map scope shows."""

import sqlite3
from pathlib import PurePosixPath

from .explorer_hierarchy import (
    _groups,
    _module_hierarchy,
    _scope_id,
)
from .explorer_layers import _layer_cards, _scope_order
from .explorer_map_nodes import (
    _display_group,
    _map_node,
    _MapLayout,
    _MapNode,
    _MapView,
    _structural_kind,
    _StructuralKind,
)


def _map_layout(
    db: sqlite3.Connection, parent: str, view: _MapView, orders: dict[str, list[str]]
) -> tuple[_MapLayout, list[tuple[str, str]]]:
    scope = db.execute("SELECT kind FROM element WHERE id=?", (parent,)).fetchone()
    scope_kind = _structural_kind(scope[0]) if scope is not None else None
    has_parts = db.execute(
        "SELECT 1 FROM element WHERE parent='system' AND kind='part' LIMIT 1"
    ).fetchone()
    layer_scope = view in {_MapView.HIERARCHY, _MapView.CONTENTS} and parent.startswith(
        ('["layer","part:', '["layer","system",')
    )
    if not layer_scope and (
        view in {_MapView.HIERARCHY, _MapView.CONTENTS}
        and parent.startswith("[")
        or view is _MapView.HIERARCHY
        and not has_parts
        and (scope is None or scope_kind is _StructuralKind.COMPONENT)
        or view is _MapView.CONTENTS
        and scope is not None
        and scope_kind is _StructuralKind.COMPONENT
        and _dense_multi_package_component(db, parent)
    ):
        return _module_hierarchy(db, parent, view=view)
    if parent != "system" and scope is None and not layer_scope:
        raise ValueError("unknown map parent")
    module_total, overview = None, False
    params: tuple[object, ...] = (parent,)
    if view is _MapView.MODULES and (scope is None or scope_kind is _StructuralKind.COMPONENT):
        base = (
            "WITH RECURSIVE scope(id) AS (SELECT ? UNION SELECT element.id FROM element "
            "JOIN scope ON element.parent=scope.id WHERE element.kind='component') "
            "SELECT id,body FROM element WHERE kind='module' AND parent IN (SELECT id FROM scope)"
        )
        module_total = db.execute("SELECT count(*) FROM (" + base + ")", params).fetchone()[0]
        if (parent == "system" or module_total > 36) and db.execute(
            "SELECT 1 FROM element WHERE parent=? AND kind='component' LIMIT 1", params
        ).fetchone():
            base = "SELECT id,body FROM element WHERE parent=? AND kind IN ('component','module')"
            overview = True
    elif layer_scope:
        _, owner, layer = _scope_id(db, parent)
        base = (
            "SELECT id,body FROM element WHERE parent=? AND kind='component' "
            "AND json_extract(body,'$.layer')=?"
        )
        params = (owner, layer)
    else:
        if parent == "system":
            # Progressive disclosure: when architecture parts or components exist at system scope,
            # show only top-level containers rather than leaking unassigned leaf modules.
            if has_parts:
                base = "SELECT id,body FROM element WHERE parent=? AND kind IN ('part','component')"
            elif db.execute(
                "SELECT 1 FROM element WHERE parent='system' AND kind='component' LIMIT 1"
            ).fetchone():
                base = "SELECT id,body FROM element WHERE parent=? AND kind='component'"
            else:
                base = "SELECT id,body FROM element WHERE parent=? AND kind='module'"
        elif scope is not None and scope_kind is _StructuralKind.PART:
            base = "SELECT id,body FROM element WHERE parent=? AND kind='component'"
        elif view is not _MapView.CONTENTS and (
            scope is None or scope_kind is _StructuralKind.COMPONENT
        ):
            base = "SELECT id,body FROM element WHERE parent=? AND kind='component'"
            if not db.execute(base + " LIMIT 1", params).fetchone():
                base = "SELECT id,body FROM element WHERE parent=? AND kind='module'"
        else:
            base = "SELECT id,body FROM element WHERE parent=?"
    items = [_map_node(row[1]) for row in db.execute(base + " ORDER BY id", params)]
    aliases: list[tuple[str, str]] = []
    if layer_scope:
        order = _scope_order(db, owner, orders)
        if not items and layer not in order:
            raise ValueError("unknown map parent")
        for item in items:
            # Keep architectural `parent`; record visual layer membership separately.
            item["layer_group"] = parent
            if layer in order:
                item["layer_rank"] = order.index(layer)
    elif view is _MapView.HIERARCHY and scope is not None and scope_kind is _StructuralKind.PART:
        items, aliases = _layer_cards(db, orders, parent, items)
    if view in {_MapView.COMPONENTS, _MapView.MODULES, _MapView.CONTENTS} and not layer_scope:
        groups = _groups(db, parent, items, orders)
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
    rows = db.execute(
        "SELECT json_extract(body,'$.path') FROM element WHERE parent=? AND kind='module'",
        (parent,),
    ).fetchall()
    if len(rows) <= 20:
        return False
    return len({PurePosixPath(r[0]).parent for r in rows if isinstance(r[0], str)}) >= 2


def _visible(items: list[_MapNode], groups: list[_MapNode]) -> list[str]:
    return [item["id"] for item in [*items, *groups] if not _display_group(item)]


def _focus_projection(
    layout: _MapLayout, aliases: list[tuple[str, str]], focus: str
) -> tuple[list[str], list[tuple[str, str]]]:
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
