# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Path constraints use the same Explorer publication as the live server."""

import json
import sqlite3

import pytest

from archkeel.explorer.source.call_paths import (
    ChangedLines,
    continued_definitions,
    inventory,
    paths,
)
from archkeel.explorer.source.impact_git import EmptyHunk, FileChange

_TEST = "definition:test"
_RUN = "definition:run"


def _cycles(schemas, pairs, missing=""):
    db = _call_db(schemas)
    for index, name in enumerate(("site", "launch", "import"), 1):
        if name != missing:
            _location(db, index, name)
    for index, (part, own, target) in enumerate(pairs):
        for offset, (name, other) in enumerate(((own, target), (target, own))):
            loc = 4 + 2 * index + offset
            if name != missing:
                _location(db, loc, name)
            db.execute(
                "INSERT INTO element(id,name,kind,parent,part,source_loc_id,is_test,body) "
                "VALUES (?,?,'function','app',?,?,?,'{}')",
                (
                    f"definition:{name}",
                    f"app.{name}",
                    part,
                    None if name == missing else loc,
                    name == "test",
                ),
            )
            _call(db, "cycle" + name, f"definition:{name}", f"definition:{other}", 1, part=part)
    return db


def _location(db, loc, name):
    db.execute("INSERT INTO source_file(file_id,path) VALUES (?,?)", (loc, f"{name}.py"))
    db.execute(
        "INSERT INTO location(loc_id,ref_id,file_id,line,end_line) VALUES (?,?,?,2,4)",
        (loc, name, loc),
    )


@pytest.mark.parametrize("missing", ["", "launch", "main", "import"])
def test_connector_evidence_cycle_and_qualified_targets(native_schemas, missing: str) -> None:
    db = _cycles(native_schemas, [("shell", "test", "run"), ("core", "main", "other")], missing)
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
    sites = [
        (2, "shell", "call_evidence", "launch"),
        (3, "shell", "import_evidence", "import"),
        (6, "core", "definition_evidence", "main"),
    ]
    db.execute(
        "INSERT INTO relation(id,source,target,kind,part,resolution,evidence_count,body) "
        "VALUES ('bridge',?,?,'call','shell',?,?,?)",
        (
            _RUN,
            None if missing else "definition:main",
            "unresolved" if missing else "resolved",
            2 if missing else 3,
            json.dumps({"connector": bridge}),
        ),
    )
    for seq, (loc, part, role, name) in enumerate(sites):
        if name != missing:
            db.execute(
                "INSERT INTO relation_evidence VALUES ('bridge',?,?,?,?,?)",
                (seq, loc, role, part, name),
            )
    if missing:
        db.execute("UPDATE code.code_coverage SET unlinked_calls=1")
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


def test_large_change_prioritizes_test_paths(native_schemas, monkeypatch) -> None:
    monkeypatch.setattr("archkeel.explorer.source.call_paths._MAX_PATHS", 2)
    names = ("aaa", "bbb", "test", "run")
    db = _cycles(native_schemas, [("a", "aaa", "bbb"), ("z", "test", "run")])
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
    db.execute("UPDATE element SET is_test=1 WHERE id!=?", (test["seed"],))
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


def _call(db, key, source, target, loc, *, candidate: bool = False, part="shell"):
    resolution = "source_candidate" if candidate else "resolved"
    body = {"binding": {"kind": "module"}, "reason": "written only"} if candidate else {}
    db.execute(
        "INSERT INTO relation(id,source,target,kind,part,resolution,loc_id,evidence_count,body) "
        "VALUES (?,?,?,'call',?,?,?,1,?)",
        (key, source, target, part, resolution, loc, json.dumps(body)),
    )
    db.execute(
        "INSERT INTO relation_evidence(relation_id,seq,loc_id,part) VALUES (?,0,?,?)",
        (key, loc, part),
    )


def _call_db(schemas):
    base_schema, code_schema = schemas
    db = sqlite3.connect(":memory:")
    db.executescript(base_schema)
    with sqlite3.connect(":memory:") as code:
        code.executescript(code_schema)
        db.execute("ATTACH ':memory:' AS code")
        db.deserialize(code.serialize(), name="code")
    db.execute(
        "INSERT INTO code.code_coverage"
        "(singleton,test_definitions,unlinked_calls,source_candidates,statically_resolved_calls) "
        "VALUES (1,1,0,0,0)"
    )
    return db


def test_repeated_traversals_keep_query_gaps_local(native_schemas) -> None:
    db = _cycles(native_schemas, [("shell", "test", "run")])
    observed: set[str] = set()
    coverage = inventory(db, observed)
    summary = coverage, frozenset(observed)
    missing = paths(db, symbol="missing", summary=summary)
    valid = paths(db, symbol=_RUN, summary=summary)
    assert "missing_definition_evidence" in missing["gaps"]
    assert "missing_definition_evidence" not in valid["gaps"]
    assert any(row["symbol"]["id"] == _TEST for row in valid["items"])
    db.close()


@pytest.mark.parametrize("module", ["module:app", 'module@["shell","app"]'])
def test_module_context_is_not_a_caller(native_schemas, module: str) -> None:
    db = _cycles(native_schemas, [("shell", "test", "run")])
    db.execute(
        "INSERT INTO element(id,name,kind,parent,part,source_loc_id,body) "
        "VALUES (?, 'app', 'module', 'project', 'shell', 1, '{}')",
        (module,),
    )
    _call(db, "without-caller", module, _RUN, 2, candidate=True)
    result = paths(db, symbol=_RUN, inbound=True, depth=1)
    assert "missing_caller" in result["gaps"]
    assert [row["symbol"]["id"] for row in result["items"] if row["calls"]] == [_TEST]
    requested = paths(db, symbol=module)
    assert requested["items"] == [] and "missing_definition_evidence" in requested["gaps"]
    db.close()


@pytest.mark.parametrize("layer", ["base", "code"])
@pytest.mark.parametrize("names", [("app.test", "app.run"), (None, None)])
def test_call_paths_keep_names_from_relation_columns(native_schemas, layer: str, names) -> None:
    db = _gap_snapshot(native_schemas, 4)
    db.execute(
        "UPDATE relation SET source_name=?, target_name=?, body=? WHERE id='test-run'",
        (*names, json.dumps({"source_name": "stale", "target_name": "stale"})),
    )
    if layer == "code":
        # Both stores have location 3. Only Code knows the site of this replacement.
        db.execute("INSERT INTO code.source_file(file_id,path) VALUES (1,'other.py')")
        db.execute("INSERT INTO code.location VALUES (3,'replacement',1,27,NULL,NULL)")
        db.execute("INSERT INTO code.code_relation SELECT * FROM relation WHERE id='test-run'")
        db.execute(
            "INSERT INTO code.code_relation_evidence SELECT * FROM relation_evidence "
            "WHERE relation_id='test-run'"
        )
        db.execute("INSERT INTO code.code_superseded_relation(id) VALUES ('test-run')")
    answer = paths(db, changes=[ChangedLines("main.py", ((3, 3),))], tests_only=True)
    (caller,) = answer["items"]
    (step,) = caller["calls"]
    assert (step["caller_name"], step["callee_name"]) == names
    assert (step["caller"], step["callee"], step["resolution"]) == (_TEST, _RUN, "resolved")
    (location,) = step["locations"]
    expected = ("other.py", 27, "replacement") if layer == "code" else ("test.py", 3, "site")
    assert (location["path"], location["line"], location["reference"]) == expected
    db.close()


def _gap_snapshot(schemas, span, neighbour=None):
    db = _call_db(schemas)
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
        [(_TEST, "app.test", 1, 1), (_RUN, "app.run", 2, 0)],
    )
    if neighbour is not None:
        db.execute(
            "INSERT INTO location(loc_id,ref_id,file_id,line,end_line) VALUES (6,'neighbor',2,?,?)",
            (neighbour, neighbour + 1),
        )
        db.execute(
            "INSERT INTO element(id,name,kind,parent,part,source_loc_id,body) "
            "VALUES ('definition:neighbor','app.neighbor','function','app','shell',6,'{}')"
        )
    _call(db, "test-run", _TEST, _RUN, 3)
    _call(db, "run-test", _RUN, _TEST, 3)
    return db


def test_module_anchor_does_not_cover_changes_outside_definitions(native_schemas):
    db = _gap_snapshot(native_schemas, 4)
    db.execute("INSERT INTO location VALUES (6,'module',2,1,1,NULL)")
    db.execute(
        "INSERT INTO element(id,name,kind,parent,part,source_loc_id,body) "
        "VALUES (?, 'main','module','system','shell',6,'{}')",
        ('module@["shell","main"]',),
    )
    first = ChangedLines("main.py", ((1, 1),))
    result = paths(db, changes=[first])
    assert result["items"] == []
    assert "changes_outside_recorded_definitions" in result["gaps"]
    # A real declaration can share the anchor's line.
    db.execute("UPDATE location SET line=1 WHERE ref_id='run'")
    result = paths(db, changes=[first])
    assert "changes_outside_recorded_definitions" not in result["gaps"]
    assert [item["symbol"]["id"] for item in result["items"] if item["role"] == "seed"] == [_RUN]
    db.close()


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
    seed = _RUN if inbound else _TEST
    _call(db, "second", _TEST, _RUN, 4, candidate=True)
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
    _call(db, "aaa", _TEST, _RUN, 3, candidate=True)
    answer = paths(db, changes=[ChangedLines("main.py", ((3, 3),))], tests_only=True)
    (test,) = answer["items"]
    (step,) = test["calls"]
    assert step["relation"] != "aaa"
    assert "source_only_paths" not in answer["gaps"]
    db.close()


def test_forward_budget_counts_parallel_edges(native_schemas, monkeypatch):
    from archkeel.explorer.source import call_paths as explorer_call_paths

    db = _gap_snapshot(native_schemas, 4)
    _call(db, "duplicate", _TEST, _RUN, 3)
    monkeypatch.setattr(explorer_call_paths, "_MAX_EDGES", 3)
    # Both parallel calls and the cycle spend the budget. A node limit would exclude this seed.
    assert explorer_call_paths._test_candidates(db, ["outside"], True) == ["outside"]
    db.close()


def test_a_navigation_limitation_reaches_the_answer(native_schemas):
    db = _gap_snapshot(native_schemas, 4)
    limits = [
        {"part": "shell", "reason": "Rust navigation failed: the worker stopped (signal: 6)"},
        {"part": None, "reason": "Rust standard library sources are missing"},
    ]
    db.execute(
        "UPDATE code.code_coverage SET call_coverage_partial=1,call_coverage_limitations_json=?",
        (json.dumps(limits),),
    )
    answer = paths(db, changes=[ChangedLines("main.py", ((3, 3),))])
    db.close()
    assert answer["coverage"]["call_coverage_limitations"] == limits
    assert answer["coverage"]["call_coverage_limitations_total"] == 2
    assert answer["coverage"]["call_coverage_limitations_truncated"] is False
    assert "partial_or_unknown_call_coverage" in answer["gaps"]


def test_a_part_without_call_evidence_comes_first_and_makes_the_coverage_partial(native_schemas):
    db = _gap_snapshot(native_schemas, 4)
    recorded = [{"part": "shell", "reason": "a type alias names itself"}] * 60
    db.execute(
        "UPDATE code.code_coverage SET call_coverage_partial=0,call_coverage_limitations_json=?",
        (json.dumps(recorded),),
    )
    limit = (
        "web/tsconfig.json: The TypeScript project web/tsconfig.json produces 64.1 MiB of "
        "index data. The limit is 64 MiB, so ArchKeel shows no callers for this project. "
        "Scan a smaller TypeScript project to see its callers."
    )
    db.executemany(
        "INSERT INTO code.code_file_gap(seq,part,kind,reason,body) VALUES (?,?,?,?,'{}')",
        [
            *((n, "shell", "collection_gap", "x" * 90) for n in range(40)),
            (40, "web", "project_gap", limit),
            (41, "tools", "project_gap", "y" * 4096),
        ],
    )
    db.execute(
        "INSERT INTO code.code_file(path,part,status,source_calls_state) "
        "VALUES ('a.dart','app','partial','unsupported'),('b.dart','app','partial','unsupported')"
    )
    answer = paths(db, symbol=_RUN)
    db.close()
    coverage = answer["coverage"]
    web, tools, app, *rest = coverage["call_coverage_limitations"]
    assert web == {"part": "web", "reason": limit}
    assert tools == {"part": "tools", "reason": "y" * 300 + "…"}
    reason = "the collector does not link calls to their targets: unsupported"
    assert app == {"part": "app", "reason": reason}
    assert rest and coverage["call_coverage_limitations_total"] == 63
    assert coverage["call_coverage_limitations_truncated"] is True
    assert coverage["collection_gaps"][0]["reason"] == limit
    assert coverage["collection_gaps"][1] == {
        "id": None,
        "part": "tools",
        "kind": "project_gap",
        "reason": "y" * 300,
        "reason_truncated": True,
        "evidence": [],
    }
    assert coverage["collection_gaps_total"] == 42
    assert coverage["collection_gaps_truncated"] is True
    assert "partial_or_unknown_call_coverage" in answer["gaps"]


def test_missing_name_keeps_project_gaps_beside_name_hits(native_schemas, tmp_path):
    import hashlib

    from archkeel.explorer.source.call_evidence import DefinitionQuery
    from archkeel.explorer.source.collection_gaps import missing_name

    source = b"def needle():\n    pass\n"
    (tmp_path / "a.py").write_bytes(source)
    digest = hashlib.sha256(source).hexdigest()
    db = _gap_snapshot(native_schemas, 4)
    db.execute(
        "INSERT INTO code.code_file(path,part,status,digest) VALUES ('a.py','web','partial',?)",
        (digest,),
    )
    db.execute(
        "INSERT INTO code.code_file_gap(seq,part,kind,reason,body) "
        "VALUES (0,'web','project_gap','64 MiB limit',?)",
        (json.dumps({"id": None, "subjects": ["tsconfig.json"]}),),
    )
    db.execute(
        "INSERT INTO code.code_file_gap(seq,part,kind,reason,path,line,end_line,body) "
        "VALUES (1,'web','collection_gap','parse err','a.py',1,2,?)",
        (json.dumps({"id": "G1"}),),
    )
    answer, notes = missing_name(db, tmp_path, DefinitionQuery(text="needle"))
    db.close()
    assert "name_in_code_with_gaps" in notes
    assert answer["collection_gaps"][0]["kind"] == "project_gap"
    assert any(g.get("id") == "G1" for g in answer["collection_gaps"])
    assert answer["collection_gaps_total"] == 2
    assert answer["collection_gaps_truncated"] is False


def test_missing_name_single_budget_pass_keeps_smaller_hit_after_project_gaps(
    native_schemas, tmp_path
):
    import hashlib

    from archkeel.explorer.source.call_evidence import DefinitionQuery
    from archkeel.explorer.source.collection_gaps import missing_name

    source = b"\n".join(b"def needle(): pass" for _ in range(12)) + b"\n"
    (tmp_path / "a.py").write_bytes(source)
    digest = hashlib.sha256(source).hexdigest()
    db = _gap_snapshot(native_schemas, 4)
    db.execute(
        "INSERT INTO code.code_file(path,part,status,digest) VALUES ('a.py','web','partial',?)",
        (digest,),
    )
    for seq in range(4):
        db.execute(
            "INSERT INTO code.code_file_gap(seq,part,kind,reason,body) "
            "VALUES (?,'web','project_gap',?,?)",
            (seq, f"p{seq}-" + "p" * 240, json.dumps({"id": None, "subjects": ["tsconfig.json"]})),
        )
    # Long-span hit A ranks first and alone fits 2048 bytes, but exceeds space left after projects.
    db.execute(
        "INSERT INTO code.code_file_gap(seq,part,kind,reason,path,line,end_line,body) "
        "VALUES (10,'web','collection_gap',?,'a.py',1,10,?)",
        ("a" * 1600, json.dumps({"id": "GA"})),
    )
    # Shorter hit B was dropped by a separate first pass, yet fits beside all project gaps.
    db.execute(
        "INSERT INTO code.code_file_gap(seq,part,kind,reason,path,line,end_line,body) "
        "VALUES (11,'web','collection_gap',?,'a.py',11,12,?)",
        ("b" * 200, json.dumps({"id": "GB"})),
    )
    answer, notes = missing_name(db, tmp_path, DefinitionQuery(text="needle"))
    db.close()
    assert "name_in_code_with_gaps" in notes
    kinds = [g["kind"] for g in answer["collection_gaps"]]
    assert kinds.count("project_gap") == 4
    ids = [g.get("id") for g in answer["collection_gaps"]]
    assert "GA" not in ids
    assert "GB" in ids
    assert answer["collection_gaps_total"] == 6
    assert answer["collection_gaps_truncated"] is True


def test_an_omitted_navigation_reason_still_counts(native_schemas):
    db = _gap_snapshot(native_schemas, 4)
    db.execute(
        "UPDATE code.code_coverage SET call_coverage_partial=1,call_coverage_limitations_json=?",
        (json.dumps([{"part": "shell", "reason": "x" * 4096}]),),
    )
    coverage = inventory(db, set())
    db.close()
    assert coverage["call_coverage_limitations"] == []
    assert coverage["call_coverage_limitations_total"] == 1
    assert coverage["call_coverage_limitations_truncated"] is True


def test_call_inventory_uses_code_measurements_per_part(native_schemas):
    db = _gap_snapshot(native_schemas, 4)
    db.execute("UPDATE coverage_part SET calls_count=NULL")
    db.execute(
        "INSERT INTO code.code_file(path,part,status,calls) VALUES ('main.py','shell','indexed',0)"
    )
    db.execute("INSERT INTO code.code_file(path,part,status) VALUES ('doc','shell','excluded')")
    db.execute(
        "INSERT INTO verification_summary(kind,mode,status,exit_code,rules_violated,"
        "unknown_rules,findings_count,gaps_count,count_pass,count_fail,count_unknown,"
        "count_conditional_pass,complete,truncated) "
        "VALUES ('verification','current','pass',0,0,0,0,0,0,0,0,0,1,0)"
    )
    gaps: set[str] = set()
    assert inventory(db, gaps)["parts"] == 1
    assert not gaps
    db.execute("UPDATE verification_summary SET complete=0,truncated=1")
    inventory(db, gaps)
    assert not gaps
    db.execute("INSERT INTO code.code_file(path,part,status) VALUES ('other.py','shell','partial')")
    inventory(db, gaps)
    assert gaps == {"missing_call_inventory", "incomplete_or_unknown_inventory"}
    db.close()


def test_code_coverage_counts_only_the_code_scan_gaps(native_schemas):
    db = _gap_snapshot(native_schemas, 4)
    db.executemany(
        "INSERT INTO collection_gap(seq,id,part,kind,reason,evidence_json) "
        "VALUES (?,?,'shell','collection_gap',?,'[]')",
        [(1, "a", "production proof unavailable"), (2, "b", "shared")],
    )
    db.execute(
        "INSERT INTO code.code_file_gap(seq,part,kind,reason,body) "
        "VALUES (0,'shell','collection_gap','shared',?)",
        (json.dumps({"id": "b"}),),
    )
    answer = inventory(db, set())
    assert answer["collection_gaps_total"] == 1
    assert {gap["id"] for gap in answer["collection_gaps"]} == {"b"}
    db.close()


def test_missing_caller_and_evidence_sites_keep_provenance(native_schemas) -> None:
    db = _gap_snapshot(native_schemas, 4)
    # Clean baseline: complete inventory with test definitions and resolved calls -> absence_proven.
    db.execute(
        "INSERT INTO code.code_file(path,part,status,calls) VALUES ('test.py','shell','complete',1)"
    )
    clean = paths(db, symbol=_RUN, inbound=True, depth=1)
    assert clean["gaps"] == []
    assert clean["absence_proven"] is True
    assert clean["coverage"]["call_coverage_partial"] is False
    assert "missing_caller_sites" not in clean
    assert "missing_evidence_sites" not in clean

    # Module-level and empty-source missing callers keep site details and never enter items.
    for rel_id, src, expr in [
        ("mod-1", "module:app", "run()"),
        ("empty-1", "", "run()"),
        ("mod-2", "module:app", "run(2)"),
        ("mod-3", "module:app", "run(3)"),
        ("mod-4", "module:app", "run(4)"),
        ("mod-5", "module:app", "run(5)"),
    ]:
        db.execute(
            "INSERT INTO relation(id,source,target,kind,part,resolution,body) "
            "VALUES (?,?,?,'call','shell','resolved',?)",
            (rel_id, src, _RUN, json.dumps({"expression": expr})),
        )
        db.execute(
            "INSERT INTO relation_evidence(relation_id,seq,role,part,loc_id) "
            "VALUES (?,0,'site','shell',3)",
            (rel_id,),
        )
    # One call with origin_evidence_incomplete -> missing_path_evidence site detail.
    db.execute(
        "INSERT INTO relation(id,source,target,kind,part,resolution,body) "
        "VALUES ('incomplete',?,?,'call','shell','resolved',?)",
        (_TEST, _RUN, json.dumps({"expression": "run()", "origin_evidence_incomplete": True})),
    )
    db.execute(
        "INSERT INTO relation_evidence(relation_id,seq,role,part,loc_id) "
        "VALUES ('incomplete',0,'site','shell',4)"
    )
    # One call without any location evidence -> missing_site_evidence.
    db.execute(
        "INSERT INTO relation(id,source,target,kind,part,resolution,body) "
        "VALUES ('no-loc',?,?,'call','shell','resolved',?)",
        (_TEST, _RUN, json.dumps({"expression": "run()"})),
    )

    answer = paths(db, symbol=_RUN, inbound=True, depth=1)
    assert answer["absence_proven"] is False
    assert {"missing_caller", "missing_path_evidence"} <= set(answer["gaps"])
    assert [row["symbol"]["id"] for row in answer["items"] if row["calls"]] == [_TEST]
    assert answer["missing_caller_sites_total"] == 6
    assert answer["missing_caller_sites_truncated"] is True
    assert len(answer["missing_caller_sites"]) == 5
    by_rel = {row["relation"]: row for row in answer["missing_caller_sites"]}
    assert by_rel["empty-1"]["reason"] == "missing_caller_id"
    assert by_rel["empty-1"]["source_key"] == ""
    assert by_rel["empty-1"]["expression"] == "run()"
    assert by_rel["mod-1"]["reason"] == "module_level"
    assert by_rel["mod-1"]["source_key"] == "module:app"
    assert by_rel["mod-1"]["locations"][0]["line"] == 3
    assert answer["missing_evidence_sites_total"] == 2
    assert answer["missing_evidence_sites_truncated"] is False
    ev_by_rel = {row["relation"]: row for row in answer["missing_evidence_sites"]}
    assert ev_by_rel["incomplete"]["reason"] == "origin_evidence_incomplete"
    assert ev_by_rel["no-loc"]["reason"] == "missing_site_evidence"

    # Partial call coverage marks call_coverage_partial=True and absence_proven=False.
    db.execute("UPDATE code.code_coverage SET call_coverage_partial=1")
    partial = paths(db, symbol=_RUN, inbound=True, depth=1)
    assert partial["coverage"]["call_coverage_partial"] is True
    assert partial["absence_proven"] is False
    db.close()


def test_absence_proven_rejects_every_incomplete_counterexample(native_schemas) -> None:
    # 1. No queried starts (symbol=None, changes=()) cannot prove absence.
    db = _gap_snapshot(native_schemas, 4)
    db.execute(
        "INSERT INTO code.code_file(path,part,status,calls) VALUES ('test.py','shell','complete',1)"
    )
    assert paths(db, symbol=None, changes=())["absence_proven"] is False
    # 2. tests_only=True with test_coverage='partial' cannot prove absence.
    assert paths(db, symbol=_RUN, inbound=True, tests_only=True)["absence_proven"] is False
    # 3. Non-project_gap row in code_file_gap blocks absence_proven even when gaps is empty.
    db.execute(
        "INSERT INTO code.code_file_gap(seq,part,kind,reason,body) "
        "VALUES (0,'shell','exception_gap','parse failed','{}')"
    )
    with_gap = paths(db, symbol=_RUN, inbound=True, depth=1)
    assert with_gap["gaps"] == []
    assert with_gap["coverage"]["collection_gaps_total"] == 1
    assert with_gap["absence_proven"] is False
    db.execute("DELETE FROM code.code_file_gap")
    # 4. Non-empty call_coverage_limitations_json blocks absence_proven when partial=0.
    lim = json.dumps([{"part": "shell", "reason": "dynamic dispatch skipped"}])
    db.execute("UPDATE code.code_coverage SET call_coverage_limitations_json=?", (lim,))
    with_lim = paths(db, symbol=_RUN, inbound=True, depth=1)
    assert with_lim["coverage"]["call_coverage_limitations_total"] == 1
    assert with_lim["absence_proven"] is False
    db.execute("UPDATE code.code_coverage SET call_coverage_limitations_json='[]'")
    # 5. Missing/None call_coverage_partial is never treated as False (schema is NOT NULL).
    from archkeel.explorer.source.call_evidence import is_absence_proven

    assert (
        is_absence_proven(
            set(),
            [_RUN],
            {"call_coverage_partial": None, "call_coverage_limitations_total": 0},
            tests_only=False,
        )
        is False
    )
    # 6. Outbound call to an undefined target records target + missing_definition_evidence.
    db.execute(
        "INSERT INTO relation(id,source,target,kind,part,resolution,body) "
        "VALUES ('bad-target',?,'definition:missing','call','shell','resolved',?)",
        (_TEST, json.dumps({"expression": "x" * 350})),
    )
    db.execute(
        "INSERT INTO relation_evidence(relation_id,seq,role,part,loc_id) "
        "VALUES ('bad-target',0,'site','shell',3)"
    )
    outbound = paths(db, symbol=_TEST, inbound=False, depth=1)
    assert outbound["absence_proven"] is False
    assert "missing_path_evidence" in outbound["gaps"]
    (site,) = outbound["missing_evidence_sites"]
    assert site["reason"] == "missing_definition_evidence"
    assert site["target"] == "definition:missing"
    assert len(site["expression"]) == 300 and site["expression_truncated"] is True
    db.close()


def test_open_site_bounds_locations_and_serialized_bytes() -> None:
    from archkeel.explorer.source.call_evidence import fit_open_sites, open_site

    many_locs = [
        {
            "path": f"src/{'deep/' * 8}file_{i}.py",
            "line": i + 1,
            "end_line": i + 1,
            "reference": f"ref-{i}",
        }
        for i in range(40)
    ]
    edge = {
        "id": "rel-oversized",
        "source_key": "missing",
        "expression": "x" * 600,
        "evidence": many_locs,
    }
    site = open_site(edge, "missing_caller_id")
    assert site["locations_total"] == 40
    assert site["locations_truncated"] is True
    assert len(site["locations"]) < 40
    assert len(site["expression"]) == 300 and site["expression_truncated"] is True
    # Multiple large samples are capped by total byte budget.
    big_entries = [site | {"relation": f"rel-{i}"} for i in range(10)]
    shown = fit_open_sites(big_entries)
    assert 0 < len(shown) < len(big_entries)


def test_single_symbol_path_budget_keeps_exact_max_paths_callers(
    native_schemas, monkeypatch
) -> None:
    """Single-symbol queries emit row 0 as `seed`; the budget applies to caller/callee sites."""
    monkeypatch.setattr("archkeel.explorer.source.call_paths._MAX_PATHS", 5)
    db = _call_db(native_schemas)
    db.execute("INSERT INTO source_file(file_id,path,digest) VALUES (1,'a.py','d1')")
    db.execute("INSERT INTO location(loc_id,ref_id,file_id,line,end_line) VALUES (1,'r0',1,1,1)")
    db.execute(
        "INSERT INTO element(id,name,kind,parent,part,source_loc_id,is_test,body) "
        "VALUES ('definition:target','app.target','function','module:a','shell',1,0,'{}')"
    )
    for i in range(5):
        loc_id = i + 2
        db.execute(
            "INSERT INTO location(loc_id,ref_id,file_id,line,end_line) VALUES (?,?,1,?,?)",
            (loc_id, f"r{loc_id}", loc_id, loc_id),
        )
        db.execute(
            "INSERT INTO element(id,name,kind,parent,part,source_loc_id,is_test,body) "
            "VALUES (?,?,'function','module:a','shell',?,0,'{}')",
            (f"definition:c{i}", f"app.c{i}", loc_id),
        )
        _call(db, f"call:{i}", f"definition:c{i}", "definition:target", loc_id)
    exact = paths(db, symbol="definition:target", depth=1, stop_at_depth=True)
    callers = [row for row in exact["items"] if row["role"] == "caller"]
    assert len(callers) == 5 and "path_budget" not in exact["gaps"]
    # Adding a 6th caller hits the budget at 5 callers without dropping the seed row.
    db.execute("INSERT INTO location(loc_id,ref_id,file_id,line,end_line) VALUES (7,'r7',1,7,7)")
    db.execute(
        "INSERT INTO element(id,name,kind,parent,part,source_loc_id,is_test,body) "
        "VALUES ('definition:c5','app.c5','function','module:a','shell',7,0,'{}')"
    )
    _call(db, "call:5", "definition:c5", "definition:target", 7)
    over = paths(db, symbol="definition:target", depth=1, stop_at_depth=True)
    callers_over = [row for row in over["items"] if row["role"] == "caller"]
    assert len(callers_over) == 5 and "path_budget" in over["gaps"]
    db.close()
