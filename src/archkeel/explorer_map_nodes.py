# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Define the map node records and read one from a snapshot."""

import json
from collections.abc import Mapping
from typing import Literal, NotRequired, TypedDict, TypeGuard


class _PublicName(TypedDict):
    identity: str
    display_name: str


_MetricLevel = Literal["normal", "warning", "high", "critical", "unknown"]


class _Metric(TypedDict):
    count: int
    level: _MetricLevel
    lower_bound: bool


class _MapNode(TypedDict):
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
    physical_lines: NotRequired[_Metric]
    import_targets: NotRequired[_Metric]
    declared_interfaces: NotRequired[_Metric]
    collapsed: NotRequired[bool]
    open_target: NotRequired[str]
    has_children: NotRequired[bool]
    recorded_calls: NotRequired[int]
    unresolved_calls: NotRequired[int]
    responsibilities: NotRequired[list[str]]
    forbidden_responsibilities: NotRequired[list[str]]
    system_part: NotRequired[bool]
    part_ownership: NotRequired[str]
    language: NotRequired[str | None]
    languages: NotRequired[list[str]]
    language_unknown: NotRequired[bool]
    stub: NotRequired[bool]
    context: NotRequired[list["_MapNode"]]


class _MapLayout(TypedDict):
    """Visible map nodes and their read coverage."""

    parent: str
    view: str
    module_overview: bool
    module_total: int | None
    items: list[_MapNode]
    groups: list[_MapNode]
    total: int
    coarse: NotRequired[bool]
    scope_truncated: NotRequired[bool]


# The kinds of the contract and layout tree. Any other kind is a symbol: its record is the published
# Symbol of the frame schema and passes through unchanged.
_STRUCTURAL_KINDS = ("system", "part", "component", "module", "directory", "layer", "file_group")


def _published(row: Mapping[str, object], kind: type) -> dict[str, object]:
    """Keep the keys that `schema/studio-map-page.schema.json` names for this row type.

    A stored body can carry more keys for other operations. The map reply carries only the declared
    keys of a structural node or an edge, and a test equates the declared keys of each TypedDict
    with the schema.
    """
    if kind is _MapNode and row.get("kind") not in _STRUCTURAL_KINDS:
        return dict(row)
    keep = kind.__annotations__
    kept = {key: value for key, value in row.items() if key in keep}
    if isinstance(context := kept.get("context"), list):
        kept["context"] = [_published(node, kind) for node in context]
    return kept


def _display_group(node: _MapNode) -> bool:
    return node["kind"] in {"layer", "directory", "file_group"}


def _is_map_node(value: object) -> TypeGuard[_MapNode]:
    return (
        isinstance(value, dict)
        and all(isinstance(value.get(key), str) for key in ("id", "name", "kind", "parent"))
        and all(
            value.get(key) is None or isinstance(value[key], str)
            for key in ("path", "layer", "source")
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


def _map_node(body: str) -> _MapNode:
    value: object = json.loads(body)
    if not _is_map_node(value):
        raise ValueError("invalid map node in snapshot")
    return value
