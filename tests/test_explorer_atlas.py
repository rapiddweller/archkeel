# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check Atlas against published SQLite snapshots."""

import json
import sqlite3
from pathlib import Path

import pytest
from studio_dataset import _new_studio_store, flat_snapshot

from archkeel.exchange.store_schema import CURRENT_STORE_FORMAT
from archkeel.explorer.query.dispatch import query
from archkeel.explorer.query.projections import ProjectionCache
from archkeel.explorer.records.locations import location_reference


def atlas_snapshot(root: Path, native_schema: str, size: int = 2) -> Path:
    path = root / "atlas.sqlite"
    with sqlite3.connect(path) as db:
        db.executescript(native_schema)
        db.execute(
            "INSERT INTO snapshot_meta"
            "(format_version,layer,artifact_kind,evidence_key,decision_key,root,complete) "
            "VALUES (?,'base','verification','tree','contract',?,1)",
            (CURRENT_STORE_FORMAT, str(root.resolve())),
        )
        db.execute(
            "INSERT INTO verification_summary"
            "(kind,mode,status,exit_code,scope,rules_violated,unknown_rules,findings_count,gaps_count,"
            "count_fail,count_pass,count_conditional_pass,count_unknown,complete,truncated) "
            "VALUES ('current','verification','FAIL',1,'incomplete',1,1,1,1,1,0,0,1,0,1)"
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'component','system','{}')",
            [(f"component:flat-{i}", f"flat-{i}") for i in range(size)],
        )
        module_paths = [f"src/m{i}.py" for i in range(size * size)]
        db.executemany(
            "INSERT INTO source_file(file_id,path) VALUES (?,?)",
            enumerate(module_paths, 1),
        )
        db.executemany(
            "INSERT INTO location(loc_id,ref_id,file_id,line) VALUES (?,?,?,1)",
            [(i, location_reference(file, 1), i) for i, file in enumerate(module_paths, 1)],
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,path,source_loc_id,body) "
            "VALUES (?,?,'module',?,?,?,?)",
            [
                (
                    f"module:m{i}",
                    f"m{i}",
                    f"component:flat-{i % size}",
                    file,
                    i + 1,
                    json.dumps(
                        {
                            "physical_lines": {
                                "count": 10 + (i * 73) % 540,
                                "level": "unknown",
                                "lower_bound": False,
                            },
                        }
                    )
                    if i
                    else "{}",
                )
                for i, file in enumerate(module_paths)
            ],
        )
        db.executemany(
            "INSERT INTO relation(id,source,target,kind,resolution,count,body) "
            "VALUES (?,?,?,'import','resolved',?,?)",
            [
                (
                    f"route-{i}",
                    f"component:flat-{i}",
                    f"component:flat-{i // 3}",
                    i + 2,
                    json.dumps({"evidence_total": i + 2, "facts_truncated": True}),
                )
                for i in range(1, size)
            ],
        )
        db.executemany(
            "INSERT INTO violation(id,rule,status,at,body_json) "
            "VALUES (?,'WINDOWS-ACCEPTED','FAIL',?,?)",
            [
                (
                    f"{i:08d}",
                    f"src/m{i}.py:7",
                    json.dumps(
                        {
                            "id": f"site-{i}",
                            "rule": "WINDOWS-ACCEPTED",
                            "subject": "site",
                            "status": "FAIL",
                            "at": f"src/m{i}.py:7",
                        }
                    ),
                )
                for i in range(1, size * size, 11)
            ],
        )
        db.executemany(
            "INSERT INTO gap(id,kind,subject,reason,at,body_json) VALUES (?,?,?,?,?,'{}')",
            [
                ("coverage", "coverage", "missing", "No evidence", "src/m2.py:3"),
                ("undecided", "rule_unknown", "RULE", "rule undecided", None),
            ],
        )
        db.executemany(
            "INSERT INTO access_conformance"
            "(id,rule,source_component,target_component,verdict,evidence_json) "
            "VALUES (?,'REQUIRES','flat-1','flat-0',?,'[]')",
            [(1, "covered"), (2, "undecided")],
        )
    return path


def test_atlas_projection(tmp_path: Path, native_schema: str) -> None:
    result = query(atlas_snapshot(tmp_path, native_schema), tmp_path, "atlas", {})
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
        "layer": None,
        "part": None,
        "physical_lines": 156,
        "module_count": 2,
        "unmeasured_modules": 1,
    }
    assert result["modules"][0]["physical_lines"] is None
    assert result["modules"][1]["window_lines"] == [7]
    assert result["modules"][2]["gap_count"] == 1


def test_atlas_keeps_declared_layers(tmp_path: Path, native_schema: str) -> None:
    path = tmp_path / "atlas.sqlite"
    with sqlite3.connect(path) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,layer,body) "
            "VALUES (?,?,'component','system',?,'{}')",
            [(f"component:{layer}", layer, layer) for layer in ("core", "ui")],
        )
    assert [c["layer"] for c in query(path, tmp_path, "atlas", {})["components"]] == ["core", "ui"]


def test_empty_discovery(
    tmp_path: Path, native_schema: str, monkeypatch: pytest.MonkeyPatch
) -> None:
    def reject_frame_read(*args: object) -> None:
        pytest.fail("Discovery has no verification frame to decode")

    monkeypatch.setattr(
        "archkeel.explorer.query.projections._load_verification_projection", reject_frame_read
    )
    path = flat_snapshot(tmp_path, native_schema, 0, verified=False)
    result = query(path, tmp_path, "atlas", {})
    assert result["partial_scope"]
    assert result["modules"] == result["components"] == result["currents"] == []
    assert result["total_gaps"] is None and result["total_violations"] is None


def _observed_modules(
    db: sqlite3.Connection,
    rows: list[tuple[str, str, str, bool]],
    language: str,
    part: str | None = None,
) -> None:
    for key, name, path, is_test in rows:
        file_id = db.execute("INSERT INTO source_file(path) VALUES (?)", (path,)).lastrowid
        loc_id = db.execute(
            "INSERT INTO location(ref_id,file_id,line) VALUES (?,?,1)",
            (location_reference(path, 1), file_id),
        ).lastrowid
        db.execute(
            "INSERT INTO element(id,name,kind,parent,path,language,part,is_test,"
            "source_loc_id,body) "
            "VALUES (?,?,'module','system',?,?,?,?,?,'{}')",
            (key, name, path, language, part, is_test, loc_id),
        )


def _observed_imports(db: sqlite3.Connection, pairs: list[tuple[str, str]]) -> None:
    db.executemany(
        "INSERT INTO relation(id,source,target,kind,resolution,body) "
        "VALUES (?,?,?,'import_site','local','{}')",
        [
            (f"i{i}", f"module:{source}", f"module:{target}")
            for i, (source, target) in enumerate(pairs)
        ],
    )


def test_module_imports_keep_direction_and_part_without_ownership(
    tmp_path: Path, native_schema: str
) -> None:
    snapshot = tmp_path / "imports.sqlite"
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=False)
        for part in ("client", "service"):
            src, dst = (f'module@["{part}","{m}"]' for m in ("a", "b"))
            _observed_modules(
                db,
                [(src, "a", f"{part}/a.py", False), (dst, "b", f"{part}/b.py", False)],
                "python",
                part,
            )
            db.executemany(
                "INSERT INTO relation(id,source,target,kind,part,resolution,body) "
                "VALUES (?,?,?,?,?,?,'{}')",
                [
                    (
                        f"{part}:i{i}",
                        src,
                        dst,
                        "inferred_receiver" if i == 2 else "import_site",
                        part,
                        status,
                    )
                    for i, status in enumerate(
                        ("local", "local", "local", "unresolved", "external", "unknown", "other")
                    )
                ],
            )
    atlas = query(snapshot, tmp_path, "atlas", {})
    assert not atlas["components"] and not atlas["currents"]
    ids = {file["path"]: file["id"] for file in atlas["modules"]}
    assert atlas["module_imports"] == [
        {"source": ids[f"{part}/a.py"], "target": ids[f"{part}/b.py"], "count": 2}
        for part in ("client", "service")
    ]


def test_hidden_test_paths_leave_no_routes_and_do_not_change_the_snapshot(
    tmp_path: Path, native_schema: str
) -> None:
    snapshot = tmp_path / "tests.sqlite"
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=False)
        _observed_modules(
            db,
            [
                ("module:a", "a", "src/contest.py", False),
                ("module:b", "b", "src/b.py", False),
                ("module:c", "c", "tests/helper.py", True),
                ("module:d", "d", "test_entry.py", True),
            ],
            "python",
        )
        _observed_imports(db, [("a", "b"), ("a", "c"), ("d", "b")])
        db.executemany(
            "UPDATE element SET body=? WHERE id=?",
            [
                (
                    json.dumps(
                        {
                            "import_targets": {
                                "count": count,
                                "level": "unknown",
                                "lower_bound": True,
                            }
                        }
                    ),
                    f"module:{name}",
                )
                for name, count in (("a", 2), ("b", 0), ("c", 0), ("d", 1))
            ],
        )
    cache = ProjectionCache()
    args = {"view": "coupling", "limit": 1}
    page = query(snapshot, tmp_path, "engineering_review", args, verification_cache=cache)
    assert page["total"] == 4 and page["next_cursor"]
    with pytest.raises(ValueError, match="cursor"):
        query(
            snapshot,
            tmp_path,
            "engineering_review",
            {**args, "hide_tests": True, "cursor": page["next_cursor"]},
            verification_cache=cache,
        )
    visible = query(snapshot, tmp_path, "atlas", {"hide_tests": "1"}, verification_cache=cache)
    assert visible["hidden_test_paths"] == 2
    assert {m["path"] for m in visible["modules"]} == {"src/contest.py", "src/b.py"}
    assert [r["count"] for r in visible["module_imports"]] == [1]
    assert [r["count"] for r in visible["overview_imports"]] == [1]
    assert (
        len(query(snapshot, tmp_path, "atlas", {}, verification_cache=cache)["module_imports"]) == 3
    )
    filtered = {"hide_tests": True, "view": "hierarchy"}
    overview = query(snapshot, tmp_path, "map", filtered)
    assert overview["module_total"] == 2
    assert {m["overview"]["id"] for m in visible["modules"]} == {
        card["id"] for card in overview["items"]
    }
    assert len(overview["edges"]) == 1
    edge = overview["edges"][0]
    evidence = query(snapshot, tmp_path, "relations", {"aggregate": edge["aggregate_id"]})
    assert evidence["count"] == edge["count"] == 1
    assert query(snapshot, tmp_path, "map", {"view": "hierarchy"})["module_total"] == 4
    assert not query(snapshot, tmp_path, "search", {"text": "helper", "hide_tests": True})["items"]
    assert query(snapshot, tmp_path, "search", {"text": "helper"})["items"]


def test_atlas_preserves_a_dart_package_named_test(tmp_path: Path, native_schema: str) -> None:
    snapshot = tmp_path / "dart.sqlite"
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=False)
        _observed_modules(
            db,
            [
                ("module:a", "a", "packages/test/lib/a.dart", False),
                ("module:b", "b", "packages/test/lib/a_test.dart", True),
                ("module:c", "c", "packages/test/lib/test/helper.dart", True),
            ],
            "dart",
        )
    visible = query(snapshot, tmp_path, "atlas", {"hide_tests": True})
    assert [m["path"] for m in visible["modules"]] == ["packages/test/lib/a.dart"]


def test_discovery_overview_opens_the_only_folder_beside_loose_files(
    tmp_path: Path, native_schema: str
) -> None:
    snapshot = tmp_path / "overview.sqlite"
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=False)
        _observed_modules(
            db,
            [
                ("module:entry", "entry", "entry.py", False),
                ("module:a", "a", "src/api/a.py", False),
                ("module:b", "b", "src/api/b.py", False),
                ("module:c", "c", "src/core/c.py", False),
                ("module:unused", "unused", "src/core/unused.py", False),
            ],
            "python",
        )
        _observed_imports(db, [("a", "c"), ("b", "c"), ("a", "b")])
    page = query(snapshot, tmp_path, "map", {"view": "hierarchy"})
    assert page["module_total"] == 5
    cards = {item["path"]: item["id"] for item in page["items"]}
    assert set(cards) == {"entry.py", "src/api", "src/core"}
    atlas = query(snapshot, tmp_path, "atlas", {})
    assert {m["overview"]["id"] for m in atlas["modules"]} == set(cards.values())
    pairs = {(e["source"], e["target"]): e["count"] for e in atlas["overview_imports"]}
    assert pairs == {
        (cards["src/api"], cards["src/core"]): 2,
        (cards["src/api"], cards["src/api"]): 1,
    }
    assert pairs == {(e["source"], e["target"]): e["count"] for e in page["edges"]}
    assert sum(e["drawn"] for e in page["edges"]) == 1


def test_atlas_keeps_orphan_without_assigning_its_lines(tmp_path: Path, native_schema: str) -> None:
    path = flat_snapshot(tmp_path, native_schema, 1, part=False)
    with sqlite3.connect(path) as db:
        db.execute(
            "INSERT INTO element(id,name,kind,parent,path,body) "
            "VALUES ('module:orphan','orphan','module','component:missing','orphan.py',?)",
            ('{"physical_lines":{"count":42,"level":"unknown","lower_bound":false}}',),
        )
    result = query(path, tmp_path, "atlas", {})
    assert [c["id"] for c in result["components"]] == ["component:flat-0"]
    assert result["components"][0]["module_count"] == result["components"][0]["physical_lines"] == 0
    (orphan,) = result["modules"]
    assert orphan["parent"] == "component:missing" and orphan["physical_lines"] == 42


@pytest.mark.parametrize(("count", "complete"), [(None, True), (3, False)])
def test_atlas_reports_capped_route(
    tmp_path: Path, native_schema: str, count: int | None, complete: bool
) -> None:
    path = tmp_path / "atlas.sqlite"
    with sqlite3.connect(path) as db:
        db.executescript(native_schema)
        db.execute(
            "INSERT INTO snapshot_meta"
            "(format_version,layer,artifact_kind,evidence_key,decision_key,root,complete) "
            "VALUES (?,'base','verification','tree','contract',?,1)",
            (CURRENT_STORE_FORMAT, str(tmp_path.resolve())),
        )
        db.execute(
            "INSERT INTO verification_summary"
            "(kind,mode,status,exit_code,scope,rules_violated,unknown_rules,findings_count,gaps_count,"
            "count_fail,count_pass,count_conditional_pass,count_unknown,complete,truncated) "
            "VALUES ('current','verification','PASS',0,'complete',0,0,0,0,0,1,0,0,1,0)"
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'component','system','{}')",
            [("component:flat-0", "flat-0"), ("component:flat-1", "flat-1")],
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,count,body) "
            "VALUES ('route','component:flat-1','component:flat-0','import','resolved',?,?)",
            (count, json.dumps({"origin_facts_complete": complete})),
        )
    result = query(path, tmp_path, "atlas", {})
    assert result["capped_evidence"] and not result["partial_scope"]
    assert [r["count"] for r in result["currents"]] == ([] if count is None else [count])


def test_atlas_does_not_assign_an_ambiguous_path_twice(tmp_path: Path, native_schema: str) -> None:
    path = flat_snapshot(tmp_path, native_schema, 1, part=False)
    with sqlite3.connect(path) as db:
        db.execute(
            "UPDATE verification_summary SET status='FAIL',findings_count=1,complete=1,truncated=0"
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,path,body) "
            "VALUES (?,?,'module','component:flat-0','shared.py','{}')",
            [(f"module:{name}", name) for name in ("first", "second")],
        )
        db.execute(
            "INSERT INTO violation(id,rule,status,at,body_json) "
            "VALUES ('site','WINDOWS-ACCEPTED','FAIL','shared.py:5',?)",
            ('{"id":"site","rule":"WINDOWS-ACCEPTED","subject":"site","at":"shared.py:5"}',),
        )
    result = query(path, tmp_path, "atlas", {})
    assert not result["partial_scope"] and not result["capped_evidence"]
    assert result["total_window_violations"] == 1
    assert [m["window_lines"] for m in result["modules"]] == [[], []]
