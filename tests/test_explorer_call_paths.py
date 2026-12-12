# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Path constraints use the same Explorer publication as the live server."""

import sqlite3
from pathlib import Path

import pytest

from archkeel.explorer_call_paths import ChangedLines, paths
from archkeel.explorer_queries import populate


def _part(part, own, target):
    return {
        "part": part,
        "language": "python",
        "files": [],
        "symbols": [
            {
                "kind": "function",
                "id": name,
                "module": "app",
                "qualified_name": f"app.{name}",
                "evidence_ids": [name],
                "is_test": name == "test",
            }
            for name in (own, target)
        ],
        "calls": [
            {
                "id": "cycle" + name,
                "source_definition_id": name,
                "target_definition_id": other,
                "status": "resolved",
                "expression": other,
                "targets": [other],
                "evidence_ids": ["site"],
            }
            for name, other in ((own, target), (target, own))
        ],
    }


@pytest.mark.parametrize("missing", ["", "launch", "main", "import"])
def test_connector_evidence_cycle_and_qualified_targets(tmp_path: Path, missing: str) -> None:
    db = sqlite3.connect(":memory:")
    locations = {
        key: {"path": f"{key}.py", "line": 2, "end_line": 4}
        for key in ["test", "run", "import", "launch", "main", "other", "site"]
        if key != missing
    }
    bridge = {
        "kind": "process",
        "state": "measured",
        "source_part": "shell",
        "source_definition_id": "run",
        "call_evidence": "launch",
        "import_evidence": "import",
        "binding": {"part": "core"},
        "target": {"part": "core", "definition_id": "main", "definition_evidence": "main"},
    }
    topology = {
        "observed_only": True,
        "version": 1,
        "components": [],
        "modules": [],
        "edges": [],
        "explorer": [_part("shell", "test", "run"), _part("core", "main", "other")],
        "locations": locations,
        "connectors": [bridge],
    }
    populate(db, topology, tmp_path)
    answer = paths(db, changes=[ChangedLines("main.py", ((3, 3),))])
    mixed = paths(db, changes=[ChangedLines("main.py", ((1, 1), (3, 3)))])
    assert "changes_outside_recorded_definitions" in mixed["gaps"]
    db.close()
    if missing:
        assert not any(row["symbol"]["is_test"] for row in answer["items"])
        assert "unlinked_calls" in answer["gaps"]
    else:
        assert len(answer["items"]) == 4
        (test,) = [row for row in answer["items"] if row["symbol"]["is_test"]]
        assert test["symbol"]["part"] == "shell"
        assert len(test["calls"]) == 2
        connector = test["calls"][1]
        assert connector["connector"]["kind"] == "process"
        assert [ref["part"] for ref in connector["locations"]] == ["shell", "shell", "core"]


def test_large_change_prioritizes_test_paths(tmp_path: Path, monkeypatch) -> None:
    monkeypatch.setattr("archkeel.explorer_call_paths._MAX_PATHS", 2)
    db = sqlite3.connect(":memory:")
    names = ("aaa", "bbb", "test", "run")
    topology = {
        "observed_only": True,
        "version": 1,
        "components": [],
        "modules": [],
        "edges": [],
        "explorer": [_part("a", "aaa", "bbb"), _part("z", "test", "run")],
        "locations": {k: {"path": f"{k}.py", "line": 2} for k in (*names, "site")},
    }
    populate(db, topology, tmp_path)
    changes = [ChangedLines(f"{k}.py", ((2, 2),)) for k in names if k != "test"]
    answer = paths(db, changes=changes)
    db.close()
    assert "path_budget" in answer["gaps"]
    seed, caller = answer["items"]
    assert seed["symbol"]["name"].endswith("run")
    assert caller["symbol"]["is_test"]
    assert caller["calls"][0]["callee"] == seed["symbol"]["id"]
