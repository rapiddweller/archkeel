# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Define the map node records and read one from a snapshot."""

import json
from collections.abc import Mapping
from enum import StrEnum
from typing import Literal, NotRequired, TypedDict, TypeGuard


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


def map_node(body: str) -> MapNode:
    """Read a map node from its stored JSON."""
    value: object = json.loads(body)
    if not _is_map_node(value):
        raise ValueError("invalid map node in snapshot")
    if (kind := structural_kind(value["kind"])) is not None:
        value["kind"] = kind
    return value
