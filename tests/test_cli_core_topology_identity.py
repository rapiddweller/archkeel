# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#2067: a topology that repeats an identity is refused, and the refusal names the identity."""

from __future__ import annotations

import pytest

from archkeel.cli.core_json import CoreError
from archkeel.cli.core_topology import LIMITS, frame_topology


def _edge(edge_id: str, count: int) -> dict[str, object]:
    return {
        "id": edge_id,
        "source": "COMP-A",
        "target": "COMP-B",
        "resolution": "resolved",
        "count": count,
        "evidence": [],
        "evidence_total": 0,
        "rules": [],
    }


def _frame(edges: list[dict[str, object]]) -> dict[str, object]:
    components = [
        {
            "id": name,
            "name": name,
            "parent": None,
            "packages": [],
            "exact_modules": [],
            "planned": False,
            "layer": None,
            "public": [],
            "responsibilities": [],
            "forbidden_responsibilities": [],
            "planned_public": [],
        }
        for name in ("COMP-A", "COMP-B")
    ]
    topology = {
        "version": 1,
        "complete": True,
        "truncated": False,
        "gaps": [],
        "budgets": dict(LIMITS),
        "total": {
            "components": len(components),
            "modules": 0,
            "edges": 0,
            "component_edges": len(edges),
            "evidence_per_edge": 0,
            "requires": 0,
            "layers": 0,
        },
        "components": components,
        "modules": [],
        "edges": [],
        "component_edges": edges,
        "requires": [],
        "layers": [],
    }
    return {"topology": topology, "scope": "complete"}


def test_a_repeated_component_edge_is_refused_with_its_list_and_id() -> None:
    frame = _frame([_edge("EDGE-1", 2), _edge("EDGE-2", 1), _edge("EDGE-1", 3)])
    with pytest.raises(CoreError, match="repeated identity in component_edges: EDGE-1"):
        frame_topology(frame, {})


def test_distinct_identities_are_read() -> None:
    topology = frame_topology(_frame([_edge("EDGE-1", 2), _edge("EDGE-2", 1)]), {})
    assert topology is not None
    assert [edge.id for edge in topology.component_edges] == ["EDGE-1", "EDGE-2"]


def test_an_unowned_label_is_not_a_component_endpoint() -> None:
    edge = _edge("EDGE-1", 1)
    edge["source"] = "unowned"
    with pytest.raises(CoreError, match="component edge names no listed component"):
        frame_topology(_frame([edge]), {})


def _system_frame(edges: list[dict[str, object]]) -> dict[str, object]:
    frame = _frame(edges)
    frame["system"] = {"parts": [{"id": "one"}, {"id": "two"}]}
    return frame


@pytest.mark.parametrize("level", ["edges", "component_edges"])
def test_system_edges_keep_identity_and_part(level: str) -> None:
    frame = _system_frame(
        [
            _edge("EDGE-1", 1) | {"part": "one"},
            _edge("EDGE-1", 1) | {"part": "two"},
        ]
    )
    if level == "edges":
        topology_row = frame["topology"]
        assert isinstance(topology_row, dict)
        topology_row["modules"] = [
            {
                "name": name,
                "path": name,
                "component": None,
                "ownership": "unowned",
                "language": "rust",
            }
            for name in ("COMP-A", "COMP-B")
        ]
        topology_row["edges"] = topology_row["component_edges"]
        topology_row["component_edges"] = []
        total = topology_row["total"]
        assert isinstance(total, dict)
        total.update(modules=2, edges=2, component_edges=0)
    topology = frame_topology(frame, {})
    assert topology is not None
    edges = topology.edges if level == "edges" else topology.component_edges
    assert [(edge.id, edge.part) for edge in edges] == [
        ("EDGE-1", "one"),
        ("EDGE-1", "two"),
    ]


@pytest.mark.parametrize(
    "edges",
    [
        [_edge("EDGE-1", 1) | {"part": "one"}, _edge("EDGE-1", 1) | {"part": "one"}],
        [_edge("EDGE-1", 1) | {"part": "other"}],
        [_edge("EDGE-1", 1) | {"part": "one"}, _edge("EDGE-2", 1)],
        [_edge("EDGE-1", 1) | {"part": None}],
    ],
)
def test_system_refuses_forged_or_duplicate_edge_parts(edges: list[dict[str, object]]) -> None:
    with pytest.raises(CoreError):
        frame_topology(_system_frame(edges), {})


def test_single_part_frame_refuses_a_system_edge_part() -> None:
    with pytest.raises(CoreError, match="edge part"):
        frame_topology(_frame([_edge("EDGE-1", 1) | {"part": "one"}]), {})


def test_legacy_system_edges_keep_unqualified_identity() -> None:
    topology = frame_topology(_system_frame([_edge("EDGE-1", 1)]), {})
    assert topology is not None
    assert topology.component_edges[0].part is None
