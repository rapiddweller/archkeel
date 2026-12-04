# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Classify projected relations for a map without changing their evidence."""

from enum import StrEnum
from typing import NotRequired, TypedDict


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
        elif target not in inside and edge["resolution"] in {"external", "builtin"}:
            kind = _ScopeClass.EXTERNAL
        elif target not in inside and target not in outside:
            kind = _ScopeClass.UNTARGETED
        elif source in inside and target in inside:
            kind = _ScopeClass.INTERNAL
        else:
            kind = _ScopeClass.BOUNDARY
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
