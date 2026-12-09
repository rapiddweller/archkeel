# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Classify projected relations for a map without changing their evidence."""

import json
import sqlite3
from enum import StrEnum
from typing import NotRequired, TypedDict

from .cli.core_words import readable
from .explorer_hierarchy import _range_scope, _scope_id
from .explorer_layers import _layer_of
from .explorer_map_nodes import _map_node, _MapLayout, _MapNode
from .explorer_records import _OPEN_MODULE


def _display_names(node: _MapNode) -> None:
    if "display_name" not in node:
        node["display_name"] = readable(node["name"])
    public = node.get("public")
    if isinstance(public, list):
        node["public_names"] = [
            {"identity": name, "display_name": readable(name)}
            for name in dict.fromkeys(value for value in public if isinstance(value, str))
        ]
    for ancestor in node.get("context", []):
        _display_names(ancestor)


def _scope_chain(db: sqlite3.Connection, parent: str) -> list[_MapNode]:
    narrowed = _range_scope(parent)
    key = narrowed[0] if narrowed else parent
    if key.startswith("["):
        _, key, _ = _scope_id(db, key)
    chain = []
    seen = set()
    while key and key not in seen:
        row = db.execute("SELECT body FROM element WHERE id=?", (key,)).fetchone()
        if row is None:
            break
        node = _map_node(row[0])
        _display_names(node)
        chain.append(node)
        seen.add(key)
        key = node["parent"]
    return chain[::-1]


class _ScopeClass(StrEnum):
    INTERNAL = "internal"
    BOUNDARY = "boundary"
    EXTERNAL = "external"
    UNTARGETED = "untargeted"


class _Origin(StrEnum):
    DECLARED = "declared"
    STATIC = "observed_static"
    RUNTIME = "runtime_observed"
    UNKNOWN = "unknown"


class _MapEdge(TypedDict):
    id: str
    source: str
    target: str | None
    kind: str
    resolution: str
    relation_id: NotRequired[str]
    aggregate_id: NotRequired[str]
    count: NotRequired[int]
    aggregate: NotRequired[bool]
    target_name: NotRequired[str | None]
    source_name: NotRequired[str | None]
    evidence: NotRequired[list[dict[str, object]]]
    evidence_total: NotRequired[int]
    evidence_ids: NotRequired[list[str]]
    rationale: NotRequired[str]
    through: NotRequired[list[str]]
    granted_operations: NotRequired[list[str]]
    type_bindings: NotRequired[list[str]]
    reason: NotRequired[str | None]
    title: NotRequired[str]
    expression: NotRequired[str]
    evidence_class: NotRequired[str]
    fact_id: NotRequired[str]
    declaration: NotRequired[str]
    binding: NotRequired[str]
    binding_import_id: NotRequired[str | None]
    reexport_chain: NotRequired[list[str]]
    route_complete: NotRequired[bool]
    published_as: NotRequired[str]
    candidate_count: NotRequired[int | None]
    candidates_truncated: NotRequired[bool]
    schema: NotRequired[str]
    provenance: NotRequired[str | dict[str, object]]
    source_file: NotRequired[dict[str, str]]


class _RelationPresentation(TypedDict):
    scope_class: _ScopeClass
    origin: _Origin
    drawn: bool


class _ScopedEdge(_MapEdge, _RelationPresentation):
    pass


class _RelationCounts(TypedDict):
    drawn: int
    underlying: int
    not_drawn: int


def _origin(edge: _MapEdge) -> _Origin:
    if edge["kind"] in {"requires", "interface"}:
        return _Origin.DECLARED
    if edge["kind"] in {"call", "source_call", "import", "import_site", "inferred_receiver"}:
        return _Origin.STATIC
    # The current collector records static sites. It does not record runtime traces.
    return _Origin.UNKNOWN


def _boundary_stubs(
    db: sqlite3.Connection,
    layout: _MapLayout,
    endpoints: set[str],
    orders: dict[str, list[str]],
) -> list[_MapNode]:
    inside = {item["id"] for item in [*layout["items"], *layout["groups"]]} | {layout["parent"]}
    candidates = endpoints - inside
    if not candidates:
        return []
    rows = db.execute(
        "WITH RECURSIVE context(id) AS (SELECT value FROM json_each(?) UNION "
        "SELECT element.parent FROM context JOIN element USING(id)) "
        "SELECT body FROM context JOIN element USING(id)",
        (json.dumps(sorted(candidates)),),
    )
    nodes = {node["id"]: node for node in (_map_node(body) for (body,) in rows)}
    for node in list(nodes.values()):
        if node["kind"] != "component":
            continue
        layer = _layer_of(db, orders, node["parent"], node)
        if layer is not None:
            nodes[layer["id"]] = layer
            node["layer_group"] = layer["id"]
            if "layer_rank" in layer:
                node["layer_rank"] = layer["layer_rank"]
    result = []
    for key in sorted(candidates & nodes.keys()):
        stub = nodes[key].copy()
        context: list[_MapNode] = []
        seen = {key}
        owner = stub.get("layer_group", stub["parent"])
        while owner in nodes and owner not in seen:
            node = nodes[owner]
            item: _MapNode = {
                "id": node["id"],
                "name": node["name"],
                "kind": node["kind"],
                "parent": node["parent"],
                "source": node.get("source"),
                "language": node.get("language"),
            }
            if "layer_rank" in node:
                item["layer_rank"] = node["layer_rank"]
            context.append(item)
            seen.add(owner)
            owner = node.get("layer_group", node["parent"])
        stub["stub"] = True
        stub["context"] = context[::-1]
        result.append(stub)
    return result


def _classify(
    edges: list[_MapEdge], visible: set[str], parent: str, outside: set[str]
) -> tuple[list[_ScopedEdge], dict[_ScopeClass, _RelationCounts]]:
    inside = visible | {parent}
    endpoints = visible | outside
    classified: list[_ScopedEdge] = []
    counts: dict[_ScopeClass, _RelationCounts] = {
        kind: {"drawn": 0, "underlying": 0, "not_drawn": 0} for kind in _ScopeClass
    }
    for edge in edges:
        source, target = edge["source"], edge["target"]
        if target is None:
            kind = _ScopeClass.UNTARGETED
        elif source in inside and target in inside:
            kind = _ScopeClass.INTERNAL
        elif target in inside or target in outside:
            kind = _ScopeClass.BOUNDARY
        elif target.partition(":")[0] == _OPEN_MODULE and edge["resolution"] in {
            "external",
            "builtin",
        }:
            kind = _ScopeClass.EXTERNAL
        else:
            kind = _ScopeClass.UNTARGETED
        drawn = (
            kind in {_ScopeClass.INTERNAL, _ScopeClass.BOUNDARY}
            and source != target
            and source in endpoints
            and target in endpoints
        )
        classified.append({**edge, "scope_class": kind, "origin": _origin(edge), "drawn": drawn})
        weight = edge.get("count", 1)
        counts[kind]["drawn"] += int(drawn)
        counts[kind]["underlying"] += weight
        counts[kind]["not_drawn"] += 0 if drawn else weight
    return classified, counts
