# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Project complete map scopes and page their nodes, boundary and relations."""

import json
import sqlite3
from collections import OrderedDict
from collections.abc import Callable
from hashlib import sha256
from threading import Lock
from typing import NamedTuple, TypeGuard

from .explorer_hierarchy import (
    _display_group,
    _groups,
    _layer_cards,
    _layer_orders,
    _map_node,
    _MapLayout,
    _MapNode,
    _module_hierarchy,
    _scope_id,
    _scoped_module_filter,
)
from .explorer_map_relations import (
    _boundary_stubs,
    _classify,
    _MapEdge,
    _RelationCounts,
    _ScopeClass,
    _ScopedEdge,
)

_SYSTEM_SCOPE = ("system", "components", "")


_SITE_WEIGHT = (
    "coalesce(sum(weight) FILTER (WHERE priority=0),sum(weight) FILTER (WHERE priority=1))"
)


class _MapProjection(NamedTuple):
    layout: _MapLayout
    stubs: list[_MapNode]
    edges: list[_ScopedEdge]
    scope_counts: dict[_ScopeClass, _RelationCounts]

    @property
    def length(self) -> int:
        return max(
            self.layout["total"], len(self.layout["groups"]), len(self.stubs), len(self.edges)
        )


class MapScopePages:
    """Keep unfinished map projections for one pinned Explorer session."""

    def __init__(self) -> None:
        self._pending: OrderedDict[str, _MapProjection] = OrderedDict()
        self._orders: dict[str, list[str]] | None = None
        self._lock = Lock()

    def _layers(self, db: sqlite3.Connection) -> dict[str, list[str]]:
        if self._orders is None:
            self._orders = _layer_orders(db)
        return self._orders

    def _read(
        self, scope: str, offset: int, end: int, project: Callable[[], _MapProjection]
    ) -> _MapProjection:
        with self._lock:
            result = self._pending.pop(scope, None)
            if result is None:
                if offset:
                    raise ValueError("map scope expired; start again without a cursor")
                result = project()
            if end < result.length:
                self._pending[scope] = result
                if len(self._pending) > 4:
                    self._pending.popitem(last=False)
            return result


def _is_map_edge(value: object) -> TypeGuard[_MapEdge]:
    return (
        isinstance(value, dict)
        and all(isinstance(value.get(key), str) for key in ("id", "source", "kind", "resolution"))
        and "target" in value
        and (value["target"] is None or isinstance(value["target"], str))
        and all(isinstance(value.get(key, ""), str) for key in ("relation_id", "aggregate_id"))
        and isinstance(value.get("count", 0), int)
        and isinstance(value.get("aggregate", False), bool)
    )


def _map_edge(body: str) -> _MapEdge:
    value: object = json.loads(body)
    if not _is_map_edge(value):
        raise ValueError("invalid map edge in snapshot")
    return value


def _map_search(db: sqlite3.Connection, text: str, parent: str) -> tuple[str, list[str]]:
    if parent:
        return _scoped_module_filter(db, parent, text)
    return "instr(lower(name),lower(?))>0", [text]


def _projection(
    parent: str, visible: list[str], aliases: list[tuple[str, str]]
) -> tuple[str, tuple[str, str]]:
    # A more specific card owns its subtree, even when an ancestor also has a card.
    sql = """
        WITH RECURSIVE seeds(visible,id) AS MATERIALIZED (
            SELECT json_extract(value,'$[0]'),json_extract(value,'$[1]') FROM json_each(?)
        ), descendants(visible,id) AS (
            SELECT visible,id FROM seeds
            UNION
            SELECT descendants.visible,element.id FROM descendants
            JOIN element ON element.parent=descendants.id
            WHERE NOT EXISTS (SELECT 1 FROM seeds WHERE seeds.id=element.id)
        ), owners(visible,id) AS MATERIALIZED (
            SELECT visible,id FROM descendants
            UNION SELECT id,id FROM element WHERE id=?
        ), selected(id) AS MATERIALIZED (
            SELECT relation.id FROM owners JOIN relation ON relation.source=owners.id
            UNION SELECT relation.id FROM owners JOIN relation ON relation.target=owners.id
        ), sites AS MATERIALIZED (
            SELECT relation.id,coalesce(a.visible,relation.source) AS source,
                coalesce(b.visible,relation.target) AS target,
                relation.kind AS origin_kind,s.kind AS source_kind,
                json_extract(relation.body,'$.part') AS part,
                json_extract(relation.body,'$.resolution') AS status,
                coalesce(json_extract(relation.body,'$.count'),1) AS weight,
                relation.source IS NOT coalesce(a.visible,relation.source)
                    OR relation.target IS NOT coalesce(b.visible,relation.target) AS projected,
                CASE WHEN relation.kind='import' AND s.kind='component' THEN 1 ELSE 0 END
                    AS priority
            FROM selected JOIN relation USING(id)
            LEFT JOIN owners a ON a.id=relation.source LEFT JOIN owners b ON b.id=relation.target
            LEFT JOIN element s ON s.id=relation.source
        ), contributors AS (
            SELECT *,CASE WHEN origin_kind='import' AND source_kind='component'
                THEN 'component_import' ELSE origin_kind END AS kind,status AS resolution
            FROM sites WHERE origin_kind!='import_site' OR status='local'
        )
    """
    return sql, (json.dumps([*((item, item) for item in visible), *aliases]), parent)


def _projected(
    db: sqlite3.Connection,
    parent: str,
    view: str,
    visible: list[str],
    aliases: list[tuple[str, str]],
    focus: str = "",
) -> list[_MapEdge]:
    sql, params = _projection(parent, visible, aliases)
    where = " WHERE (source=? OR target=?) AND source IS NOT target" if focus else ""
    rows = db.execute(
        sql + ",pairs AS (SELECT source,target,kind,resolution,"
        "count(*)>1 OR max(projected OR priority=1 OR origin_kind IN ('source_call','import_site')) AS aggregate,"
        + _SITE_WEIGHT
        + " AS count,"
        "coalesce(min(id) FILTER (WHERE priority=0),min(id) FILTER (WHERE priority=1)) AS evidence "
        "FROM contributors" + where + " GROUP BY source,target,kind,resolution) "
        "SELECT pairs.*,CASE WHEN NOT aggregate THEN relation.body END FROM pairs "
        "JOIN relation ON relation.id=pairs.evidence ORDER BY pairs.evidence",
        (*params, focus, focus) if focus else params,
    ).fetchall()
    return [
        _map_edge(body)
        if body is not None
        else {
            "id": evidence,
            "relation_id": evidence,
            "aggregate_id": json.dumps(
                [parent, view, focus, source, target, kind, resolution], separators=(",", ":")
            ),
            "source": source,
            "target": target,
            "count": count,
            "kind": kind,
            "resolution": resolution,
            "aggregate": True,
        }
        for source, target, kind, resolution, _, count, evidence, body in rows
    ]


def _visible(items: list[_MapNode], groups: list[_MapNode]) -> list[str]:
    return [item["id"] for item in [*items, *groups] if not _display_group(item)]


def _call_scope(db: sqlite3.Connection, element: str) -> tuple[str, list[str]]:
    """Select call owners before applying relation pagination."""
    if element == "system":
        return "1", []
    if db.execute("SELECT 1 FROM element WHERE id=?", (element,)).fetchone():
        seed, args = "SELECT ?", [element]
    else:
        where, args = _scoped_module_filter(db, element, "")
        seed = "SELECT id FROM element WHERE " + where
    return (
        "source IN (WITH RECURSIVE owners(id) AS ("
        + seed
        + " UNION SELECT element.id FROM element JOIN owners ON element.parent=owners.id)"
        + " SELECT id FROM owners)",
        args,
    )


def _count_calls(layout: _MapLayout, edges: list[_MapEdge]) -> None:
    nodes = {item["id"]: item for item in [*layout["items"], *layout["groups"]]}
    counts = dict.fromkeys(nodes, (0, 0))
    for edge in edges:
        if edge["kind"] == "call" and edge["source"] in counts:
            total, unlinked = counts[edge["source"]]
            weight = edge.get("count", 1)
            unresolved = edge["target"] is None or edge["resolution"] != "resolved"
            counts[edge["source"]] = total + weight, unlinked + (weight if unresolved else 0)
    for key, (total, unlinked) in counts.items():
        while key in nodes:
            item = nodes[key]
            item["recorded_calls"] = item.get("recorded_calls", 0) + total
            item["unresolved_calls"] = item.get("unresolved_calls", 0) + unlinked
            key = item["parent"]


def _count_modules(db: sqlite3.Connection, items: list[_MapNode]) -> None:
    owners = [item["id"] for item in items if item["kind"] == "component"]
    if not owners:
        return
    marks = ",".join("?" for _ in owners)
    counts = dict(
        db.execute(
            "WITH RECURSIVE children(owner,id,kind) AS ("
            f"SELECT id,id,kind FROM element WHERE id IN ({marks}) UNION "
            "SELECT children.owner,element.id,element.kind FROM children JOIN element "
            "ON element.parent=children.id WHERE children.kind='component') "
            "SELECT owner,count(*) FROM children WHERE kind='module' GROUP BY owner",
            owners,
        )
    )
    for item in items:
        if item["kind"] == "component":
            item["module_count"] = counts.get(item["id"], 0)


def _open_targets(db: sqlite3.Connection, items: list[_MapNode]) -> None:
    parents = {
        row[0]
        for row in db.execute(
            "SELECT DISTINCT parent FROM element WHERE parent IN (SELECT value FROM json_each(?))",
            (json.dumps([item["id"] for item in items]),),
        )
    }
    for item in items:
        item["open_target"] = "map"
        item["has_children"] = item["id"] in parents or _display_group(item)


def _map_layout(
    db: sqlite3.Connection, parent: str, view: str, pages: MapScopePages | None = None
) -> tuple[_MapLayout, list[tuple[str, str]]]:
    scope = db.execute("SELECT kind FROM element WHERE id=?", (parent,)).fetchone()
    has_parts = db.execute(
        "SELECT 1 FROM element WHERE parent='system' AND kind='part' LIMIT 1"
    ).fetchone()
    layer_scope = view == "hierarchy" and parent.startswith('["layer","part:')
    if (
        view == "hierarchy"
        and not layer_scope
        and (parent.startswith("[") or not has_parts and (scope is None or scope[0] == "component"))
    ):
        return _module_hierarchy(db, parent)
    if view not in {"components", "modules", "hierarchy"}:
        raise ValueError("invalid map view")
    if parent != "system" and scope is None and not layer_scope:
        raise ValueError("unknown map parent")
    module_total = None
    overview = False
    part = None
    if view == "modules" and (scope is None or scope[0] == "component"):
        base = (
            "WITH RECURSIVE scope(id) AS (SELECT ? UNION SELECT element.id FROM element "
            "JOIN scope ON element.parent=scope.id WHERE element.kind='component') "
            "SELECT id,body FROM element WHERE kind='module' AND parent IN (SELECT id FROM scope)"
        )
        params: tuple[object, ...] = (parent,)
        module_total = db.execute("SELECT count(*) FROM (" + base + ")", params).fetchone()[0]
        if (parent == "system" or module_total > 36) and db.execute(
            "SELECT 1 FROM element WHERE parent=? AND kind='component' LIMIT 1", params
        ).fetchone():
            base = "SELECT id,body FROM element WHERE parent=? AND kind IN ('component','module')"
            overview = True
    elif layer_scope:
        _, part, layer = _scope_id(db, parent)
        base = (
            "SELECT id,body FROM element WHERE parent=? AND kind='component' "
            "AND json_extract(body,'$.layer')=?"
        )
        params = (part, layer)
    else:
        if parent == "system":
            base = (
                "SELECT id,body FROM element WHERE parent=? "
                "AND kind IN ('part','component','module')"
            )
            params = (parent,)
        elif scope is not None and scope[0] == "part":
            part = parent
            base = "SELECT id,body FROM element WHERE parent=? AND kind='component'"
            params = (parent,)
        elif scope is None or scope[0] == "component":
            base = "SELECT id,body FROM element WHERE parent=? AND kind='component'"
            params = (parent,)
            if not db.execute(base + " LIMIT 1", params).fetchone():
                base = "SELECT id,body FROM element WHERE parent=? AND kind='module'"
        else:
            base = "SELECT id,body FROM element WHERE parent=?"
            params = (parent,)
    items = [_map_node(row[1]) for row in db.execute(base + " ORDER BY id", params)]
    aliases: list[tuple[str, str]] = []
    order = (
        []
        if part is None
        else (_layer_orders(db) if pages is None else pages._layers(db)).get(part, [])
    )
    if layer_scope:
        if not items and layer not in order:
            raise ValueError("unknown map parent")
        for item in items:
            item["parent"] = parent
            if layer in order:
                item["layer_rank"] = order.index(layer)
    elif view == "hierarchy" and scope is not None and scope[0] == "part":
        items, aliases = _layer_cards(parent, order, items)
    groups = [] if view == "hierarchy" else _groups(db, parent, items)
    if order and not layer_scope and view != "hierarchy":
        ranks = {name: rank for rank, name in enumerate(order)}
        for item in [*items, *groups]:
            rank = ranks.get(item["name"] if item["kind"] == "layer" else item.get("layer") or "")
            if rank is not None:
                item["layer_rank"] = rank
    return {
        "parent": parent,
        "view": view,
        "module_overview": overview,
        "module_total": module_total,
        "items": items,
        "groups": groups,
        "total": len(items),
    }, aliases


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
        by_parent.setdefault(item["parent"], []).append(item["id"])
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


def _map_offset(cursor: str, scope: str) -> int:
    if not cursor:
        return 0
    identity, _, offset = cursor.partition(":")
    if identity != scope or not offset.isascii() or not offset.isdecimal():
        raise ValueError("invalid map cursor for this snapshot and scope")
    return int(offset)


def _map_project(
    db: sqlite3.Connection,
    parent: str,
    view: str,
    focus: str,
    stored: list[str] | None = None,
    pages: MapScopePages | None = None,
) -> _MapProjection:
    layout, aliases = _map_layout(db, parent, view, pages)
    if stored is None:
        visible, aliases = _focus_projection(layout, aliases, focus)
        edges = _projected(db, parent, view, visible, aliases, focus)
    else:
        edges = [_map_edge(body) for body in stored]
    items, groups = layout["items"], layout["groups"]
    endpoints = {key for edge in edges for key in (edge["source"], edge["target"]) if key}
    stubs = _boundary_stubs(
        db, layout, endpoints, lambda: _layer_orders(db) if pages is None else pages._layers(db)
    )
    scoped, counts = _classify(
        edges, {item["id"] for item in [*items, *groups]}, parent, {stub["id"] for stub in stubs}
    )
    _count_modules(db, [item for item in items if "module_count" not in item])
    if not focus:
        _count_calls(layout, edges)
    _open_targets(db, [*items, *groups, *stubs])
    return _MapProjection(layout, stubs, scoped, counts)


def _map_view(
    db: sqlite3.Connection,
    snapshot: str,
    parent: str,
    view: str,
    cursor: str,
    limit: int,
    focus: str = "",
    pages: MapScopePages | None = None,
    stored: list[str] | None = None,
) -> dict[str, object]:
    """Apply the transport limit after the hierarchy and all edges are known."""
    scope = sha256(json.dumps([snapshot, parent, view, focus]).encode()).hexdigest()
    offset = _map_offset(cursor, scope)
    end = offset + limit
    projection = (
        _map_project(db, parent, view, focus, stored)
        if pages is None
        else pages._read(
            scope, offset, end, lambda: _map_project(db, parent, view, focus, stored, pages)
        )
    )
    layout, stubs, edges, counts = projection
    complete = end >= projection.length
    return dict(layout) | {
        "items": layout["items"][offset:end],
        "groups": layout["groups"][offset:end],
        "stubs": stubs[offset:end],
        "edges": edges[offset:end],
        "group_total": len(layout["groups"]),
        "stub_total": len(stubs),
        "edge_total": len(edges),
        "scope_counts": counts,
        "next_cursor": None if complete else f"{scope}:{end}",
        "scope_complete": complete,
    }


def _aggregate_relations(
    db: sqlite3.Connection, aggregate: str, cursor: str, limit: int
) -> dict[str, object]:
    """Read the indexed relations that contribute to one directed map edge."""
    token: object = json.loads(aggregate)
    if not isinstance(token, list) or len(token) != 7:
        raise ValueError("invalid aggregate")
    parent, view, focus, source, target, kind, resolution = token
    if not all(
        isinstance(item, str) for item in (parent, view, focus, source, kind, resolution)
    ) or (target is not None and not isinstance(target, str)):
        raise ValueError("invalid aggregate")
    layout, aliases = _map_layout(db, parent, view)
    visible, aliases = _focus_projection(layout, aliases, focus)
    if focus and focus not in {source, target}:
        raise ValueError("invalid aggregate")
    sql, params = _projection(parent, visible, aliases)
    rows = db.execute(
        sql + ",chosen AS MATERIALIZED (SELECT * FROM contributors "
        "WHERE source=? AND target IS ? AND kind=? AND resolution=?), "
        "origins AS (SELECT part,origin_kind,source_kind,priority,"
        "count(*) AS total,sum(weight) AS weight "
        "FROM chosen GROUP BY part,origin_kind,source_kind,priority), "
        "stats AS (SELECT sum(total) AS total," + _SITE_WEIGHT + " AS count,"
        "json_group_array(json_object('part',part,'kind',origin_kind,'source_kind',source_kind,"
        "'total',total,'count',weight)) AS origins FROM origins), "
        "page AS (SELECT id FROM chosen WHERE id>? ORDER BY id LIMIT ?) "
        "SELECT relation.body,stats.total,stats.count,stats.origins FROM stats "
        "LEFT JOIN page ON true LEFT JOIN relation ON relation.id=page.id ORDER BY page.id",
        (*params, source, target, kind, resolution, cursor, limit + 1),
    ).fetchall()
    items = [_map_edge(row[0]) for row in rows if row[0] is not None]
    return {
        "items": items[:limit],
        "total": rows[0][1] or 0,
        "count": rows[0][2] or 0,
        "origin_counts": json.loads(rows[0][3]),
        "next_cursor": items[limit - 1]["id"] if len(items) > limit else None,
    }
