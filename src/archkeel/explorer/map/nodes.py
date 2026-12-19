# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Define the map node records and read one from a snapshot."""

import json
import sqlite3
from collections.abc import Mapping
from enum import StrEnum
from typing import Literal, NotRequired, TypedDict, TypeGuard

from ...delivery.words import readable
from ..records.locations import relation_evidence_items


class _PublicName(TypedDict):
    identity: str
    display_name: str


MetricLevel = Literal["normal", "warning", "high", "critical", "unknown"]


class Metric(TypedDict):
    """A measured count and its severity."""

    count: int
    level: MetricLevel
    lower_bound: bool


class MapNode(TypedDict):
    """A node in the projected map."""

    id: str
    name: str
    kind: str
    parent: str
    display_name: NotRequired[str]
    public: NotRequired[list[str]]
    public_names: NotRequired[list[_PublicName]]
    path: NotRequired[str | None]
    contract_path: NotRequired[str]
    layer: NotRequired[str | None]
    layer_group: NotRequired[str]
    layer_rank: NotRequired[int]
    planned: NotRequired[bool | list[str] | None]
    is_planned: NotRequired[bool]
    source: NotRequired[str | None]
    owner: NotRequired[str]
    module_count: NotRequired[int | None]
    physical_lines: NotRequired[Metric]
    import_targets: NotRequired[Metric]
    declared_interfaces: NotRequired[Metric]
    collapsed: NotRequired[bool]
    open_target: NotRequired[str]
    has_children: NotRequired[bool]
    recorded_calls: NotRequired[int]
    unresolved_calls: NotRequired[int]
    responsibilities: NotRequired[list[str]]
    forbidden_responsibilities: NotRequired[list[str]]
    system_part: NotRequired[bool]
    part: NotRequired[str | None]
    part_ownership: NotRequired[str]
    language: NotRequired[str | None]
    languages: NotRequired[list[str]]
    language_unknown: NotRequired[bool]
    stub: NotRequired[bool]
    context: NotRequired[list["MapNode"]]


class MapLayout(TypedDict):
    """Visible map nodes and their read coverage."""

    parent: str
    view: str
    module_overview: bool
    module_total: int | None
    items: list[MapNode]
    groups: list[MapNode]
    total: int
    coarse: NotRequired[bool]
    scope_truncated: NotRequired[bool]


class MapView(StrEnum):
    """The available map views."""

    COMPONENTS = "components"
    MODULES = "modules"
    HIERARCHY = "hierarchy"
    CONTENTS = "contents"


def read_map_view(value: str) -> MapView:
    """Read a map view or reject an invalid value."""
    try:
        return MapView(value)
    except ValueError:
        raise ValueError("invalid map view") from None


class StructuralKind(StrEnum):
    """The structural kinds shown on the map."""

    SYSTEM = "system"
    PART = "part"
    COMPONENT = "component"
    MODULE = "module"
    DIRECTORY = "directory"
    LAYER = "layer"
    FILE_GROUP = "file_group"


class RelationKind(StrEnum):
    """The relation kinds published in a snapshot."""

    CALL = "call"
    SOURCE_CALL = "source_call"
    IMPORT_SITE = "import_site"
    INFERRED_RECEIVER = "inferred_receiver"
    INTERFACE = "interface"
    IMPORT = "import"
    REQUIRES = "requires"


def read_relation_kind(kind: str) -> str:
    """Read a known relation kind or keep the published value."""
    try:
        return RelationKind(kind)
    except ValueError:
        return kind


def structural_kind(value: object) -> StructuralKind | None:
    """Read a known structural kind."""
    if not isinstance(value, str):
        return None
    try:
        return StructuralKind(value)
    except ValueError:
        # Symbol kinds belong to the published frame and pass through unchanged.
        return None


def publish_fields(row: Mapping[str, object], kind: type) -> dict[str, object]:
    """Keep the keys that `schema/studio-map-page.schema.json` names for this row type.

    A stored body can carry more keys for other operations. The map reply carries only the declared
    keys of a structural node or an edge, and a test equates the declared keys of each TypedDict
    with the schema.
    """
    if kind is MapNode and structural_kind(row.get("kind")) is None:
        return dict(row)
    keep = kind.__annotations__
    kept = {key: value for key, value in row.items() if key in keep}
    if isinstance(context := kept.get("context"), list):
        kept["context"] = [publish_fields(node, kind) for node in context]
    return kept


def display_group(node: MapNode) -> bool:
    """Check whether the node groups other nodes."""
    return structural_kind(node["kind"]) in {
        StructuralKind.LAYER,
        StructuralKind.DIRECTORY,
        StructuralKind.FILE_GROUP,
    }


def _is_map_node(value: object) -> TypeGuard[MapNode]:
    return (
        isinstance(value, dict)
        and all(isinstance(value.get(key), str) for key in ("id", "name", "kind", "parent"))
        and all(
            value.get(key) is None or isinstance(value[key], str)
            for key in ("path", "layer", "source", "part", "language")
        )
        and all(
            isinstance(value.get(key, ""), str)
            for key in ("owner", "open_target", "contract_path", "layer_group")
        )
        and all(
            isinstance(value.get(key, 0), int)
            for key in ("layer_rank", "module_count", "recorded_calls", "unresolved_calls")
        )
        and isinstance(value.get("collapsed", False), bool)
        and isinstance(value.get("is_planned", False), bool)
        and (
            value.get("planned") is None
            or isinstance(value["planned"], bool)
            or (
                isinstance(value["planned"], list)
                and all(isinstance(item, str) for item in value["planned"])
            )
        )
    )


ELEMENT_COLS = (
    "e.id, e.name, e.kind, e.parent, e.part, e.language, e.path, e.layer, l.ref_id, e.body"
)
ELEMENT_FROM = "element e LEFT JOIN location l ON l.loc_id=e.source_loc_id"
RELATION_COLS = (
    "r.id, r.source, r.target, r.kind, r.part, r.resolution, r.fact_id, r.edge_id, "
    "r.count, r.evidence_count, r.source_name, r.target_name, r.body"
)


def map_node_row(row: tuple[object, ...]) -> MapNode:
    """Build a map node directly from typed `element` columns and remaining `body`."""
    el_id, name, raw_kind, parent, part, language, path, layer, source_ref, raw_body = row
    value: dict[str, object] = json.loads(str(raw_body)) if raw_body else {}
    value.update(id=str(el_id), name=str(name), kind=str(raw_kind), parent=str(parent))
    for key, col in (
        ("part", part),
        ("language", language),
        ("path", path),
        ("layer", layer),
        ("source", source_ref),
    ):
        if col is not None:
            value[key] = str(col)
    if raw_kind == "module" and part is None:
        value.setdefault("part", None)
    if not _is_map_node(value):
        raise ValueError("invalid map node in snapshot")
    if (kind := structural_kind(value["kind"])) is not None:
        value["kind"] = kind
    return value


def attach_relation_evidence(db: sqlite3.Connection, edges: list[dict[str, object]]) -> None:
    """Hydrate `evidence` on edge dicts with one batched `relation_evidence` query."""
    ids = [str(edge["id"]) for edge in edges if isinstance(edge.get("id"), str)]
    if not ids:
        return
    by_rel = relation_evidence_items(db, ids)
    for edge in edges:
        rel_id = edge.get("id")
        if isinstance(rel_id, str) and (items := by_rel.get(rel_id)):
            edge["evidence"] = items
            ev_ids = [
                str(item["evidence_id"])
                for item in items
                if isinstance(item.get("evidence_id"), str)
            ]
            if ev_ids and "evidence_ids" not in edge:
                edge["evidence_ids"] = ev_ids


def map_edge_row(row: tuple[object, ...], normalize_kind: object = None) -> dict[str, object]:
    """Build a map edge dict directly from typed `relation` columns and remaining `body`."""
    (
        rel_id,
        source,
        target,
        raw_kind,
        part,
        resolution,
        fact_id,
        edge_id,
        count,
        evidence_count,
        source_name,
        target_name,
        raw_body,
    ) = row
    value: dict[str, object] = json.loads(str(raw_body)) if raw_body else {}
    kind = str(raw_kind)
    value.update(
        id=str(rel_id),
        source=str(source),
        target=str(target) if target is not None else None,
        kind=normalize_kind(kind) if callable(normalize_kind) else kind,
        resolution=str(resolution or ""),
    )
    for key, col in (
        ("part", part),
        ("fact_id", fact_id),
        ("edge_id", edge_id),
    ):
        if col is not None:
            value[key] = str(col)
    if count is not None:
        value["count"] = int(count) if isinstance(count, int) else count
    if evidence_count is not None:
        value["evidence_total"] = (
            int(evidence_count) if isinstance(evidence_count, int) else evidence_count
        )
    if isinstance(source_name, str):
        value["source_name"] = readable(source_name)
    if isinstance(target_name, str):
        value["target_name"] = readable(target_name)
    return value
