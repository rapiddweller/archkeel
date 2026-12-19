# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#2067: a topology that repeats an identity is refused, and the refusal names the identity."""

from __future__ import annotations

from pathlib import Path

import pytest

from archkeel.exchange.core_json import CoreError
from archkeel.exchange.core_topology import LIMITS, frame_topology
from archkeel.explorer.query.dispatch import query
from archkeel.explorer.snapshot.store import SnapshotIdentity
from store_fixture import populate, publish_snapshot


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
    frame["coverage"] = [{"part": "one"}, {"part": "two"}]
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
        [_edge("EDGE-1", 1) | {"part": None}],
    ],
)
def test_system_refuses_forged_or_duplicate_edge_parts(edges: list[dict[str, object]]) -> None:
    with pytest.raises(CoreError):
        frame_topology(_system_frame(edges), {})


def test_system_accepts_mixed_known_and_unknown_origin_without_guessing() -> None:
    topology = frame_topology(
        _system_frame(
            [
                _edge("EDGE-1", 1) | {"part": "one"},
                _edge("EDGE-2", 2),
            ]
        ),
        {},
    )
    assert topology is not None
    assert [(edge.id, edge.part, edge.count) for edge in topology.component_edges] == [
        ("EDGE-1", "one", 1),
        ("EDGE-2", None, 2),
    ]


def test_single_part_frame_refuses_a_system_edge_part() -> None:
    with pytest.raises(CoreError, match="edge part"):
        frame_topology(_frame([_edge("EDGE-1", 1) | {"part": "one"}]), {})


def test_legacy_system_edges_keep_unqualified_identity() -> None:
    topology = frame_topology(_system_frame([_edge("EDGE-1", 1)]), {})
    assert topology is not None
    assert topology.component_edges[0].part is None


def test_system_module_homonyms_keep_part_specific_relations(tmp_path: Path) -> None:
    frame = _system_frame([])
    topology_row = frame["topology"]
    assert isinstance(topology_row, dict)
    modules = [
        {
            "part": part,
            "name": name,
            "path": f"{part}/{name}.py",
            "fact_id": f"FILE-{part}-{name}",
            "evidence_id": f"LOC-{part}-{name}",
            "component": None,
            "ownership": "unowned",
            "language": "python",
        }
        for part in ("one", "two")
        for name in ("app", "service")
    ]
    edges = [
        dict(
            _edge("EDGE-1", 1),
            part=part,
            source="app",
            target="service",
            evidence=[{"path": f"{part}/app.py", "line": 1, "evidence_id": f"LOC-{part}-app"}],
            evidence_total=1,
        )
        for part in ("one", "two")
    ]
    topology_row.update(modules=modules, edges=edges)
    topology_row["total"].update(modules=4, edges=2)
    topology = frame_topology(frame, {})
    assert topology is not None
    assert [(m.part, m.fact_id) for m in topology.modules if m.name == "app"] == [
        ("one", "FILE-one-app"),
        ("two", "FILE-two-app"),
    ]
    assert topology.edges[0].evidence[0].evidence_id == "LOC-one-app"

    sites = [
        {
            "part": part,
            "imports": [
                {
                    "id": "SITE-same",
                    "source_module": "app",
                    "target_module": "service",
                    "source_file": {"kind": "observed", "id": f"FILE-{part}-app"},
                    "target_file": (
                        {"kind": "observed", "id": "FILE-one-service"}
                        if part == "one"
                        else {"kind": "ambiguous"}
                    ),
                    "resolution": "local",
                    "evidence_ids": [],
                }
            ],
        }
        for part in ("one", "two")
    ]
    snapshot = tmp_path / "system.sqlite"
    publish_snapshot(
        snapshot,
        SnapshotIdentity("rev", "contract", "tree"),
        lambda db: populate(
            db, dict(topology_row, system_part_ids=["one", "two"], explorer=sites), tmp_path
        ),
        "complete",
    )
    result = query(snapshot, tmp_path, "search", {"text": "app"})
    items = {item["part"]: item for item in result["items"]}
    assert set(items) == {"one", "two"}
    targets = query(snapshot, tmp_path, "search", {"text": "service"})["items"]
    for part, item in items.items():
        assert item["fact_id"] == f"FILE-{part}-app"
        relations = query(
            snapshot, tmp_path, "relations", {"element": item["id"], "kind": "import"}
        )["items"]
        assert [(row["part"], row["edge_id"]) for row in relations] == [(part, "EDGE-1")]
        target = next(row["id"] for row in targets if row["part"] == part)
        assert relations[0]["target"] == target
        imports = query(
            snapshot, tmp_path, "relations", {"element": item["id"], "kind": "import_site"}
        )["items"]
        assert [(row["part"], row["fact_id"], row["target"]) for row in imports] == [
            (part, "SITE-same", target if part == "one" else None)
        ]
        evidence = query(snapshot, tmp_path, "evidence", {"relation": relations[0]["id"]})
        assert [(row["part"], row["evidence_id"], row["path"]) for row in evidence["items"]] == [
            (part, f"LOC-{part}-app", f"{part}/app.py")
        ]
    bare = query(snapshot, tmp_path, "relations", {"element": "module:app"})
    assert bare["element_status"] == "unknown"
    assert bare["items"] == []

    modules[0]["part"] = "two"
    with pytest.raises(CoreError):
        frame_topology(frame, {})
    modules[0]["part"] = "one"
    edges[0].pop("part")
    with pytest.raises(CoreError):
        frame_topology(frame, {})
    edges[0]["part"] = "one"
    # The Core refuses a module name of two parts, so a name that only another part holds is a
    # local import of that part (6ab074ce9): the unique target is accepted.
    modules[1]["name"] = "local_service"
    assert frame_topology(frame, {}) is not None
    # A target name that two other parts hold has no single target: refused by name.
    coverage = frame["coverage"]
    assert isinstance(coverage, list)
    coverage.append({"part": "three"})
    modules.append(dict(modules[3], part="three", fact_id="FILE-three-service"))
    topology_row["total"]["modules"] = 5
    with pytest.raises(CoreError, match="module edge target is held by two parts"):
        frame_topology(frame, {})
    # A target that no part holds is refused by name.
    modules[3]["name"] = "elsewhere"
    modules[4]["name"] = "elsewhere"
    with pytest.raises(CoreError, match="module edge names no listed module"):
        frame_topology(frame, {})


def test_system_reads_mixed_module_parts_without_inventing_edge_part() -> None:
    frame = _system_frame([])
    row = frame["topology"]
    assert isinstance(row, dict)
    row["modules"] = [
        {
            "name": "a",
            "path": "a.py",
            "part": "one",
            "component": None,
            "ownership": "unowned",
            "language": "python",
        },
        {
            "name": "b",
            "path": "b.py",
            "component": None,
            "ownership": "unowned",
            "language": "python",
        },
    ]
    row["edges"] = [_edge("E", 1) | {"source": "a", "target": "b"}]
    row["total"].update(modules=2, edges=1)
    topology = frame_topology(frame, {})
    assert topology is not None
    assert [module.part for module in topology.modules] == ["one", None]
    assert topology.edges[0].part is None
    row["modules"][0]["part"] = "foreign"
    with pytest.raises(CoreError, match="module part"):
        frame_topology(frame, {})
