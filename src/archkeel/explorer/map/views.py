# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Project complete map scopes and page their nodes, boundary and relations."""

import json
import sqlite3
from collections.abc import Callable, Iterator
from contextlib import contextmanager
from dataclasses import dataclass, field
from hashlib import sha256
from threading import Lock
from typing import NamedTuple, TypeGuard

from ...delivery.words import readable
from ...exchange.store_schema import RelationKind
from ..records.filters import hide_test_paths
from ..records.rows import unmeasured_nodes
from .elements import add_signature_links
from .hierarchy import scoped_module_filter
from .layers import layer_orders
from .layout import focus_projection, map_layout
from .nodes import (
    RELATION_COLS,
    MapLayout,
    MapNode,
    MapView,
    StructuralKind,
    attach_relation_evidence,
    display_group,
    map_edge_row,
    publish_fields,
    read_map_view,
    read_relation_kind,
)
from .relations import (
    ScopedEdge,
    _display_names,
    _MapEdge,
    _RelationCounts,
    _scope_chain,
    _ScopeClass,
    boundary_stubs,
    classify_edges,
)

_SITE_WEIGHT = (
    "coalesce(sum(weight) FILTER (WHERE priority=0),sum(weight) FILTER (WHERE priority=1))"
)


class _MapProjection(NamedTuple):
    layout: MapLayout
    stubs: list[MapNode]
    edges: list[ScopedEdge]
    scope_counts: dict[_ScopeClass, _RelationCounts]

    @property
    def length(self) -> int:
        return max(
            self.layout["total"], len(self.layout["groups"]), len(self.stubs), len(self.edges)
        )


@dataclass(frozen=True, slots=True)
class MapScopePages:
    """Keep unfinished map projections for one pinned Explorer session."""

    # One (scope, next offset, projection) per unfinished load; (scope, 0) is for new loads.
    _pending: list[tuple[str, int, _MapProjection]] = field(default_factory=list)
    _orders: list[dict[str, list[str]]] = field(default_factory=list)
    _lock: Lock = field(default_factory=Lock)

    def _layers(self, db: sqlite3.Connection) -> dict[str, list[str]]:
        # Called under `_read`'s lock; never re-acquire `_lock` here.
        if not self._orders:
            self._orders.append(layer_orders(db))
        return self._orders[0]

    def _read(
        self, scope: str, offset: int, end: int, project: Callable[[], _MapProjection]
    ) -> _MapProjection:
        with self._lock:
            pending = self._pending
            found = [i for i, item in enumerate(pending) if item[:2] == (scope, offset)]
            if offset and not found:
                raise ValueError("map scope expired; start again without a cursor")
            result = pending.pop(found[-1])[2] if found else project()
            if end < result.length:
                pending.extend((scope, at, result) for at in ((end,) if offset else (0, end)))
                del pending[:-8]
            else:
                pending[:] = [item for item in pending if item[1] or item[2] is not result]
            return result


def _is_map_edge(value: object) -> TypeGuard[_MapEdge]:
    return (
        isinstance(value, dict)
        and all(isinstance(value.get(key), str) for key in ("id", "source", "kind", "resolution"))
        and "target" in value
        and (value["target"] is None or isinstance(value["target"], str))
        and all(
            isinstance(value.get(key, ""), str) for key in ("relation_id", "aggregate_id", "origin")
        )
        and isinstance(value.get("count", 0), int)
        and isinstance(value.get("aggregate", False), bool)
    )


def _map_edge_from_row(row: tuple[object, ...]) -> _MapEdge:
    return _map_edge(map_edge_row(row, read_relation_kind))


def _map_edge(value: dict[str, object]) -> _MapEdge:
    if not _is_map_edge(value):
        raise ValueError("invalid map edge in snapshot")
    value["kind"] = read_relation_kind(value["kind"])
    for key in ("source_name", "target_name"):
        if isinstance(raw := value.get(key), str):
            value[key] = readable(raw)
    return value


def map_search(db: sqlite3.Connection, text: str, parent: str) -> tuple[str, list[str]]:
    """Find map elements within the selected scope."""
    match = (
        "(instr(lower(name),lower(?))>0 OR (kind='module' AND "
        "(instr(lower(path),lower(?))>0 OR lower(language)=lower(?))))"
    )
    params = [text, text, text]
    if not parent:
        return match, params
    scope, args = scoped_module_filter(db, parent)
    return f"{scope} AND {match}", [*args, *params]


_TWIN_CTES = (
    "mods(id,name,path,parent) AS MATERIALIZED ("
    "SELECT id,name,coalesce(path,''),parent FROM element WHERE kind='module'"
    "), twin_map(src_id,twin_id) AS MATERIALIZED ("
    "SELECT s.id,t.id FROM mods s JOIN mods t "
    "ON t.parent='system' AND t.id!=s.id AND t.name=s.name AND t.path=s.path)"
)


@contextmanager
def _projection(
    db: sqlite3.Connection, parent: str, visible: list[str], aliases: list[tuple[str, str]]
) -> Iterator[str]:
    # A more specific card owns its subtree, even when an ancestor also has a card.
    # Bridge `module:` owners to `module@` twins created per Explorer part so calls roll up.
    # Index owners in temp storage so endpoint joins never scan without automatic indexing.
    db.execute("DROP TABLE IF EXISTS temp._map_owners")
    db.execute("CREATE TEMP TABLE _map_owners(visible TEXT,id TEXT)")
    try:
        db.execute(
            "WITH RECURSIVE seeds(visible,id) AS MATERIALIZED ("
            "SELECT json_extract(value,'$[0]'),json_extract(value,'$[1]') FROM json_each(?)), "
            + _TWIN_CTES
            + ", descendants(visible,id) AS (SELECT visible,id FROM seeds UNION "
            "SELECT descendants.visible,element.id FROM descendants "
            "JOIN element ON element.parent=descendants.id "
            "WHERE element.id NOT IN (SELECT id FROM seeds WHERE id IS NOT NULL) UNION "
            "SELECT descendants.visible,twin_map.twin_id FROM descendants "
            "JOIN twin_map ON twin_map.src_id=descendants.id "
            "WHERE twin_map.twin_id NOT IN (SELECT id FROM seeds WHERE id IS NOT NULL)) "
            "INSERT INTO temp._map_owners(visible,id) "
            "SELECT visible,id FROM descendants UNION SELECT id,id FROM element WHERE id=?",
            (json.dumps([*((item, item) for item in visible), *aliases]), parent),
        )
        db.execute("CREATE INDEX temp._map_owners_id ON _map_owners(id,visible)")
        yield (
            "WITH selected(id) AS MATERIALIZED ("
            "SELECT relation.id FROM temp._map_owners o JOIN relation ON relation.source=o.id "
            "UNION SELECT relation.id FROM temp._map_owners o JOIN relation ON relation.target=o.id"
            "), sites AS MATERIALIZED ("
            "SELECT relation.id,coalesce(a.visible,relation.source) AS source,"
            "coalesce(b.visible,relation.target) AS target,relation.kind AS origin_kind,"
            "s.kind AS source_kind,relation.part AS part,"
            "relation.resolution AS status,"
            "coalesce(relation.count,1) AS weight,"
            "relation.source IS NOT coalesce(a.visible,relation.source) "
            "OR relation.target IS NOT coalesce(b.visible,relation.target) AS projected,"
            "CASE WHEN relation.kind='import' AND s.kind='component' THEN 1 ELSE 0 END AS priority "
            "FROM selected JOIN relation USING(id) "
            "LEFT JOIN temp._map_owners a ON a.id=relation.source "
            "LEFT JOIN temp._map_owners b ON b.id=relation.target "
            "LEFT JOIN element s ON s.id=relation.source), "
            "contributors AS (SELECT *,origin_kind AS kind,status AS resolution "
            "FROM sites WHERE origin_kind!='import_site' OR status='local')"
        )
    finally:
        db.execute("DROP TABLE IF EXISTS temp._map_owners")


def _projected(
    db: sqlite3.Connection,
    parent: str,
    view: str,
    visible: list[str],
    aliases: list[tuple[str, str]],
    focus: str = "",
    hide_tests: bool = False,
) -> list[_MapEdge]:
    where = " WHERE (source=? OR target=?) AND source IS NOT target" if focus else ""
    with _projection(db, parent, visible, aliases) as sql:
        rows = db.execute(
            sql + ",pairs AS (SELECT source,target,kind,resolution,"
            "count(*)>1 OR max(projected OR origin_kind IN ('source_call','import_site')) "
            "AS aggregate," + _SITE_WEIGHT + " AS count,"
            "coalesce(min(id) FILTER (WHERE priority=0),min(id) FILTER (WHERE priority=1)) "
            "AS evidence FROM contributors" + where + " GROUP BY source,target,kind,resolution) "
            f"SELECT pairs.source,pairs.target,pairs.kind,pairs.resolution,pairs.aggregate,"
            f"pairs.count,pairs.evidence,r.target_name,{RELATION_COLS} FROM pairs "
            "JOIN relation r ON r.id=pairs.evidence ORDER BY pairs.evidence",
            (focus, focus) if focus else (),
        ).fetchall()
    result: list[_MapEdge] = []
    single_edges: list[dict[str, object]] = []
    for row in rows:
        source, target, kind, resolution, aggregate, count, evidence, target_name = row[:8]
        if not aggregate:
            edge = _map_edge_from_row(row[8:])
            result.append(edge)
            single_edges.append(edge)  # type: ignore[arg-type]
        else:
            agg_edge: _MapEdge = {
                "id": evidence,
                "relation_id": evidence,
                "aggregate_id": json.dumps(
                    [parent, view, focus, source, target, kind, resolution, hide_tests],
                    separators=(",", ":"),
                ),
                "source": source,
                "target": target,
                "count": count,
                "kind": read_relation_kind(kind),
                "resolution": resolution,
                "aggregate": True,
            }
            if isinstance(target_name, str):
                agg_edge["target_name"] = readable(target_name)
            result.append(agg_edge)
    attach_relation_evidence(db, single_edges)
    return result


def call_scope(db: sqlite3.Connection, element: str) -> tuple[str, list[str]]:
    """Select call owners before applying relation pagination."""
    if element == "system":
        return "1", []
    if db.execute("SELECT 1 FROM element WHERE id=?", (element,)).fetchone():
        seed, args = "SELECT ?", [element]
    else:
        where, args = scoped_module_filter(db, element)
        seed = "SELECT id FROM element WHERE " + where
    return (
        "source IN (WITH RECURSIVE "
        + _TWIN_CTES
        + ", owners(id) AS ("
        + seed
        + " UNION SELECT element.id FROM element JOIN owners ON element.parent=owners.id"
        + " UNION SELECT twin_map.twin_id FROM owners JOIN twin_map ON twin_map.src_id=owners.id)"
        + " SELECT id FROM owners)",
        args,
    )


def _count_calls(layout: MapLayout, edges: list[_MapEdge]) -> None:
    nodes = {item["id"]: item for item in [*layout["items"], *layout["groups"]]}
    counts = dict.fromkeys(nodes, (0, 0))
    for edge in edges:
        if edge["kind"] is RelationKind.CALL and edge["source"] in counts:
            total, unlinked = counts[edge["source"]]
            weight = edge.get("count", 1)
            unresolved = edge["target"] is None or edge["resolution"] != "resolved"
            counts[edge["source"]] = total + weight, unlinked + (weight if unresolved else 0)
    for key, (total, unlinked) in counts.items():
        while key in nodes:
            item = nodes[key]
            item["recorded_calls"] = item.get("recorded_calls", 0) + total
            item["unresolved_calls"] = item.get("unresolved_calls", 0) + unlinked
            key = item.get("layer_group", item["parent"])


def _count_modules(db: sqlite3.Connection, items: list[MapNode]) -> None:
    owners = [item["id"] for item in items if item["kind"] is StructuralKind.COMPONENT]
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
    for item in items:
        if item["kind"] is StructuralKind.COMPONENT:
            if item["id"] in counts:
                item["module_count"] = counts[item["id"]]
            elif scanned_parts and owner_parts.get(item["id"]) not in scanned_parts:
                item["module_count"] = None
            else:
                item["module_count"] = 0


def decorate_elements(db: sqlite3.Connection, items: list[MapNode]) -> None:
    """Add display metadata to map elements."""
    parents = {
        row[0]
        for row in db.execute(
            "SELECT DISTINCT parent FROM element WHERE parent IN (SELECT value FROM json_each(?))",
            (json.dumps([item["id"] for item in items]),),
        )
    }
    for item in items:
        _display_names(item)
        item["open_target"] = "map"
        item["has_children"] = item["id"] in parents or display_group(item)
    add_signature_links(db, items)


def _map_offset(cursor: str, scope: str) -> int:
    if not cursor:
        return 0
    identity, _, offset = cursor.partition(":")
    if identity != scope or not offset.isascii() or not offset.isdecimal():
        raise ValueError("invalid map cursor for this snapshot and scope")
    return int(offset)


def map_project(
    db: sqlite3.Connection,
    parent: str,
    view: MapView,
    focus: str,
    stored: list[dict[str, object]] | None = None,
    pages: MapScopePages | None = None,
    hide_tests: bool = False,
) -> _MapProjection:
    """Project the map scope and its relations."""
    if hide_tests:
        hide_test_paths(db)
    orders = layer_orders(db) if pages is None else pages._layers(db)
    layout, aliases = map_layout(db, parent, view, orders)
    if stored is None:
        visible, aliases = focus_projection(layout, aliases, focus)
        edges = _projected(db, parent, view, visible, aliases, focus, hide_tests)
    else:
        edges = [_map_edge(dict(item)) for item in stored]
    items, groups = layout["items"], layout["groups"]
    endpoints = {key for edge in edges for key in (edge["source"], edge["target"]) if key}
    stubs = boundary_stubs(db, layout, endpoints, orders)
    scoped, counts = classify_edges(
        edges, {item["id"] for item in [*items, *groups]}, parent, {stub["id"] for stub in stubs}
    )
    _count_modules(db, [item for item in items if "module_count" not in item])
    if not focus:
        _count_calls(layout, edges)
    decorate_elements(db, [*items, *groups, *stubs])
    return _MapProjection(layout, stubs, scoped, counts)


def map_view(
    db: sqlite3.Connection,
    snapshot: str,
    parent: str,
    view: str,
    cursor: str,
    limit: int,
    focus: str = "",
    pages: MapScopePages | None = None,
    stored: list[dict[str, object]] | None = None,
    *,
    measured: bool = True,
    hide_tests: bool = False,
) -> dict[str, object]:
    """Apply the transport limit after the hierarchy and all edges are known."""
    scope = sha256(json.dumps([snapshot, parent, view, focus, hide_tests]).encode()).hexdigest()
    offset = _map_offset(cursor, scope)
    end = offset + limit
    selected_view = read_map_view(view)
    projection = (
        map_project(db, parent, selected_view, focus, stored, hide_tests=hide_tests)
        if pages is None
        else pages._read(
            scope,
            offset,
            end,
            lambda: map_project(db, parent, selected_view, focus, stored, pages, hide_tests),
        )
    )
    layout, stubs, edges, counts = projection
    complete = end >= projection.length
    page: dict[str, object] = dict(layout) | {
        "items": [publish_fields(node, MapNode) for node in layout["items"][offset:end]],
        "groups": [publish_fields(node, MapNode) for node in layout["groups"][offset:end]],
        "stubs": [publish_fields(node, MapNode) for node in stubs[offset:end]],
        "edges": [publish_fields(edge, ScopedEdge) for edge in edges[offset:end]],
        "group_total": len(layout["groups"]),
        "stub_total": len(stubs),
        "edge_total": len(edges),
        "scope_counts": counts,
        "scope_chain": [publish_fields(node, MapNode) for node in _scope_chain(db, parent)],
        "next_cursor": None if complete else f"{scope}:{end}",
        "scope_complete": complete,
    }
    if not measured:
        page["module_total"] = None
        if selected_view in {MapView.MODULES, MapView.HIERARCHY}:
            page["total"] = None
        for key, nodes in (
            ("items", layout["items"]),
            ("groups", layout["groups"]),
            ("stubs", stubs),
        ):
            page[key] = copies = [publish_fields(node, MapNode) for node in nodes[offset:end]]
            unmeasured_nodes(copies)
    return page


def aggregate_relations(
    db: sqlite3.Connection, aggregate: str, cursor: str, limit: int, *, discovery: bool = False
) -> dict[str, object]:
    """Read the indexed relations that contribute to one directed map edge."""
    token: object = json.loads(aggregate)
    if not isinstance(token, list) or len(token) not in (7, 8):
        raise ValueError("invalid aggregate")
    if len(token) == 8:
        filtered = token.pop()
        if not isinstance(filtered, bool) or (filtered and not discovery):
            raise ValueError("invalid aggregate filter")
        if filtered:
            hide_test_paths(db)
    parent, view, focus, source, target, kind, resolution = token
    if not all(
        isinstance(item, str) for item in (parent, view, focus, source, kind, resolution)
    ) or (target is not None and not isinstance(target, str)):
        raise ValueError("invalid aggregate")
    layout, aliases = map_layout(db, parent, read_map_view(view), layer_orders(db))
    visible, aliases = focus_projection(layout, aliases, focus)
    if focus and focus not in {source, target}:
        raise ValueError("invalid aggregate")
    with _projection(db, parent, visible, aliases) as sql:
        rows = db.execute(
            sql + ",chosen AS MATERIALIZED (SELECT * FROM contributors "
            "WHERE source=? AND target IS ? AND kind=? AND resolution=?), "
            "origins AS (SELECT part,origin_kind,source_kind,priority,"
            "count(*) AS total,sum(weight) AS weight "
            "FROM chosen GROUP BY part,origin_kind,source_kind,priority), "
            "stats AS (SELECT sum(total) AS total," + _SITE_WEIGHT + " AS count,"
            "json_group_array(json_object('part',part,'kind',origin_kind,"
            "'source_kind',source_kind,'total',total,'count',weight)) AS origins FROM origins), "
            "page AS (SELECT id FROM chosen WHERE id>? ORDER BY id LIMIT ?) "
            f"SELECT stats.total,stats.count,stats.origins,{RELATION_COLS} FROM stats "
            "LEFT JOIN page ON true LEFT JOIN relation r ON r.id=page.id ORDER BY page.id",
            (source, target, kind, resolution, cursor, limit + 1),
        ).fetchall()
    items = [_map_edge_from_row(row[3:]) for row in rows if row[3] is not None]
    attach_relation_evidence(db, items)  # type: ignore[arg-type]
    return {
        "items": items[:limit],
        "total": rows[0][0] or 0,
        "count": rows[0][1] or 0,
        "origin_counts": json.loads(rows[0][2]),
        "next_cursor": items[limit - 1]["id"] if len(items) > limit else None,
    }
