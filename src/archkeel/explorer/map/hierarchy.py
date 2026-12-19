# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Read module containment and collapse dense real branches for the map."""

import json
import sqlite3
from collections import defaultdict
from enum import Enum
from pathlib import PurePosixPath

from .layers import layer_groups
from .nodes import (
    MapLayout,
    MapNode,
    MapView,
    StructuralKind,
    map_node,
    structural_kind,
)
from .slim import SLIM_ELEMENT_COLS, element_bodies_json, is_slim, read_map_node


def hierarchy_groups(
    db: sqlite3.Connection, parent: str, items: list[MapNode], orders: dict[str, list[str]]
) -> list[MapNode]:
    """Read the groups visible in a map scope."""
    groups: dict[str, MapNode] = {}
    pending = [item["parent"] for item in items if item["parent"] != parent]
    while pending:
        key = pending.pop()
        if key == parent or key in groups:
            continue
        group = read_map_node(db, key)
        if group is None or group["kind"] is not StructuralKind.COMPONENT:
            continue
        groups[key] = group
        pending.append(group["parent"])
    owners: dict[str, list[tuple[MapNode, PurePosixPath]]] = {}
    for item in items:
        path_text = item.get("path")
        if item["kind"] is StructuralKind.MODULE and path_text is not None:
            owners.setdefault(item["parent"], []).append((item, PurePosixPath(path_text).parent))
    for owner, modules in owners.items():
        paths = [path for _, path in modules]
        if len(set(paths)) < 2:
            continue
        common = list(paths[0].parts)
        for path in paths[1:]:
            while tuple(common) != path.parts[: len(common)]:
                common.pop()
        for item, path in modules:
            current = owner
            for index in range(len(common) + 1, len(path.parts) + 1):
                folder = PurePosixPath(*path.parts[:index]).as_posix()
                key = json.dumps([StructuralKind.DIRECTORY, owner, folder], separators=(",", ":"))
                groups.setdefault(
                    key,
                    {
                        "id": key,
                        "name": path.parts[index - 1],
                        "kind": StructuralKind.DIRECTORY,
                        "parent": current,
                        "owner": owner,
                        "path": folder,
                    },
                )
                current = key
            item["parent"] = current
    groups.update(
        {
            group["id"]: group
            for group in layer_groups(db, orders, [*groups.values(), *items], groups)
        }
    )
    languages: dict[str, set[str]] = defaultdict(set)
    unknown: set[str] = set()
    for item in items:
        owner = item.get("layer_group", item["parent"])
        seen: set[str] = set()
        while owner in groups:
            if owner in seen:
                raise ValueError(f"Cycle in map containment at {owner}")
            seen.add(owner)
            if "languages" in item:
                languages[owner].update(item["languages"])
            elif language := item.get("language"):
                languages[owner].add(language)
            if item.get("language_unknown", not item.get("language")):
                unknown.add(owner)
            group = groups[owner]
            owner = group.get("layer_group", group["parent"])
    for key, group in groups.items():
        langs = sorted(languages[key])
        group["languages"] = langs
        group["language_unknown"] = key in unknown or not langs
        group["language"] = langs[0] if len(langs) == 1 and not group["language_unknown"] else None
    return list(groups.values())


def _observed_branch(
    root: str, nodes: list[MapNode]
) -> tuple[list[MapNode], list[MapNode], list[tuple[str, str]]]:
    """Keep loose files and open each observed part to its first directory split."""
    folders = {n["id"]: n for n in nodes if n["kind"] is StructuralKind.DIRECTORY}
    branches: dict[tuple[str, str | None], set[str]] = defaultdict(set)
    parts: dict[str, set[str | None]] = defaultdict(set)
    paths: list[tuple[MapNode, list[str]]] = []
    for node in nodes:
        if node["kind"] is not StructuralKind.MODULE:
            continue
        path: list[str] = []
        key = node["parent"]
        while key in folders:
            path.append(key)
            parts[key].add(node.get("part"))
            parent = folders[key]["parent"]
            branches[parent, node.get("part")].add(key)
            key = parent
        paths.append((node, path))
    cards: dict[str, MapNode] = {}
    aliases: list[tuple[str, str]] = []
    for module, path in paths:
        part = module.get("part")
        for key in reversed(path):
            folder = folders[key]
            if len(parts[key]) > 1 or (
                branches[key, part] and len(branches[folder["parent"], part]) == 1
            ):
                continue
            card = cards.setdefault(key, folder)
            card["module_count"] = (card.get("module_count") or 0) + 1
            card["part"] = part
            card["collapsed"] = True
            aliases.append((key, module["id"]))
            break
        else:
            module["collapsed"] = False
            cards[module["id"]] = module
    for card in cards.values():
        card["parent"] = root
    return list(cards.values()), [], aliases


def _hierarchy_branch(
    parent: str,
    nodes: list[MapNode],
    forced: set[str] | None = None,
    *,
    collapse_packages: bool = False,
) -> tuple[list[MapNode], list[MapNode], list[tuple[str, str]]]:
    children: dict[str, list[MapNode]] = {}
    for node in nodes:
        children.setdefault(node.get("layer_group", node["parent"]), []).append(node)
    items: list[MapNode] = []
    groups: list[MapNode] = []
    aliases: list[tuple[str, str]] = []

    def descendants(key: str) -> list[MapNode]:
        return [
            node for child in children.get(key, []) for node in [child, *descendants(child["id"])]
        ]

    def visit(key: str) -> None:
        for node in children.get(key, []):
            underneath = descendants(node["id"])
            count = sum(child["kind"] is StructuralKind.MODULE for child in underneath)
            kind = node["kind"]
            threshold = 20 if kind is StructuralKind.LAYER else 12
            collapsed = bool(underneath) and (
                kind is StructuralKind.COMPONENT
                or (collapse_packages and kind is StructuralKind.DIRECTORY)
                or len(underneath) > threshold
                or (forced is not None and node["id"] in forced)
            )
            if kind in {
                StructuralKind.LAYER,
                StructuralKind.DIRECTORY,
                StructuralKind.COMPONENT,
            }:
                node["module_count"] = count
            if not underneath or collapsed:
                card = node.copy()
                card["collapsed"] = collapsed
                items.append(card)
                if collapsed and kind in {StructuralKind.LAYER, StructuralKind.DIRECTORY}:
                    aliases.extend(
                        (node["id"], child["id"])
                        for child in underneath
                        if child["kind"] in {StructuralKind.COMPONENT, StructuralKind.MODULE}
                    )
            else:
                groups.append(node)
                visit(node["id"])

    visit(parent)
    return items, groups, aliases


def _grouped_branch(
    parent: str, nodes: list[MapNode], *, collapse_packages: bool = False
) -> tuple[list[MapNode], list[MapNode], list[tuple[str, str]]]:
    items, groups, aliases = _hierarchy_branch(parent, nodes, collapse_packages=collapse_packages)
    if len(items) <= 36 or not groups:
        return items, groups, aliases
    parents = {group["id"]: group.get("layer_group", group["parent"]) for group in groups}
    underneath: dict[str, set[str]] = {group["id"]: set() for group in groups}
    for item in items:
        owner = item.get("layer_group", item["parent"])
        while owner in parents:
            underneath[owner].add(item["id"])
            owner = parents[owner]
    forced = set()
    hidden: set[str] = set()
    visible = len(items)
    for owner, members in sorted(underneath.items(), key=lambda pair: -len(pair[1])):
        newly_hidden = members - hidden
        if len(newly_hidden) > 1:
            forced.add(owner)
            hidden.update(newly_hidden)
            visible -= len(newly_hidden) - 1
            if visible <= 36:
                break
    return (
        _hierarchy_branch(parent, nodes, forced, collapse_packages=collapse_packages)
        if forced
        else (items, groups, aliases)
    )


def scope_id(db: sqlite3.Connection, parent: str) -> tuple[StructuralKind, str, str]:
    """Resolve and validate a map scope identity."""
    if parent.startswith("["):
        identity: object = json.loads(parent)
        if (
            not isinstance(identity, list)
            or len(identity) != 3
            or not all(isinstance(value, str) for value in identity)
        ):
            raise ValueError("unknown map parent")
        kind = structural_kind(identity[0])
        if kind is not StructuralKind.LAYER and kind is not StructuralKind.DIRECTORY:
            raise ValueError("unknown map parent")
        owner, name = identity[1:]
    else:
        kind, owner, name = StructuralKind.COMPONENT, parent, ""
    if (
        owner != StructuralKind.SYSTEM
        and db.execute(
            "SELECT 1 FROM element WHERE id=? AND kind IN ('component','part')", (owner,)
        ).fetchone()
        is None
    ):
        raise ValueError("unknown map parent")
    return kind, owner, name


def _scope_query(
    kind: StructuralKind, owner: str, name: str, *, slim: bool = False
) -> tuple[str, tuple[str, ...]]:
    ecols = SLIM_ELEMENT_COLS if slim else "id,kind,body"
    path_expr = "path" if slim else "json_extract(body,'$.path')"
    layer_expr = "layer" if slim else "json_extract(body,'$.layer')"
    if kind is StructuralKind.DIRECTORY:
        path = PurePosixPath(name)
        if not name or path.is_absolute() or ".." in path.parts:
            raise ValueError("unknown map parent")
        prefix = path.as_posix().rstrip("/") + "/"
        return (
            f"SELECT {ecols} FROM element WHERE parent=? AND kind='module' "
            f"AND substr({path_expr},1,length(?))=?",
            (owner, prefix, prefix),
        )
    params: tuple[str, ...]
    if kind is StructuralKind.LAYER:
        seed = f"SELECT id FROM element WHERE parent=? AND kind='component' AND {layer_expr}=?"
        params = (owner, name)
    else:
        seed = "SELECT ?"
        params = (owner,)
    return (
        "WITH RECURSIVE scope(id) AS (" + seed + " UNION SELECT element.id FROM element "
        "JOIN scope ON element.parent=scope.id WHERE element.kind IN ('part','component')) "
        f"SELECT {ecols} FROM element WHERE kind IN ('module','component') AND id!=? "
        "AND (id IN (SELECT id FROM scope) OR parent IN (SELECT id FROM scope))",
        (*params, owner),
    )


def range_scope(parent: str) -> tuple[str, str, str] | None:
    """Read a file-group range from a map scope."""
    if parent.startswith('["file_group",'):
        value: object = json.loads(parent)
        if (
            isinstance(value, list)
            and len(value) == 4
            and all(isinstance(item, str) for item in value)
            and value[2] <= value[3]
        ):
            return value[1], value[2], value[3]
        raise ValueError("unknown map parent")
    return None


def _bound_branch(
    root: str, parent: str, items: list[MapNode], aliases: list[tuple[str, str]]
) -> tuple[list[MapNode], list[tuple[str, str]]]:
    if len(items) <= 36:
        return items, aliases
    aliases_by_item = defaultdict(list)
    for group, member in aliases:
        aliases_by_item[group].append(member)
    ordered = sorted(items, key=lambda item: item["id"])
    width = max(36, (len(ordered) + 35) // 36)
    cards: list[MapNode] = []
    connections: list[tuple[str, str]] = []
    for start in range(0, len(ordered), width):
        chunk = ordered[start : start + width]
        first, last = chunk[0], chunk[-1]
        key = json.dumps(
            [StructuralKind.FILE_GROUP, root, first["id"], last["id"]], separators=(",", ":")
        )
        cards.append(
            {
                "id": key,
                "name": f"{first['name']} – {last['name']}",
                "kind": StructuralKind.FILE_GROUP,
                "parent": parent,
                "collapsed": True,
                "module_count": sum(_module_count(item) for item in chunk),
            }
        )
        for item in chunk:
            connections.extend(
                (key, member) for member in aliases_by_item.get(item["id"], [item["id"]])
            )
    return cards, connections


def _module_count(item: MapNode) -> int:
    return 1 if item["kind"] is StructuralKind.MODULE else item.get("module_count") or 0


def directory_chain(db: sqlite3.Connection, owner: str, folder: str) -> list[MapNode]:
    """Return ordered directory breadcrumb nodes from `owner`'s common package root to `folder`."""
    path_expr = "path" if is_slim(db) else "json_extract(body,'$.path')"
    rows = db.execute(
        f"SELECT {path_expr} FROM element WHERE parent=? AND kind='module'", (owner,)
    ).fetchall()
    paths = [PurePosixPath(r[0]).parent for r in rows if isinstance(r[0], str)]
    common = list(paths[0].parts) if paths else []
    for path in paths[1:]:
        while tuple(common) != path.parts[: len(common)]:
            common.pop()
    target = PurePosixPath(folder)
    start = min(len(common) + 1, len(target.parts)) if len(paths) >= 2 else len(target.parts)
    nodes: list[MapNode] = []
    parent_id = owner
    for index in range(start, len(target.parts) + 1):
        prefix = PurePosixPath(*target.parts[:index]).as_posix()
        key = json.dumps([StructuralKind.DIRECTORY, owner, prefix], separators=(",", ":"))
        nodes.append(
            {
                "id": key,
                "name": target.parts[index - 1],
                "kind": StructuralKind.DIRECTORY,
                "parent": parent_id,
                "owner": owner,
                "path": prefix,
            }
        )
        parent_id = key
    return nodes


def module_hierarchy(
    db: sqlite3.Connection,
    parent: str,
    *,
    view: MapView = MapView.HIERARCHY,
) -> tuple[MapLayout, list[tuple[str, str]]]:
    """Contents uses cursor paging. Only the hierarchy needs synthetic range nodes."""
    collapse_packages = view is MapView.CONTENTS
    narrowed = range_scope(parent)
    root = narrowed[0] if narrowed else parent
    kind, owner, name = scope_id(db, root)
    slim = is_slim(db)
    base, params = _scope_query(kind, owner, name, slim=slim)
    if slim:
        sql = f"SELECT {SLIM_ELEMENT_COLS} FROM ({base}) ORDER BY id"
        raw_rows = db.execute(sql, params).fetchall()
        scoped = [map_node(b) for b in element_bodies_json(db, raw_rows)]
    else:
        scoped = [
            map_node(r[0]) for r in db.execute(f"SELECT body FROM ({base}) ORDER BY id", params)
        ]
    if kind is not StructuralKind.COMPONENT and not scoped:
        raise ValueError("unknown map parent")
    parents = {item["parent"] for item in scoped}
    leaves = [node for node in scoped if node["id"] not in parents]
    nodes = [*hierarchy_groups(db, owner, leaves, {}), *leaves]
    if kind is StructuralKind.DIRECTORY:
        for node in nodes:
            if node["parent"] == owner:
                node["parent"] = root
    if (
        root == StructuralKind.SYSTEM
        and view is MapView.HIERARCHY
        and all(node["kind"] is StructuralKind.MODULE for node in scoped)
    ):
        items, groups, aliases = _observed_branch(root, nodes)
    else:
        items, groups, aliases = _grouped_branch(root, nodes, collapse_packages=collapse_packages)
    if collapse_packages:
        items.sort(
            key=lambda item: (
                item["kind"] is not StructuralKind.DIRECTORY,
                item["name"].lower(),
                item["id"],
            )
        )
    if narrowed:
        _, first, last = narrowed
        items = [item.copy() for item in items if first <= item["id"] <= last]
        if not items:
            raise ValueError("unknown map parent")
        for item in items:
            item["parent"] = parent
        visible = {item["id"] for item in items}
        aliases = [(group, member) for group, member in aliases if group in visible]
        groups = []
    module_total = (
        sum(_module_count(item) for item in items)
        if narrowed
        else sum(node["kind"] is StructuralKind.MODULE for node in scoped)
    )
    if view is MapView.HIERARCHY:
        items, aliases = _bound_branch(root, parent, items, aliases)
        if items and items[0]["kind"] is StructuralKind.FILE_GROUP:
            groups = []
    return {
        "parent": parent,
        # Echo the requested view so AD-3419 validation accepts collapsed package responses.
        "view": view,
        "module_overview": any(item["collapsed"] for item in items),
        "module_total": module_total,
        "items": items,
        "groups": groups,
        "total": len(items),
        "coarse": False,
        "scope_truncated": False,
    }, aliases


def scoped_module_filter(db: sqlite3.Connection, parent: str) -> tuple[str, list[str]]:
    """Select every scoped module, including the ones outside a flat overview."""
    params: tuple[str, ...]
    if range_scope(parent) is not None:
        layout, aliases = module_hierarchy(db, parent)
        seeds = [
            item["id"]
            for item in layout["items"]
            if item["kind"] in {StructuralKind.MODULE, StructuralKind.COMPONENT}
        ]
        seeds.extend(member for _, member in aliases)
        base = (
            "WITH RECURSIVE scope(id) AS (SELECT value FROM json_each(?) UNION "
            "SELECT element.id FROM element JOIN scope ON element.parent=scope.id "
            "WHERE element.kind IN ('component','module')) "
            "SELECT id,kind FROM element WHERE id IN (SELECT id FROM scope)"
        )
        params = (json.dumps(seeds),)
    else:
        kind, owner, name = scope_id(db, parent)
        base, params = _scope_query(kind, owner, name)
    return f"id IN (SELECT id FROM ({base}) WHERE kind='module')", list(params)


class ElementStatus(Enum):
    """Whether an element is known in the snapshot."""

    KNOWN = "known"
    UNKNOWN = "unknown"


def read_element_status(db: sqlite3.Connection, element: str) -> ElementStatus:
    """Check whether an element exists in the snapshot."""
    if (
        element == StructuralKind.SYSTEM
        or db.execute("SELECT 1 FROM element WHERE id=?", (element,)).fetchone()
    ):
        return ElementStatus.KNOWN
    if element.startswith("["):
        try:
            module_hierarchy(db, element)
        except ValueError:
            return ElementStatus.UNKNOWN
        return ElementStatus.KNOWN
    return ElementStatus.UNKNOWN
