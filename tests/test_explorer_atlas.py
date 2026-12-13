# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check Atlas against published SQLite snapshots."""

from pathlib import Path

from studio_dataset import publish, topology

from archkeel.explorer.snapshot.store import SnapshotIdentity, publish_snapshot
from archkeel.explorer_finding import Basis, Finding, Unknown, VerdictRows
from archkeel.explorer_queries import populate, query


def atlas_snapshot(root: Path, size: int = 2) -> Path:
    data = topology([], size, part=False)
    modules = [
        {"name": f"m{i}", "path": f"src/m{i}.py", "component": f"flat-{i % size}"}
        for i in range(size * size)
    ]
    lines = {row["path"]: 10 + (i * 73) % 540 for i, row in enumerate(modules) if i}
    data.update(
        complete=False,
        truncated=True,
        modules=modules,
        file_sizes={"python": {"lines": lines, "unreadable": []}},
        component_edges=[
            {
                "id": f"route-{i}",
                "source": f"flat-{i}",
                "target": f"flat-{i // 3}",
                "resolution": "resolved",
                "count": i + 2,
                "evidence_total": i + 2,
                "facts_truncated": True,
            }
            for i in range(1, size)
        ],
    )
    verdict = VerdictRows(
        "FAIL",
        1,
        1,
        0,
        "digest",
        {},
        tuple(
            Finding("WINDOWS-ACCEPTED", "site", f"src/m{i}.py:7", Basis.PROVEN, ())
            for i in range(1, len(modules), 11)
        ),
        (Unknown("coverage", "missing", "No evidence", "src/m2.py:3"),),
        {},
        access_conformance=tuple(
            {"source_component": "flat-1", "target_component": "flat-0", "verdict": status}
            for status in ("covered", "undecided")
        ),
    )
    path = root / "atlas.sqlite"
    publish_snapshot(
        path,
        SnapshotIdentity("rev", "contract", "tree"),
        lambda db: populate(db, data, root, verdict),
        "FAIL",
    )
    return path


def test_atlas_projection(tmp_path: Path) -> None:
    result = query(atlas_snapshot(tmp_path), tmp_path, "atlas", {})
    assert result["partial_scope"] and result["capped_evidence"]
    assert (
        result["total_violations"] == result["total_window_violations"] == result["total_gaps"] == 1
    )
    assert result["currents"] == [
        {
            "source": "component:flat-1",
            "target": "component:flat-0",
            "count": 3,
            "covered": 1,
            "undecided": 1,
        }
    ]
    assert result["components"][0] == {
        "id": "component:flat-0",
        "label": "flat-0",
        "part": None,
        "physical_lines": 156,
        "module_count": 2,
        "unmeasured_modules": 1,
    }
    assert result["modules"][0]["physical_lines"] is None
    assert result["modules"][1]["window_lines"] == [7]
    assert result["modules"][2]["gap_count"] == 1


def test_empty_discovery(tmp_path: Path) -> None:
    path = publish(tmp_path, topology([], 0), verified=False)
    result = query(path, tmp_path, "atlas", {})
    assert result["partial_scope"]
    assert result["modules"] == result["components"] == result["currents"] == []
    assert result["total_gaps"] is None and result["total_violations"] is None


def test_atlas_does_not_assign_an_ambiguous_path_twice(tmp_path: Path) -> None:
    data = topology([], 1, part=False)
    data.update(
        complete=True,
        truncated=False,
        modules=[
            {"name": name, "component": "flat-0", "path": "shared.py"}
            for name in ("first", "second")
        ],
    )
    verdict = VerdictRows(
        "FAIL",
        1,
        1,
        0,
        "digest",
        {},
        (Finding("WINDOWS-ACCEPTED", "site", "shared.py:5", Basis.PROVEN, ()),),
        (),
        {},
    )
    path = tmp_path / "ambiguous.sqlite"
    publish_snapshot(
        path,
        SnapshotIdentity("rev", "contract", "tree"),
        lambda db: populate(db, data, tmp_path, verdict),
        "FAIL",
    )
    result = query(path, tmp_path, "atlas", {})
    assert not result["partial_scope"] and not result["capped_evidence"]
    assert result["total_window_violations"] == 1
    assert [m["window_lines"] for m in result["modules"]] == [[], []]
