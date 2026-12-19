# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Classify projected relations for a map without changing their evidence."""

import json
import sqlite3
from collections.abc import Mapping
from enum import StrEnum
from typing import NotRequired, TypedDict

from ...delivery.words import readable
from ..records.definitions import definition_evidence
from ..records.locations import Direction, Row
from ..records.ownership import owned_elements
from ..records.rows import OPEN_MODULE, ImportResolution, import_resolution
from ..verification.finding import dict_list, str_list
from .hierarchy import directory_chain, range_scope, scope_id
from .layers import layer_of
from .nodes import (
    ELEMENT_COLS,
    ELEMENT_FROM,
    MapLayout,
    MapNode,
    StructuralKind,
    map_node_row,
)
from .relation_publish import RelationKind


def _display_names(node: MapNode) -> None:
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


def _scope_chain(db: sqlite3.Connection, parent: str) -> list[MapNode]:
    narrowed = range_scope(parent)
    key = narrowed[0] if narrowed else parent
    dir_nodes: list[MapNode] = []
    if key.startswith("["):
        kind, key, name = scope_id(db, key)
        if kind is StructuralKind.DIRECTORY:
            dir_nodes = directory_chain(db, key, name)
            for node in dir_nodes:
                _display_names(node)
    chain = []
    seen = set()
    while key and key not in seen:
        row = db.execute(
            f"SELECT {ELEMENT_COLS} FROM {ELEMENT_FROM} WHERE e.id=?", (key,)
        ).fetchone()
        if row is None:
            break
        node = map_node_row(row)
        _display_names(node)
        chain.append(node)
        seen.add(key)
        key = node["parent"]
    return chain[::-1] + dir_nodes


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


class ScopedEdge(_MapEdge, _RelationPresentation):
    """A map relation with its scope and presentation."""


class _RelationCounts(TypedDict):
    drawn: int
    underlying: int
    not_drawn: int


def _origin(edge: _MapEdge) -> _Origin:
    if edge["kind"] in {RelationKind.REQUIRES, RelationKind.INTERFACE}:
        return _Origin.DECLARED
    if edge["kind"] in {
        RelationKind.CALL,
        RelationKind.SOURCE_CALL,
        RelationKind.IMPORT,
        RelationKind.IMPORT_SITE,
        RelationKind.INFERRED_RECEIVER,
    }:
        return _Origin.STATIC
    # The current collector records static sites. It does not record runtime traces.
    return _Origin.UNKNOWN


def boundary_stubs(
    db: sqlite3.Connection,
    layout: MapLayout,
    endpoints: set[str],
    orders: dict[str, list[str]],
) -> list[MapNode]:
    """Read outside endpoints and their context for the map."""
    inside = {item["id"] for item in [*layout["items"], *layout["groups"]]} | {layout["parent"]}
    candidates = endpoints - inside
    if not candidates:
        return []
    rows = db.execute(
        "WITH RECURSIVE context(id) AS (SELECT value FROM json_each(?) UNION "
        "SELECT element.parent FROM context JOIN element USING(id)) "
        f"SELECT {ELEMENT_COLS} FROM context JOIN element e ON e.id=context.id "
        "LEFT JOIN location l ON l.loc_id=e.source_loc_id",
        (json.dumps(sorted(candidates)),),
    )
    nodes = {node["id"]: node for node in (map_node_row(row) for row in rows)}
    for node in list(nodes.values()):
        if node["kind"] is not StructuralKind.COMPONENT:
            continue
        layer = layer_of(db, orders, node["parent"], node)
        if layer is not None:
            nodes[layer["id"]] = layer
            node["layer_group"] = layer["id"]
            if "layer_rank" in layer:
                node["layer_rank"] = layer["layer_rank"]
    result = []
    for key in sorted(candidates & nodes.keys()):
        stub = nodes[key].copy()
        context: list[MapNode] = []
        seen = {key}
        owner = stub.get("layer_group", stub["parent"])
        while owner in nodes and owner not in seen:
            node = nodes[owner]
            item: MapNode = {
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


def classify_edges(
    edges: list[_MapEdge], visible: set[str], parent: str, outside: set[str]
) -> tuple[list[ScopedEdge], dict[_ScopeClass, _RelationCounts]]:
    """Classify map relations and count them by scope."""
    inside = visible | {parent}
    endpoints = visible | outside
    # In a component diagram, the owner itself can provide or require a contract.
    # Its identity and card come from the scope chain, never from a guessed stub.
    show_owner = parent.startswith("component:") and any(
        key.startswith("component:") for key in visible
    )
    classified: list[ScopedEdge] = []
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
        elif target.partition(":")[0] == OPEN_MODULE and import_resolution(edge["resolution"]) in {
            ImportResolution.EXTERNAL,
            ImportResolution.BUILTIN,
        }:
            kind = _ScopeClass.EXTERNAL
        else:
            kind = _ScopeClass.UNTARGETED
        drawn = (
            kind in {_ScopeClass.INTERNAL, _ScopeClass.BOUNDARY}
            and source != target
            and (
                source in endpoints
                or (show_owner and source == parent and edge["kind"] is RelationKind.REQUIRES)
            )
            and (
                target in endpoints
                or (show_owner and target == parent and edge["kind"] is RelationKind.REQUIRES)
            )
        )
        classified.append({**edge, "scope_class": kind, "origin": _origin(edge), "drawn": drawn})
        weight = edge.get("count", 1)
        counts[kind]["drawn"] += int(drawn)
        counts[kind]["underlying"] += weight
        counts[kind]["not_drawn"] += 0 if drawn else weight
    return classified, counts


_PLANNED_NOTE = "No sufficient definition evidence; absence of observation is not absence."


def scope_clauses(
    consumer: str,
    provider: str,
    component: str,
    direction: Direction | None,
    scope_only: bool,
    src_expr: str,
    dst_expr: str,
    comp_expr: str,
) -> tuple[list[str], list[str]]:
    """Build SQL filter clauses for consumer/provider/component/direction/scope_only."""
    clauses, params = list[str](), list[str]()
    if consumer:
        clauses.append(f"{src_expr}=?")
        params.append(consumer)
    if provider:
        clauses.append(f"{dst_expr}=?")
        params.append(provider)
    if component and not consumer and not provider:
        if scope_only:
            clauses.append(f"({src_expr}=? AND ({dst_expr}=? OR {dst_expr} IS NULL))")
            params.extend((component, component))
        elif direction is Direction.OUTBOUND:
            clauses.append(f"{src_expr}=?")
            params.append(component)
        elif direction is Direction.INBOUND:
            clauses.append(f"{dst_expr}=?")
            params.append(component)
        else:
            clauses.append(comp_expr)
            params.extend((component, component) if comp_expr.count("?") == 2 else (component,))
    return clauses, params


def collect_grants(
    db: sqlite3.Connection,
    docs: Mapping[str, Row],
    consumer: str,
    provider: str,
    component: str,
    direction: Direction | None,
    scope_only: bool,
) -> list[Row]:
    """Read scoped `requires` grants with operations, type bindings, and member uses."""
    extra, params = scope_clauses(
        consumer,
        provider,
        component,
        direction,
        scope_only,
        "source_name",
        "target_name",
        "(source_name=? OR target_name=?)",
    )
    where = " AND ".join(["kind='requires'", *extra])
    grants: list[Row] = []
    for rel_id, source_name, target_name, raw in db.execute(
        f"SELECT id, source_name, target_name, body FROM relation WHERE {where} ORDER BY id",
        params,
    ):
        body: Row = json.loads(raw) if raw else {}
        src, dst = str(source_name or ""), str(target_name or "")
        declared = (
            next(
                (r for r in dict_list(docs[src].get("requires")) if r.get("component") == dst),
                {},
            )
            if src in docs
            else {}
        )
        uses = body.get("uses", declared.get("uses"))
        grants.append(
            {
                "id": str(rel_id),
                "consumer": src,
                "provider": dst,
                "declaration": f"component:{src}#requires.{dst}",
                "granted_operations": str_list(body.get("granted_operations")),
                "through": str_list(body.get("through")),
                "type_bindings": str_list(body.get("type_bindings")),
                "types": str_list(declared.get("types")),
                "uses": list(uses) if isinstance(uses, list) else [],
                "rationale": body.get("rationale"),
                "decided_by": body.get("decided_by"),
                "lifecycle": body.get("lifecycle"),
                "obligation": body.get("obligation"),
                "imports": body.get("imports"),
            }
        )
    return grants


def _has_observed_impl(db: sqlite3.Connection, binding: str, component: str) -> bool | None:
    return definition_evidence(db, binding, component)[0]


def collect_planned(
    db: sqlite3.Connection,
    comp_bodies: Mapping[str, Row],
    docs: Mapping[str, Row],
    grants: list[Row],
    consumer: str,
    provider: str,
    component: str,
    direction: Direction | None,
    has_scan: bool,
) -> list[Row]:
    """Collect planned operations/grants in scope lacking observed implementation evidence."""
    target = provider or (component if direction is not Direction.OUTBOUND else "")
    targets = {target} if target else set()
    if not targets:
        targets = {str(g["provider"]) for g in grants if g.get("provider")}
        if not targets and not consumer and not component:
            targets = {str(b.get("name") or "") for b in comp_bodies.values()}
    op_names: dict[tuple[str, str], tuple[str, str]] = {}
    for grant in grants:
        dst = str(grant.get("provider") or "")
        for gop, thr in zip(
            str_list(grant.get("granted_operations")),
            str_list(grant.get("through")),
            strict=False,
        ):
            iface, _, op = gop.partition(".")
            op_names[(dst, thr)] = (iface, op or gop)
    seen: set[tuple[str, str]] = set()
    planned: list[Row] = []
    for cid, body in sorted(comp_bodies.items()):
        cname = str(body.get("name") or cid.removeprefix("component:"))
        if targets and cname not in targets:
            continue
        raw_planned = str_list(body.get("planned_public")) or str_list(body.get("planned"))
        for iface_row in dict_list(docs.get(cname, {}).get("provides")):
            iid = str(iface_row.get("id") or "")
            for op_row in dict_list(iface_row.get("operations")):
                if op_row.get("lifecycle") == "planned":
                    bind = str(op_row.get("binding") or f"{cname}.{iid}:{op_row.get('name')}")
                    op_names[(cname, bind)] = (iid, str(op_row.get("name") or ""))
                    if bind not in raw_planned:
                        raw_planned.append(bind)
        for entry in raw_planned:
            if (cname, entry) in seen:
                continue
            seen.add((cname, entry))
            observed = _has_observed_impl(db, entry, cid) if has_scan else None
            if observed is True:
                continue
            iid, op_name = op_names.get((cname, entry), ("", entry.rpartition(":")[2] or entry))
            decl = (
                f"component:{cname}#provides.{iid}.{op_name}"
                if iid
                else f"component:{cname}#planned"
            )
            planned.append(
                {
                    "component": cname,
                    "provider": cname,
                    "interface": iid or None,
                    "operation": op_name,
                    "binding": entry,
                    "declaration": decl,
                    "lifecycle": "planned",
                    "condition": "planned_unobserved",
                    "observed_implementation": observed,
                    "absence_is_not_proof_of_absence": True,
                    "note": _PLANNED_NOTE,
                }
            )
    for grant in grants:
        if grant.get("lifecycle") != "planned":
            continue
        bind = ",".join(str_list(grant.get("through"))) or str(grant["declaration"])
        if (str(grant["provider"]), bind) in seen:
            continue
        seen.add((str(grant["provider"]), bind))
        planned.append(
            {
                "component": grant["provider"],
                "consumer": grant["consumer"],
                "provider": grant["provider"],
                "interface": None,
                "operation": ",".join(str_list(grant.get("granted_operations"))) or None,
                "binding": bind,
                "declaration": grant["declaration"],
                "lifecycle": "planned",
                "condition": "planned_unobserved",
                "observed_implementation": False if has_scan else None,
                "absence_is_not_proof_of_absence": True,
                "note": _PLANNED_NOTE,
            }
        )
    return planned


def component_boundary(
    db: sqlite3.Connection,
    comp_ids_by_name: Mapping[str, list[str]],
    component: str,
    has_scan: bool,
    drawn_count: int,
) -> Row | None:
    """Summarize internal, cross-component, grant, and outside-view counts for one component."""
    if not component:
        return None
    seeds = comp_ids_by_name.get(component, [])
    in_g = db.execute(
        "SELECT count(*) FROM relation WHERE kind='requires' AND target_name=?",
        (component,),
    ).fetchone()[0]
    out_g = db.execute(
        "SELECT count(*) FROM relation WHERE kind='requires' AND source_name=?",
        (component,),
    ).fetchone()[0]
    if not has_scan or not seeds:
        return {
            "component": component,
            "internal_relationships": None,
            "cross_component_relationships": None,
            "inbound_grants": int(in_g),
            "outbound_grants": int(out_g),
            "outside_view_relationships": None,
        }
    owned = owned_elements(db, seeds)
    owned_json = json.dumps(sorted(owned))
    site_where = "kind IN ('import_site','inferred_receiver','call','source_call')"
    rows = db.execute(
        f"SELECT source,target,resolution FROM relation WHERE {site_where} "
        "AND (source IN (SELECT value FROM json_each(?)) "
        "OR target IN (SELECT value FROM json_each(?)))",
        (owned_json, owned_json),
    ).fetchall()
    if not rows:
        rows = db.execute(
            "SELECT source,target,resolution FROM relation "
            "WHERE kind='import' AND source LIKE 'module:%' "
            "AND (source IN (SELECT value FROM json_each(?)) "
            "OR target IN (SELECT value FROM json_each(?)))",
            (owned_json, owned_json),
        ).fetchall()
    internal = cross = 0
    for src, dst, res in rows:
        if src in owned and dst in owned:
            internal += 1
        elif dst is not None and res in {"resolved", "local"}:
            cross += 1
    return {
        "component": component,
        "internal_relationships": internal,
        "cross_component_relationships": cross,
        "inbound_grants": int(in_g),
        "outbound_grants": int(out_g),
        "outside_view_relationships": max(0, len(rows) - drawn_count),
    }
