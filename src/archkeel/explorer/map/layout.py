# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Choose the nodes and groups that one map scope shows."""

import json
import sqlite3
from collections.abc import Sequence
from pathlib import PurePosixPath

from .hierarchy import (
    hierarchy_groups,
    module_hierarchy,
    scope_id,
)
from .layers import layer_cards, scope_order
from .nodes import (
    ELEMENT_COLS,
    MapLayout,
    MapNode,
    MapView,
    StructuralKind,
    display_group,
    map_node_row,
    structural_kind,
)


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
    if view is MapView.MODULES and (scope is None or scope_kind is StructuralKind.COMPONENT):
        base = (
            "WITH RECURSIVE scope(id) AS (SELECT ? UNION SELECT element.id FROM element "
            "JOIN scope ON element.parent=scope.id WHERE element.kind='component') "
            "SELECT id FROM element WHERE kind='module' AND parent IN (SELECT id FROM scope)"
        )
        module_total = db.execute("SELECT count(*) FROM (" + base + ")", params).fetchone()[0]
        if (parent == "system" or module_total > 36) and db.execute(
            "SELECT 1 FROM element WHERE parent=? AND kind='component' LIMIT 1", params
        ).fetchone():
            base = "SELECT id FROM element WHERE parent=? AND kind IN ('component','module')"
            overview = True
    elif layer_scope:
        _, owner, layer = scope_id(db, parent)
        base = "SELECT id FROM element WHERE parent=? AND kind='component' AND layer=?"
        params = (owner, layer)
    else:
        if parent == "system":
            if has_parts:
                base = "SELECT id FROM element WHERE parent=? AND kind IN ('part','component')"
            elif db.execute(
                "SELECT 1 FROM element WHERE parent='system' AND kind='component' LIMIT 1"
            ).fetchone():
                base = "SELECT id FROM element WHERE parent=? AND kind='component'"
            else:
                base = "SELECT id FROM element WHERE parent=? AND kind='module'"
        elif scope is not None and scope_kind is StructuralKind.PART:
            base = "SELECT id FROM element WHERE parent=? AND kind='component'"
        elif view is not MapView.CONTENTS and (
            scope is None or scope_kind is StructuralKind.COMPONENT
        ):
            base = "SELECT id FROM element WHERE parent=? AND kind='component'"
            if not db.execute(base + " LIMIT 1", params).fetchone():
                base = "SELECT id FROM element WHERE parent=? AND kind='module'"
        else:
            base = "SELECT id FROM element WHERE parent=?"
    items = [
        map_node_row(row)
        for row in db.execute(
            f"SELECT {ELEMENT_COLS} FROM ({base}) s JOIN element e ON e.id=s.id "
            "LEFT JOIN location l ON l.loc_id=e.source_loc_id ORDER BY e.id",
            params,
        )
    ]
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
    rows = db.execute(
        "SELECT path FROM element WHERE parent=? AND kind='module'",
        (parent,),
    ).fetchall()
    if len(rows) <= 20:
        return False
    return len({PurePosixPath(r[0]).parent for r in rows if isinstance(r[0], str)}) >= 2


def parse_aggregate_token(
    aggregate: str, *, discovery: bool
) -> tuple[str, str, str, str, str | None, str, str, bool, tuple[str, ...]]:
    """Validate and unpack a 7-, 8-, or 9-element map aggregate token."""
    token: object = json.loads(aggregate)
    if not isinstance(token, list) or len(token) not in (7, 8, 9):
        raise ValueError("invalid aggregate")
    expanded: tuple[str, ...] = ()
    if len(token) == 9:
        raw_expanded = token.pop()
        if not isinstance(raw_expanded, list) or not all(
            isinstance(item, str) and item for item in raw_expanded
        ):
            raise ValueError("invalid aggregate expanded")
        expanded = tuple(dict.fromkeys(raw_expanded))
    filtered = False
    if len(token) == 8:
        raw_filtered = token.pop()
        if not isinstance(raw_filtered, bool) or (raw_filtered and not discovery):
            raise ValueError("invalid aggregate filter")
        filtered = raw_filtered
    parent, view, focus, source, target, kind, resolution = token
    if not all(
        isinstance(item, str) for item in (parent, view, focus, source, kind, resolution)
    ) or (target is not None and not isinstance(target, str)):
        raise ValueError("invalid aggregate")
    return parent, view, focus, source, target, kind, resolution, filtered, expanded


def _visible(items: list[MapNode], groups: list[MapNode]) -> list[str]:
    return [item["id"] for item in [*items, *groups] if not display_group(item)]


def _expand_view(host: MapNode, parent_view: str) -> MapView | None:
    kind = structural_kind(host["kind"])
    if kind is StructuralKind.PART:
        return MapView.COMPONENTS
    if kind in {StructuralKind.COMPONENT, StructuralKind.DIRECTORY, StructuralKind.LAYER}:
        return MapView.CONTENTS
    if kind is StructuralKind.FILE_GROUP:
        return MapView.HIERARCHY if parent_view == MapView.HIERARCHY else MapView.CONTENTS
    return None


def expand_layout(
    db: sqlite3.Connection,
    layout: MapLayout,
    aliases: list[tuple[str, str]],
    expanded: Sequence[str],
    orders: dict[str, list[str]],
) -> tuple[MapLayout, list[tuple[str, str]]]:
    """Expand visible hosts in place in fixed-point order, returning one unified layout."""
    pending = list(dict.fromkeys(expanded))
    if not pending:
        return layout, aliases
    groups = list(layout["groups"])
    group_ids = {group["id"] for group in groups}
    item_map = {item["id"]: item for item in layout["items"]}
    merged_aliases = list(aliases)
    expanded_hosts: set[str] = set()
    scope_truncated = layout.get("scope_truncated")
    coarse = layout.get("coarse")
    progressed = True
    while progressed and pending:
        progressed = False
        remaining: list[str] = []
        for host_id in pending:
            if host_id in group_ids:
                continue
            host = item_map.get(host_id)
            if host is None:
                remaining.append(host_id)
                continue
            child_view = _expand_view(host, layout["view"])
            if child_view is None:
                continue
            try:
                child_layout, child_aliases = map_layout(db, host_id, child_view, orders)
            except ValueError:
                continue
            host_is_layer = structural_kind(host["kind"]) is StructuralKind.LAYER
            del item_map[host_id]
            host_group = host.copy()
            host_group.pop("collapsed", None)
            groups.append(host_group)
            group_ids.add(host_id)
            expanded_hosts.add(host_id)
            # Drop collapsed-card aliases now superseded by the host's expanded children.
            merged_aliases = [pair for pair in merged_aliases if pair[0] != host_id]
            child_group_ids = {sub["id"] for sub in child_layout["groups"]}
            valid_parents = group_ids | child_group_ids
            for sub in child_layout["groups"]:
                sub_id = sub["id"]
                if sub_id in group_ids:
                    continue
                item_map.pop(sub_id, None)
                entry = sub.copy()
                if host_is_layer:
                    if (
                        entry.get("layer_group") not in valid_parents
                        and entry["parent"] not in valid_parents
                    ):
                        entry["layer_group"] = host_id
                elif entry["parent"] not in valid_parents:
                    entry["parent"] = host_id
                groups.append(entry)
                group_ids.add(sub_id)
            for item in child_layout["items"]:
                item_id = item["id"]
                if item_id in group_ids or item_id in item_map:
                    continue
                entry = item.copy()
                if host_is_layer:
                    # Keep architectural `parent`; record visual layer containment separately.
                    if entry.get("layer_group") not in group_ids:
                        entry["layer_group"] = host_id
                elif entry["parent"] not in group_ids:
                    entry["parent"] = host_id
                item_map[item_id] = entry
            seen_aliases = set(merged_aliases)
            for pair in child_aliases:
                if pair not in seen_aliases and pair[0] not in expanded_hosts:
                    seen_aliases.add(pair)
                    merged_aliases.append(pair)
            if child_layout.get("scope_truncated"):
                scope_truncated = True
            if child_layout.get("coarse"):
                coarse = True
            progressed = True
        pending = remaining
    if not expanded_hosts:
        return layout, aliases
    final_items = list(item_map.values())
    next_layout: MapLayout = {
        **layout,
        "items": final_items,
        "groups": groups,
        "total": len(final_items),
    }
    if scope_truncated is not None:
        next_layout["scope_truncated"] = scope_truncated
    if coarse is not None:
        next_layout["coarse"] = coarse
    return next_layout, merged_aliases


def expanded_covers(layout: MapLayout) -> list[tuple[str, str]]:
    """Return (expanded_group, visible_descendant) pairs for deduplicating coarse rollups."""
    groups = {group["id"]: group for group in layout["groups"]}
    if not any(not display_group(group) for group in layout["groups"]):
        return []
    covers: list[tuple[str, str]] = []
    for node in (*layout["items"], *layout["groups"]):
        node_id = node["id"]
        owner = node.get("layer_group", node["parent"])
        seen = {node_id}
        while owner in groups and owner not in seen:
            seen.add(owner)
            if not display_group(groups[owner]):
                covers.append((owner, node_id))
            owner = groups[owner].get("layer_group", groups[owner]["parent"])
    return covers


def contributors_cte(has_covers: bool) -> str:
    """Return the SQL CTE suffix that builds `contributors` from `sites`.

    When expanded groups cover finer `priority=0` imports, re-project covered `priority=1`
    component rollups onto those finer `(source, target)` pairs instead of dropping them:
    display weight stays suppressed by `_SITE_WEIGHT` while `aggregate_relations` keeps
    both original evidence IDs and origin counts.
    """
    if not has_covers:
        return (
            "contributors AS (SELECT *,origin_kind AS kind,status AS resolution "
            "FROM sites WHERE (origin_kind!='import_site' OR status='local'))"
        )
    return (
        "fine_imports(source,target,status) AS MATERIALIZED ("
        "SELECT DISTINCT source,target,status FROM sites "
        "WHERE priority=0 AND origin_kind='import'), "
        "rollup_links(id,source,target) AS MATERIALIZED ("
        "SELECT r.id,f.source,f.target FROM sites r "
        "JOIN fine_imports f ON f.status=r.status "
        "AND (r.source IS r.target OR f.source IS NOT f.target) "
        "AND (f.source=r.source OR EXISTS ("
        "SELECT 1 FROM temp._map_covers c "
        "WHERE c.ancestor=r.source AND c.member=f.source)) "
        "AND (f.target IS r.target OR EXISTS ("
        "SELECT 1 FROM temp._map_covers c "
        "WHERE c.ancestor=r.target AND c.member=f.target)) "
        "WHERE r.priority=1), "
        "contributors AS ("
        "SELECT s.id,coalesce(l.source,s.source) AS source,"
        "coalesce(l.target,s.target) AS target,s.origin_kind,s.source_kind,s.part,"
        "s.status,s.weight,"
        "CASE WHEN l.id IS NOT NULL THEN 1 ELSE s.projected END AS projected,"
        "s.priority,s.origin_kind AS kind,s.status AS resolution "
        "FROM sites s LEFT JOIN rollup_links l ON l.id=s.id "
        "WHERE (s.origin_kind!='import_site' OR s.status='local'))"
    )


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
