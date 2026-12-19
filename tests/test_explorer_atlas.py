# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check Atlas against published SQLite snapshots."""

import json
import sqlite3
from pathlib import Path

import pytest
from store_fixture import populate, publish_snapshot
from studio_dataset import flat_snapshot, publish, topology

from archkeel.exchange.store_schema import CURRENT_STORE_FORMAT
from archkeel.explorer.query.dispatch import query
from archkeel.explorer.query.projections import ProjectionCache
from archkeel.explorer.records.locations import location_reference
from archkeel.explorer.snapshot.store import SnapshotIdentity
from archkeel.explorer.verification.finding import Basis, Finding, VerdictRows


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


def test_atlas_keeps_declared_layers(tmp_path: Path) -> None:
    path = publish(tmp_path, topology(["core", "ui"], 1))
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


def test_module_imports_keep_direction_and_part_without_ownership(tmp_path: Path) -> None:
    data = topology([], 0, part=False)
    data["observed_only"] = True
    data["explorer"] = [
        {
            "part": part,
            "language": "python",
            "files": [{"module": m, "path": f"{part}/{m}.py"} for m in ("a", "b")],
            "imports": [
                {
                    "id": f"i{index}",
                    "source_module": "a",
                    "target_module": "b",
                    "resolution": status,
                    "inferred_receiver": index == 2,
                    "evidence_ids": [],
                }
                for index, status in enumerate(
                    ["local", "local", "local", "unresolved", "external", "unknown", "other"]
                )
            ],
        }
        for part in ("client", "service")
    ]
    snapshot = publish(tmp_path, data, verified=False)
    atlas = query(snapshot, tmp_path, "atlas", {})
    assert not atlas["components"] and not atlas["currents"]
    ids = {file["path"]: file["id"] for file in atlas["modules"]}
    assert atlas["module_imports"] == [
        {"source": ids[f"{part}/a.py"], "target": ids[f"{part}/b.py"], "count": 2}
        for part in ("client", "service")
    ]


def test_hidden_test_paths_leave_no_routes_and_do_not_change_the_snapshot(tmp_path: Path) -> None:
    data = topology([], 0, part=False)
    data["observed_only"] = True
    data["explorer"] = [
        {
            "language": "python",
            "files": [
                {"module": "a", "path": "src/contest.py"},
                {"module": "b", "path": "src/b.py"},
                {"module": "c", "path": "tests/helper.py"},
                {"module": "d", "path": "test_entry.py"},
            ],
            "imports": [
                {
                    "id": f"i{i}",
                    "source_module": source,
                    "target_module": target,
                    "resolution": "local",
                    "evidence_ids": [],
                }
                for i, (source, target) in enumerate([("a", "b"), ("a", "c"), ("d", "b")])
            ],
        }
    ]
    snapshot = publish(tmp_path, data, verified=False)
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


def test_atlas_preserves_a_dart_package_named_test(tmp_path: Path) -> None:
    data = topology([], 0, part=False)
    data["observed_only"] = True
    data["explorer"] = [
        {
            "language": "dart",
            "files": [
                {"module": "a", "path": "packages/test/lib/a.dart"},
                {"module": "b", "path": "packages/test/lib/a_test.dart"},
                {"module": "c", "path": "packages/test/lib/test/helper.dart"},
            ],
            "imports": [],
        }
    ]
    snapshot = publish(tmp_path, data, verified=False)
    visible = query(snapshot, tmp_path, "atlas", {"hide_tests": True})
    assert [m["path"] for m in visible["modules"]] == ["packages/test/lib/a.dart"]


def test_discovery_overview_opens_the_only_folder_beside_loose_files(tmp_path: Path) -> None:
    data = topology([], 0, part=False)
    data["observed_only"] = True
    data["explorer"] = [
        {
            "language": "python",
            "files": [
                {"module": "entry", "path": "entry.py"},
                {"module": "a", "path": "src/api/a.py"},
                {"module": "b", "path": "src/api/b.py"},
                {"module": "c", "path": "src/core/c.py"},
                {"module": "unused", "path": "src/core/unused.py"},
            ],
            "imports": [
                {
                    "id": f"i{i}",
                    "source_module": source,
                    "target_module": target,
                    "resolution": "local",
                    "evidence_ids": [],
                }
                for i, (source, target) in enumerate([("a", "c"), ("b", "c"), ("a", "b")])
            ],
        }
    ]
    snapshot = publish(tmp_path, data, verified=False)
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


def test_atlas_keeps_orphan_without_assigning_its_lines(tmp_path: Path) -> None:
    data = topology([], 1, part=False)
    data.update(
        modules=[{"name": "orphan", "component": "missing", "path": "orphan.py"}],
        file_sizes={"python": {"lines": {"orphan.py": 42}, "unreadable": []}},
    )
    result = query(publish(tmp_path, data), tmp_path, "atlas", {})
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

    def build(db: sqlite3.Connection) -> None:
        populate(db, data, tmp_path, verdict)
        db.execute("CREATE TABLE frame(document TEXT NOT NULL)")
        published = {"findings_count": 1, "gaps_count": 0}
        db.execute("INSERT INTO frame VALUES (?)", (json.dumps({"verification": published}),))

    path = tmp_path / "ambiguous.sqlite"
    publish_snapshot(path, SnapshotIdentity("rev", "contract", "tree"), build, "FAIL")
    result = query(path, tmp_path, "atlas", {})
    assert not result["partial_scope"] and not result["capped_evidence"]
    assert result["total_window_violations"] == 1
    assert [m["window_lines"] for m in result["modules"]] == [[], []]
