# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Path constraints use the same Explorer publication as the live server."""

import json
import sqlite3
from pathlib import Path

import pytest
from store_fixture import populate

from archkeel.explorer.source.call_paths import (
    ChangedLines,
    continued_definitions,
    inventory,
    paths,
)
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


def _call(db, key, source, target, loc, *, candidate: bool = False):
    resolution = "source_candidate" if candidate else "resolved"
    body = {"binding": {"kind": "module"}, "reason": "written only"} if candidate else {}
    db.execute(
        "INSERT INTO relation(id,source,target,kind,part,resolution,loc_id,evidence_count,body) "
        "VALUES (?,?,?,'call','shell',?,?,1,?)",
        (key, source, target, resolution, loc, json.dumps(body)),
    )
    db.execute(
        "INSERT INTO relation_evidence(relation_id,seq,loc_id,part) VALUES (?,0,?,'shell')",
        (key, loc),
    )


def _gap_snapshot(schemas, span, neighbour=None):
    base_schema, code_schema = schemas
    db = sqlite3.connect(":memory:")
    db.executescript(base_schema)
    with sqlite3.connect(":memory:") as code:
        code.executescript(code_schema)
        db.execute("ATTACH ':memory:' AS code")
        db.deserialize(code.serialize(), name="code")
    db.execute(
        "INSERT INTO code.code_coverage"
        "(singleton,test_definitions,unlinked_calls,source_candidates) VALUES (1,1,0,0)"
    )
    db.execute(
        "INSERT INTO coverage_part(part,state_source,state_windows,state_source_calls,calls_count) "
        "VALUES ('shell','complete','complete','complete',2)"
    )
    db.executemany(
        "INSERT INTO source_file(file_id,path) VALUES (?,?)", [(1, "test.py"), (2, "main.py")]
    )
    db.executemany(
        "INSERT INTO location(loc_id,ref_id,file_id,line,end_line) VALUES (?,?,?,?,?)",
        [
            (1, "test", 1, 2, 4),
            (2, "run", 2, 2, span),
            (3, "site", 1, 3, 3),
            (4, "second", 1, 4, 4),
            (5, "recursive", 1, 5, 5),
        ],
    )
    db.executemany(
        "INSERT INTO element(id,name,kind,parent,part,source_loc_id,is_test,body) "
        "VALUES (?,?,'function','app','shell',?,?,'{}')",
        [("test", "app.test", 1, 1), ("run", "app.run", 2, 0)],
    )
    if neighbour is not None:
        db.execute(
            "INSERT INTO location(loc_id,ref_id,file_id,line,end_line) VALUES (6,'neighbor',2,?,?)",
            (neighbour, neighbour + 1),
        )
        db.execute(
            "INSERT INTO element(id,name,kind,parent,part,source_loc_id,body) "
            "VALUES ('neighbor','app.neighbor','function','app','shell',6,'{}')"
        )
    _call(db, "test-run", "test", "run", 3)
    _call(db, "run-test", "run", "test", 3)
    return db


@pytest.mark.parametrize("kind", ["insert", "delete", "replace", "add_function", "remove_function"])
def test_empty_hunks_only_continue_a_declaration_cut_by_the_other_side(native_schemas, kind):
    old, new = {
        "insert": (4, 5),
        "delete": (5, 4),
        "replace": (5, 5),
        "add_function": (4, 4),
        "remove_function": (4, 4),
    }[kind]
    before = _gap_snapshot(native_schemas, old, 5 if kind == "remove_function" else None)
    after = _gap_snapshot(native_schemas, new, 5 if kind == "add_function" else None)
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
def test_direct_sites_keep_repeated_and_recursive_calls(native_schemas, inbound):
    db = _gap_snapshot(native_schemas, 4)
    seed = "run" if inbound else "test"
    _call(db, "second", "test", "run", 4, candidate=True)
    _call(db, "recursive", seed, seed, 5, candidate=True)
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


def test_resolved_path_wins_an_equal_length_tie(native_schemas):
    db = _gap_snapshot(native_schemas, 4)
    _call(db, "aaa", "test", "run", 3, candidate=True)
    answer = paths(db, changes=[ChangedLines("main.py", ((3, 3),))], tests_only=True)
    (test,) = answer["items"]
    (step,) = test["calls"]
    assert step["relation"] != "aaa"
    assert "source_only_paths" not in answer["gaps"]
    db.close()


def test_forward_budget_counts_parallel_edges(native_schemas, monkeypatch):
    from archkeel.explorer.source import call_paths as explorer_call_paths

    db = _gap_snapshot(native_schemas, 4)
    _call(db, "duplicate", "test", "run", 3)
    monkeypatch.setattr(explorer_call_paths, "_MAX_EDGES", 3)
    # Both parallel calls and the cycle spend the budget. A node limit would exclude this seed.
    assert explorer_call_paths._test_candidates(db, ["outside"], True) == ["outside"]
    db.close()


def test_a_navigation_limitation_reaches_the_answer(native_schemas):
    db = _gap_snapshot(native_schemas, 4)
    failed = "Rust navigation failed: the worker stopped (signal: 6)"
    db.execute(
        "UPDATE code.code_coverage SET call_coverage_partial=1,call_coverage_limitations_json=?",
        (json.dumps([failed]),),
    )
    (stored,) = db.execute(
        "SELECT call_coverage_limitations_json FROM code.code_coverage"
    ).fetchone()
    answer = paths(db, changes=[ChangedLines("main.py", ((3, 3),))])
    db.close()
    assert json.loads(stored) == [failed]
    assert "partial_or_unknown_call_coverage" in answer["gaps"]


def test_call_inventory_uses_code_measurements_per_part(native_schemas):
    db = _gap_snapshot(native_schemas, 4)
    db.execute("UPDATE coverage_part SET calls_count=NULL")
    db.execute(
        "INSERT INTO code.code_file(path,part,status,calls) VALUES ('main.py','shell','indexed',0)"
    )
    db.execute("INSERT INTO code.code_file(path,part,status) VALUES ('doc','shell','excluded')")
    gaps: set[str] = set()
    assert inventory(db, gaps)["parts"] == 1
    assert "missing_call_inventory" not in gaps
    db.execute("INSERT INTO code.code_file(path,part,status) VALUES ('other.py','shell','partial')")
    inventory(db, gaps)
    assert "missing_call_inventory" in gaps
    db.close()


def test_code_coverage_retains_each_unlocated_base_gap_once(native_schemas):
    db = _gap_snapshot(native_schemas, 4)
    db.executemany(
        "INSERT INTO collection_gap(seq,id,part,kind,reason,evidence_json) "
        "VALUES (?,?,'shell','collection_gap',?,'[]')",
        [(1, "a", "compiler unavailable"), (2, "b", "shared")],
    )
    db.execute(
        "INSERT INTO code.code_file_gap(seq,part,kind,reason,body) "
        "VALUES (0,'shell','collection_gap','shared',?)",
        (json.dumps({"id": "b"}),),
    )
    answer = inventory(db, set())
    assert answer["collection_gaps_total"] == 2
    assert {gap["id"] for gap in answer["collection_gaps"]} == {"a", "b"}
    db.close()
