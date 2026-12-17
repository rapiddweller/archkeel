# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Path constraints use the same Explorer publication as the live server."""

import json
import sqlite3
from pathlib import Path

import pytest

from archkeel.explorer.query.dispatch import populate
from archkeel.explorer.source.call_paths import ChangedLines, continued_definitions, paths
from archkeel.explorer.source.impact_git import EmptyHunk, FileChange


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
        "code_index": True,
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
    focused = paths(db, changes=[ChangedLines("main.py", ((3, 3),))], tests_only=True)
    mixed = paths(db, changes=[ChangedLines("main.py", ((1, 1), (3, 3)))])
    assert "changes_outside_recorded_definitions" in mixed["gaps"]
    db.close()
    if missing:
        assert not any(row["symbol"]["is_test"] for row in answer["items"])
        assert "unlinked_calls" in answer["gaps"]
        assert focused["items"] == [] and "unlinked_calls" in focused["gaps"]
    else:
        assert len(answer["items"]) == 4
        (test,) = [row for row in answer["items"] if row["symbol"]["is_test"]]
        assert test["symbol"]["part"] == "shell"
        assert focused["items"] == [test | {"changed_definition": answer["items"][0]["symbol"]}]
        assert len(test["calls"]) == 2
        connector = test["calls"][1]
        assert connector["connector"]["kind"] == "process"
        assert [ref["part"] for ref in connector["locations"]] == ["shell", "shell", "core"]


def test_large_change_prioritizes_test_paths(tmp_path: Path, monkeypatch) -> None:
    monkeypatch.setattr("archkeel.explorer.source.call_paths._MAX_PATHS", 2)
    db = sqlite3.connect(":memory:")
    names = ("aaa", "bbb", "test", "run")
    topology = {
        "observed_only": True,
        "code_index": True,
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
    focused = paths(db, changes=changes, tests_only=True)
    assert "path_budget" not in focused["gaps"]
    (test,) = focused["items"]
    assert test["symbol"]["is_test"]
    assert test["changed_definition"]["id"] == test["seed"]
    edited_test = paths(db, changes=[ChangedLines("test.py", ((2, 2),))], tests_only=True)
    assert edited_test["items"][0]["role"] == "seed"
    assert edited_test["items"][0]["calls"] == []
    # The candidate set cannot fit even the test definitions. The reverse
    # search must still find a caller outside the forward query's limit.
    db.execute("UPDATE element SET body=json_set(body,'$.is_test',1) WHERE id!=?", (test["seed"],))
    monkeypatch.setattr("archkeel.explorer.source.call_paths._MAX_EDGES", 1)
    limited = paths(db, changes=[changes[-1]], tests_only=True)
    assert limited["items"] == [test]
    assert "path_budget" in limited["gaps"]
    db.close()
    assert "path_budget" in answer["gaps"]
    seed, caller = answer["items"]
    assert seed["symbol"]["name"].endswith("run")
    assert caller["symbol"]["is_test"]
    assert caller["calls"][0]["callee"] == seed["symbol"]["id"]


def _gap_snapshot(tmp_path, span, neighbour=None):
    topology = {
        "observed_only": True,
        "code_index": True,
        "version": 1,
        "components": [],
        "modules": [],
        "edges": [],
        "explorer": [_part("shell", "test", "run")],
        "locations": {
            "test": {"path": "test.py", "line": 2, "end_line": 4},
            "site": {"path": "test.py", "line": 3, "end_line": 3},
            "run": {"path": "main.py", "line": 2, "end_line": span},
        },
    }
    if neighbour is not None:
        topology["explorer"][0]["symbols"].append(
            {
                "kind": "function",
                "id": "neighbor",
                "module": "app",
                "qualified_name": "app.neighbor",
                "evidence_ids": ["neighbor"],
            }
        )
        topology["locations"]["neighbor"] = {
            "path": "main.py",
            "line": neighbour,
            "end_line": neighbour + 1,
        }
    db = sqlite3.connect(":memory:")
    populate(db, topology, tmp_path)
    return db


@pytest.mark.parametrize("kind", ["insert", "delete", "replace", "add_function", "remove_function"])
def test_empty_hunks_only_continue_a_declaration_cut_by_the_other_side(tmp_path, kind):
    old, new = {
        "insert": (4, 5),
        "delete": (5, 4),
        "replace": (5, 5),
        "add_function": (4, 4),
        "remove_function": (4, 4),
    }[kind]
    before = _gap_snapshot(tmp_path, old, 5 if kind == "remove_function" else None)
    after = _gap_snapshot(tmp_path, new, 5 if kind == "add_function" else None)
    old_ranges = () if kind in ("insert", "add_function") else ((5, 5),)
    new_ranges = () if kind in ("delete", "remove_function") else ((5, 5),)
    diff = FileChange(
        "main.py",
        "main.py",
        old_ranges,
        new_ranges,
        "modified",
        () if old_ranges else (EmptyHunk(4, 5),),
        () if new_ranges else (EmptyHunk(4, 5),),
    )
    old_seeds, new_seeds = continued_definitions(before, after, [diff])
    result = []
    impacted_tests = []
    for db, spans, extra in ((before, old_ranges, old_seeds), (after, new_ranges, new_seeds)):
        found = paths(db, changes=[ChangedLines("main.py", spans)], continued=extra)
        result.append({row["symbol"]["name"] for row in found["items"] if row["role"] == "seed"})
        impacted_tests.append(
            {row["symbol"]["name"] for row in found["items"] if row["symbol"]["is_test"]}
        )
        db.close()
    assert (
        result
        == {
            "insert": [{"app.run"}, {"app.run"}],
            "delete": [{"app.run"}, {"app.run"}],
            "replace": [{"app.run"}, {"app.run"}],
            "add_function": [set(), {"app.neighbor"}],
            "remove_function": [{"app.neighbor"}, set()],
        }[kind]
    )
    expected_tests = {"app.test"} if kind in ("insert", "delete", "replace") else set()
    assert impacted_tests == [expected_tests, expected_tests]


@pytest.mark.parametrize("inbound", [True, False])
def test_direct_sites_keep_repeated_and_recursive_calls(tmp_path, inbound):
    db = _gap_snapshot(tmp_path, 4)
    caller, target = db.execute(
        "SELECT source,target FROM relation WHERE json_extract(body,'$.expression')='run'"
    ).fetchone()
    seed = target if inbound else caller
    db.execute(
        """INSERT INTO relation SELECT 'second',source,target,kind,
        json_set(body,'$.resolution','source_candidate','$.id','second',
        '$.binding',json('{"kind":"module"}'),'$.reason','written only','$.evidence[0].line',4)
        FROM relation WHERE source=? AND target=?""",
        (caller, target),
    )
    db.execute(
        """INSERT INTO relation SELECT 'recursive',?,?,kind,
        json_set(body,'$.source',?,'$.target',?,'$.id','recursive','$.evidence[0].line',5)
        FROM relation WHERE id='second'""",
        (seed, seed, seed, seed),
    )
    for depth in (1, 3):
        answer = paths(db, symbol=seed, inbound=inbound, depth=depth)
        steps = [step for item in answer["items"] for step in item["calls"]]
        assert sorted((s["locations"][0]["line"], s["resolution"]) for s in steps) == [
            (3, "resolved"),
            (4, "source_candidate"),
            (5, "source_candidate"),
        ]
        assert "source_only_paths" in answer["gaps"]
        assert [s.get("reason") for s in steps if s["resolution"] == "source_candidate"] == [
            "written only",
            "written only",
        ]
    db.close()


def test_resolved_path_wins_an_equal_length_tie(tmp_path):
    db = _gap_snapshot(tmp_path, 4)
    db.execute(
        """INSERT INTO relation SELECT 'aaa',source,target,kind,
        json_set(body,'$.resolution','source_candidate','$.id','aaa','$.binding',json('{}'))
        FROM relation WHERE kind='call' AND json_extract(body,'$.expression')='run'"""
    )
    assert db.execute("SELECT changes()").fetchone()[0] == 1
    answer = paths(db, changes=[ChangedLines("main.py", ((3, 3),))], tests_only=True)
    (test,) = answer["items"]
    (step,) = test["calls"]
    assert step["relation"] != "aaa"
    assert "source_only_paths" not in answer["gaps"]
    db.close()


def test_forward_budget_counts_parallel_edges(tmp_path, monkeypatch):
    from archkeel.explorer.source import call_paths as explorer_call_paths

    db = _gap_snapshot(tmp_path, 4)
    db.execute(
        """INSERT INTO relation SELECT 'duplicate',source,target,kind,body
        FROM relation WHERE kind='call' AND json_extract(body,'$.expression')='run'"""
    )
    assert db.execute("SELECT changes()").fetchone()[0] == 1
    monkeypatch.setattr(explorer_call_paths, "_MAX_EDGES", 3)
    # Both parallel calls and the cycle spend the budget. A node limit would exclude this seed.
    assert explorer_call_paths._test_candidates(db, ["outside"], True) == ["outside"]
    db.close()


def test_a_navigation_limitation_reaches_the_answer(tmp_path):
    db = sqlite3.connect(":memory:")
    failed = "Rust navigation failed: the worker stopped (signal: 6)"
    topology = {
        "observed_only": True,
        "code_index": True,
        "version": 1,
        "components": [],
        "modules": [],
        "edges": [],
        "explorer": [_part("core", "main", "other")],
        "locations": {"main": {"path": "main.py", "line": 2, "end_line": 4}},
        "coverage": [
            {"states": {"source_calls": "partial"}, "source_call_limitations": [failed]},
            {"states": {"source_calls": "complete"}},
        ],
    }
    populate(db, topology, tmp_path)
    # Each Explorer answer returns this stored coverage next to its items.
    stored = json.loads(db.execute("SELECT coverage FROM analysis").fetchone()[0])
    answer = paths(db, changes=[ChangedLines("main.py", ((3, 3),))])
    db.close()
    assert stored["call_coverage_limitations"] == [failed]
    assert "partial_or_unknown_call_coverage" in answer["gaps"]
