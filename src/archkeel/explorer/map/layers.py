# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Read declared layer orders and place layered components in layer groups."""

import json
import sqlite3

from .nodes import MapNode, StructuralKind


def layer_orders(db: sqlite3.Connection) -> dict[str, list[str]]:
    """Read the declared layer orders of the artifact, one order for each scope that owns one.

    A Target stores its orders in `declared_layers`; they belong to its one root component.
    A Verification stores them in the frame topology, for a part or for the system.
    A scope with two different orders has none: Studio never invents a rank.
    """
    has_meta = (
        db.execute(
            "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='snapshot_meta'"
        ).fetchone()
        is not None
    )
    if has_meta:
        artifact_row = db.execute(
            "SELECT artifact_kind FROM snapshot_meta WHERE complete=1"
        ).fetchone()
        if artifact_row is not None and artifact_row[0] == "target":
            roots = db.execute(
                "SELECT id FROM element WHERE kind='component' AND parent='system'"
            ).fetchall()
            if len(roots) != 1:
                return {}
            rows = db.execute(
                "SELECT ?, declared_layers.seq, layer.value FROM declared_layers, "
                "json_each(declared_layers.layers_json) AS layer "
                "ORDER BY declared_layers.seq, layer.key",
                (roots[0][0],),
            )
        else:
            rows = db.execute(
                "SELECT coalesce('part:' || declared_layers.part, 'system'), "
                "declared_layers.seq, layer.value FROM declared_layers, "
                "json_each(declared_layers.layers_json) AS layer "
                "ORDER BY declared_layers.seq, layer.key"
            )
    elif db.execute(
        "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='declared_layers'"
    ).fetchone():
        roots = db.execute(
            "SELECT id FROM element WHERE kind='component' AND parent='system'"
        ).fetchall()
        if len(roots) != 1:
            return {}
        rows = db.execute(
            "SELECT ?, declared_layers.rowid, layer.value FROM declared_layers, "
            "json_each(declared_layers.body,'$.layers') AS layer "
            "ORDER BY declared_layers.rowid, layer.key",
            (roots[0][0],),
        )
    elif db.execute("SELECT 1 FROM sqlite_schema WHERE name='frame'").fetchone():
        rows = db.execute(
            "SELECT coalesce('part:' || json_extract(policy.value,'$.part'), 'system'), "
            "policy.key, layer.value FROM frame, "
            "json_each(document,'$.topology.layers') AS policy, "
            "json_each(policy.value,'$.layers') AS layer ORDER BY policy.key, layer.key"
        )
    else:
        return {}
    orders: dict[str, dict[int, list[str]]] = {}
    for scope, rule, layer in rows:
        if not isinstance(scope, str) or not isinstance(rule, int) or not isinstance(layer, str):
            raise ValueError("invalid declared layer order")
        # A frame names an owner by part id; without part elements the owner is that component.
        for owner in {scope, scope.replace("part:", "component:", 1)}:
            orders.setdefault(owner, {}).setdefault(rule, []).append(layer)
    return {
        scope: (
            next(iter(rules.values()))
            if len({tuple(order) for order in rules.values()}) == 1
            else []
        )
        for scope, rules in orders.items()
    }


def scope_order(db: sqlite3.Connection, owner: str, orders: dict[str, list[str]]) -> list[str]:
    """The order of the nearest scope that declares layers; none when no scope above does."""
    seen: set[str] = set()
    while owner not in seen:
        seen.add(owner)
        if owner in orders:
            return orders[owner]
        row = db.execute("SELECT parent FROM element WHERE id=?", (owner,)).fetchone()
        if row is None or not isinstance(row[0], str):
            break
        owner = row[0]
    return orders.get("system", [])


def _layer_node(owner: str, name: str, rank: int | None = None) -> MapNode:
    node: MapNode = {
        "id": json.dumps([StructuralKind.LAYER, owner, name], separators=(",", ":")),
        "kind": StructuralKind.LAYER,
        "name": name,
        "parent": owner,
    }
    if rank is not None:
        node["layer_rank"] = rank
    return node


def layer_of(
    db: sqlite3.Connection, orders: dict[str, list[str]], owner: str, item: MapNode
) -> MapNode | None:
    """The layer group of a component under its owner. It has a rank only from a declared order."""
    name = item.get("layer")
    if item["kind"] is not StructuralKind.COMPONENT or not isinstance(name, str) or not name:
        return None
    order = scope_order(db, owner, orders)
    return _layer_node(owner, name, order.index(name) if name in order else None)


def _declared_layers(orders: dict[str, list[str]], scope: str) -> dict[str, MapNode]:
    """Each layer that the scope itself declares, in rank order, even when no component uses it."""
    nodes = (_layer_node(scope, name, rank) for rank, name in enumerate(orders.get(scope, [])))
    return {node["id"]: node for node in nodes}


def layer_cards(
    db: sqlite3.Connection, orders: dict[str, list[str]], part: str, components: list[MapNode]
) -> tuple[list[MapNode], list[tuple[str, str]]]:
    """Build layer cards and aliases for the selected components."""
    layers = _declared_layers(orders, part)
    direct: list[MapNode] = []
    aliases = []
    for item in components:
        group = layer_of(db, orders, part, item)
        if group is None:
            direct.append(item)
            continue
        group = layers.setdefault(group["id"], group)
        aliases.append((group["id"], item["id"]))
        language = item.get("language")
        if language:
            group["languages"] = sorted({*group.get("languages", []), language})
    return [*layers.values(), *direct], aliases


def layer_groups(
    db: sqlite3.Connection,
    orders: dict[str, list[str]],
    items: list[MapNode],
    groups: dict[str, MapNode],
) -> list[MapNode]:
    """Place each layered component in its layer group. This is the one layer projection."""
    found = dict(groups)
    for item in items:
        layer = layer_of(db, orders, item["parent"], item)
        if layer is None:
            continue
        group = found.setdefault(layer["id"], layer)
        if "layer_rank" in group:
            item["layer_rank"] = group["layer_rank"]
        # Preserve authoritative architectural `parent`; record visual layer membership separately.
        item["layer_group"] = group["id"]
    return [group for key, group in found.items() if key not in groups]
