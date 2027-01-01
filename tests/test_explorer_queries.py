# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Explorer navigation and source evidence refer to the same scan."""

import hashlib
import json
import sqlite3
from pathlib import Path

import pytest
from studio_dataset import _new_studio_store

from archkeel.exchange.store_schema import CURRENT_STORE_FORMAT
from archkeel.explorer.query.dispatch import query
from archkeel.explorer.records.locations import location_reference
from archkeel.explorer.snapshot.store import SnapshotIdentity, cache_path
from archkeel.explorer.stories.library import _call_evidence


def _query_snapshot(db: sqlite3.Connection, schema: str, root: Path) -> None:
    db.executescript(schema)
    db.execute(
        "INSERT INTO snapshot_meta"
        "(format_version,layer,artifact_kind,evidence_key,decision_key,root,complete) "
        "VALUES (?,'base','verification','tree','contract',?,1)",
        (CURRENT_STORE_FORMAT, str(root.resolve())),
    )


def test_containing_module_follows_recorded_parents_without_truncation(
    tmp_path: Path, native_schema: str
) -> None:
    path = tmp_path / "snapshot.sqlite"
    with sqlite3.connect(path) as db:
        _query_snapshot(db, native_schema, tmp_path)
        db.execute(
            "INSERT INTO verification_summary"
            "(kind,mode,status,exit_code,rules_violated,unknown_rules,findings_count,gaps_count,"
            "count_fail,count_pass,count_conditional_pass,count_unknown,complete) "
            "VALUES ('current','verification','UNKNOWN',1,0,0,0,0,0,0,0,0,0)"
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,?,?,'{}')",
            [
                ("mod", "real.module", "module", "system"),
                ("cycle", "cycle", "class", "cycle"),
                *((str(i), "", "class", "mod" if i == 39 else str(i + 1)) for i in range(40)),
            ],
        )
    answer = query(path, tmp_path, "containing_module", {"parent": "0"})
    assert answer["snapshot"] == path.stem
    assert answer["coverage"]["complete"] is False
    assert answer["module"] == "real.module"
    assert query(path, tmp_path, "containing_module", {"parent": "cycle"})["module"] is None
    assert query(path, tmp_path, "containing_module", {"parent": "missing"})["module"] is None
    with pytest.raises(ValueError, match="another repository"):
        query(path, tmp_path.parent, "containing_module", {"parent": "0"})


def _source_anchor(db: sqlite3.Connection, path: Path, key: int, line: int) -> None:
    db.execute(
        "INSERT INTO source_file(file_id,path,digest) VALUES (?,?,?)",
        (key, path.name, hashlib.sha256(path.read_bytes()).hexdigest()),
    )
    db.execute(
        "INSERT INTO location(loc_id,ref_id,file_id,line) VALUES (?,?,?,?)",
        (key, location_reference(path.name, line), key, line),
    )


def test_bounded_navigation_and_stale_evidence(tmp_path: Path, native_schema: str) -> None:
    """A second page is stable and editing the source invalidates its proof."""
    source = tmp_path / "a.py"
    source.write_text("import b\n")
    path = tmp_path / "sample.sqlite"
    with sqlite3.connect(path) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.execute("UPDATE verification_summary SET complete=0,truncated=1")
        _source_anchor(db, source, 1, 1)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,path,body) "
            "VALUES (?,?,'module','system','a.py','{}')",
            [(f"module:{name}", name) for name in ("a", "b")],
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,loc_id,evidence_count,body) "
            "VALUES ('relation:module_import:edge','module:a','module:b','import',"
            "'resolved',1,1,'{}')"
        )
        db.execute(
            "INSERT INTO relation_evidence(relation_id,seq,loc_id) "
            "VALUES ('relation:module_import:edge',0,1)"
        )
    page = query(path, tmp_path, "children", {"limit": 1})
    assert page["coverage"]["truncated"] and page["items"][0]["id"] == "module:a"
    assert (
        query(path, tmp_path, "children", {"cursor": page["next_cursor"]})["items"][0]["id"]
        == "module:b"
    )
    known = query(path, tmp_path, "relations", {"element": "module:a", "direction": "in"})
    missing = query(path, tmp_path, "relations", {"element": "missing"})
    assert known["element_status"] == "known" and known["items"] == []
    assert missing["element_status"] == "unknown" and missing["items"] == []
    for direction in ("both", "out"):
        answer = query(path, tmp_path, "relations", {"element": "module:a", "direction": direction})
        assert [item["id"] for item in answer["items"]] == ["relation:module_import:edge"]
    with pytest.raises(ValueError, match="^invalid direction$"):
        query(path, tmp_path, "relations", {"element": "module:a", "direction": "OUT"})
    with pytest.raises(ValueError, match="^unknown operation$"):
        query(path, tmp_path, "RELATIONS", {})
    with pytest.raises(
        ValueError, match="^invalid direction: expected '', 'both', 'in', or 'out'$"
    ):
        query(path, tmp_path, "relationship_review", {"direction": "OUT"})
    ref = query(path, tmp_path, "evidence", {"relation": "relation:module_import:edge"})["items"][
        0
    ]["reference"]
    assert query(path, tmp_path, "source", {"reference": ref})["lines"] == ["import b"]
    source.write_text("import c\n")
    with pytest.raises(ValueError, match="changed"):
        query(path, tmp_path, "source", {"reference": ref})


def test_snapshot_keeps_measured_imports_without_guessing_connections(
    tmp_path: Path, native_schema: str
) -> None:
    (tmp_path / "server.py").write_text(
        'import subprocess\nsubprocess.run(["worker"])\n@app.get("/users")\ndef users(): pass\n'
    )
    (tmp_path / "client.ts").write_text('axios.get("/users");\n')
    path = tmp_path / "snapshot.sqlite"
    with sqlite3.connect(path) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,path,body) "
            "VALUES (?,?,'module','system',?,'{}')",
            [("module:server", "server", "server.py"), ("module:client", "client", "client.ts")],
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,body) "
            "VALUES ('edge','module:client','module:server','import','resolved','{}')"
        )
    relations = query(path, tmp_path, "relations", {"element": "module:client"})["items"]
    assert [(row["kind"], row["target"]) for row in relations] == [("import", "module:server")]
    relations = query(path, tmp_path, "relations", {"element": "module:server", "direction": "out"})
    assert relations["items"] == []


def test_call_step_uses_the_collectors_evidence(tmp_path: Path, native_schema: str) -> None:
    """A candidate never becomes a resolved story handoff."""
    (tmp_path / "f.ts").write_text("f()\n")
    path = tmp_path / "sample.sqlite"
    with sqlite3.connect(path) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        _source_anchor(db, tmp_path / "f.ts", 1, 1)
        db.execute(
            "INSERT INTO coverage_part(part,language,symbols_count,calls_count,"
            "files_indexed,files_with_symbols,files_with_calls) VALUES ('','typescript',1,1,2,1,1)"
        )
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,path,body) "
            "VALUES (?,?,'module','system',?,'{}')",
            [("module:m", "m", "f.ts"), ("module:n", "n", "n.ts")],
        )
        db.execute(
            "INSERT INTO element(id,name,kind,parent,source_loc_id,fact_id,body) "
            "VALUES ('definition:sym','m.f','function','module:m',1,'sym','{}')"
        )
        db.execute(
            "INSERT INTO relation(id,source,kind,resolution,fact_id,loc_id,evidence_count,body) "
            "VALUES ('relation:call:call','definition:sym','call','unresolved','call',1,1,?)",
            (
                json.dumps(
                    {
                        "expression": "f",
                        "status": "resolved",
                        "source_module": "m",
                        "candidates": ["m.f"],
                        "provenance": "observed",
                        "evidence_class": "FACT",
                        "source_file": {"kind": "ambiguous"},
                        "binding_import_id": None,
                        "candidate_count": 7,
                        "candidates_truncated": True,
                    }
                ),
            ),
        )
        db.execute(
            "INSERT INTO relation_evidence(relation_id,seq,loc_id,evidence_id) "
            "VALUES ('relation:call:call',0,1,'here')"
        )
    result = query(path, tmp_path, "story", {"id": "relation:call:call"})
    assert result["coverage"]["parts"][0] == {
        "part": None,
        "language": "typescript",
        "facts": {"symbols": 1, "calls": 1, "imports": None},
        "entry_points": None,
        "files_indexed": 2,
        "files_with_symbols": 1,
        "files_with_calls": 1,
    }
    assert result["status"] == "unresolved"
    assert result["items"][0]["status"] == "resolved"
    assert result["items"][0]["target"] is None
    assert result["items"][0]["candidates"] == ["m.f"]
    assert result["items"][0]["candidate_count"] == 7
    assert result["items"][0]["candidates_truncated"] is True
    assert result["items"][0]["source_file"] == {"kind": "ambiguous"}
    assert (
        "binding_import_id" in result["items"][0]
        and result["items"][0]["binding_import_id"] is None
    )
    assert result["items"][0]["evidence"][0]["line"] == 1
    with sqlite3.connect(path) as db:
        assert _call_evidence(db, tmp_path, path, "definition:sym", "definition:sym") == ([], [])


def test_overview_lists_only_proved_external_import_packages(
    tmp_path: Path, native_schema: str
) -> None:
    packages = [f"package-{index:02}" for index in range(14)]
    rows = [
        (f"import-{i}", package, "import_site", "external", "FACT")
        for i, package in enumerate([*reversed(packages), packages[0]])
    ]
    rows.extend(
        [
            ("local", "local", "import_site", "local", "FACT"),
            ("builtin", "builtin", "import_site", "builtin", "FACT"),
            ("unresolved", "unresolved", "import_site", "unresolved", "FACT"),
            ("unknown", "unknown", "import_site", "external", "UNKNOWN"),
            ("receiver", "receiver", "inferred_receiver", "external", "FACT"),
        ]
    )
    path = tmp_path / "sample.sqlite"
    with sqlite3.connect(path) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.execute(
            "INSERT INTO coverage_part(part,language,imports_count) VALUES ('','typescript',?)",
            (len(rows),),
        )
        db.executemany(
            "INSERT INTO relation(id,source,target_name,kind,resolution,fact_id,body) "
            "VALUES (?,'module:m',?,?,?,?,?)",
            [
                (
                    key,
                    pkg,
                    kind,
                    status,
                    key,
                    json.dumps({"target_module": pkg, "evidence_class": evidence}),
                )
                for key, pkg, kind, status, evidence in rows
            ],
        )
    coverage = query(path, tmp_path, "overview", {})["coverage"]
    assert coverage["external_imports"] == {"packages": packages[:12], "total": 14}
    assert coverage["parts"][0]["files_indexed"] is None
    assert coverage["parts"][0]["files_with_symbols"] is None
    assert coverage["parts"][0]["files_with_calls"] is None


@pytest.mark.parametrize(
    ("binding", "trust"),
    [({"kind": "import", "import_id": "import-1"}, "linked"), ({"kind": "module"}, "unverified")],
)
def test_source_candidate_links_both_sites_without_becoming_a_story_call(
    tmp_path: Path, binding: dict[str, str], trust: str, native_schema: str
) -> None:
    (tmp_path / "entry.py").write_text("from model import build\nbuild()\n")
    (tmp_path / "model.py").write_text("def build(): pass\n")
    path = tmp_path / "sample.sqlite"
    with sqlite3.connect(path) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.execute("UPDATE verification_summary SET truncated=1")
        _source_anchor(db, tmp_path / "entry.py", 1, 2)
        _source_anchor(db, tmp_path / "model.py", 2, 1)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,path,body) "
            "VALUES (?,?,'module','system',?,'{}')",
            [(f"module:{name}", name, f"{name}.py") for name in ("entry", "model")],
        )
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,loc_id,evidence_count,body) "
            "VALUES ('candidate','module:entry','module:model','source_call','candidate',1,2,?)",
            (
                json.dumps(
                    {
                        "declaration": "model.build",
                        "expression": "build",
                        "call_evidence": "site",
                        "declaration_evidence": "decl",
                        "call_id": "call-1",
                        "declaration_id": "definition-1",
                        "binding": binding,
                        "trust": trust,
                    }
                ),
            ),
        )
        db.executemany(
            "INSERT INTO relation_evidence(relation_id,seq,loc_id,role,evidence_id) "
            "VALUES ('candidate',?,?,?,?)",
            [(0, 1, "call_site", "site"), (1, 2, "declaration", "decl")],
        )
    (edge,) = query(path, tmp_path, "map", {"view": "modules"})["edges"]
    assert (edge["source"], edge["target"], edge["kind"], edge["resolution"]) == (
        "module:entry",
        "module:model",
        "source_call",
        "candidate",
    )
    answer = query(path, tmp_path, "relations", {"aggregate": edge["aggregate_id"]})
    (site,) = answer["items"]
    assert site["declaration"] == "model.build"
    assert {
        key: site[key]
        for key in (
            "call_id",
            "declaration_id",
            "binding",
            "trust",
            "call_evidence",
            "declaration_evidence",
        )
    } == {
        "call_id": "call-1",
        "declaration_id": "definition-1",
        "binding": binding,
        "trust": trust,
        "call_evidence": "site",
        "declaration_evidence": "decl",
    }
    assert answer["coverage"]["truncated"]
    locations = query(path, tmp_path, "evidence", {"relation": site["id"]})["items"]
    assert [(loc["role"], loc["path"], loc["line"]) for loc in locations] == [
        ("call_site", "entry.py", 2),
        ("declaration", "model.py", 1),
    ]
    assert query(path, tmp_path, "source", {"reference": locations[1]["reference"]})["line"] == 1
    assert query(path, tmp_path, "story", {"id": site["id"]})["status"] == "UNKNOWN"


def test_snapshot_ids_separate_elements_and_relations_with_the_same_names(
    tmp_path: Path, native_schema: str
) -> None:
    (tmp_path / "app.py").write_text("def work(): pass\n")
    path = tmp_path / "snapshot.sqlite"
    with sqlite3.connect(path) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        _source_anchor(db, tmp_path / "app.py", 1, 1)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,path,source_loc_id,body) "
            "VALUES (?,?,?,?,?,?,'{}')",
            [
                ("component:app", "app", "component", "system", None, None),
                ("component:system", "system", "component", "component:app", None, None),
                ("module:app", "app", "module", "component:app", "app.py", 1),
                ("module:system", "system", "module", "component:system", "system.py", None),
                ("definition:app", "app.work", "function", "module:app", None, None),
            ],
        )
        db.execute(
            "UPDATE element SET body=? WHERE id='module:app'",
            ('{"component":"component:app"}',),
        )
        db.executemany(
            "INSERT INTO relation(id,source,target,kind,resolution,edge_id,target_name,body) "
            "VALUES (?,?,?,?,?,'same',?,?)",
            [
                (
                    "relation:component_import:same",
                    "component:app",
                    "component:system",
                    "import",
                    "resolved",
                    "system",
                    "{}",
                ),
                (
                    "relation:module_import:same",
                    "module:app",
                    "module:system",
                    "import",
                    "resolved",
                    "system",
                    "{}",
                ),
                (
                    "relation:module_import:external",
                    "module:app",
                    None,
                    "import",
                    "external",
                    "system",
                    "{}",
                ),
                (
                    "relation:call:same",
                    "definition:app",
                    "definition:app",
                    "call",
                    "resolved",
                    "app.work",
                    '{"candidates":["app.work"],"source_owner":"module:app","expression":"work"}',
                ),
            ],
        )

    def read(operation: str, **args: object) -> dict[str, object]:
        return query(path, tmp_path, operation, args)

    (app,) = read("overview")["items"]
    children = {item["kind"]: item for item in read("children", parent=app["id"])["items"]}
    module, component = children["module"], children["component"]
    (system_module,) = read("children", parent=component["id"])["items"]
    (definition,) = read("children", parent=module["id"])["items"]
    assert len({app["id"], module["id"], definition["id"], component["id"], "system"}) == 5
    assert module["component"] == app["id"]
    assert read("source", reference=module["source"])["lines"] == ["def work(): pass"]
    (component_edge,) = read("relations", element=app["id"], direction="out")["items"]
    assert component_edge["target"] == component["id"]
    (module_edge,) = read("relations", element=system_module["id"], direction="in")["items"]
    assert module_edge["source"] == module["id"]
    outbound = read("relations", element=module["id"], direction="out")["items"]
    external = next(edge for edge in outbound if edge["resolution"] == "external")
    assert external["target_name"] == system_module["name"]
    assert external["target"] != system_module["id"]
    (call,) = read("relations", element=definition["id"], direction="out")["items"]
    assert call["target"] == definition["id"]
    assert call["candidates"] == ["app.work"]
    assert call["source_owner"] == module["id"]
    assert read("story", id=call["id"])["items"] == [call]
    assert read("story", id=module_edge["id"])["status"] == "UNKNOWN"
    for edge in (module_edge, component_edge):
        assert read("evidence", relation=edge["id"])["relation"] == edge
    assert read("relations", element="app")["element_status"] == "unknown"


def test_query_refuses_a_legacy_snapshot(tmp_path: Path) -> None:
    identity = SnapshotIdentity("rev", "contract", "tree")
    legacy = cache_path(tmp_path / "cache", tmp_path, identity).with_name(
        identity.key(4) + ".sqlite3"
    )
    legacy.parent.mkdir(parents=True)
    with sqlite3.connect(legacy) as db:
        db.execute("PRAGMA user_version=4")
        db.execute("CREATE TABLE element(id TEXT,name TEXT,kind TEXT,parent TEXT,body TEXT)")
        db.execute("INSERT INTO element VALUES ('app','app','module','system','{}')")
    with pytest.raises(ValueError, match="unsupported Explorer snapshot format"):
        query(legacy, tmp_path, "overview", {})


@pytest.mark.parametrize("verified", [False, True])
@pytest.mark.parametrize(
    ("call_state", "expected"),
    [("complete", False), ("partial", True), (None, True), ("__omit__", None)],
)
def test_read_coverage_publishes_authoritative_call_coverage_partial(
    tmp_path: Path,
    native_schema: str,
    verified: bool,
    call_state: str | None,
    expected: bool | None,
) -> None:
    """Both Discovery and Verification publish call_coverage_partial when parts exist."""
    path = tmp_path / f"cov_{verified}_{call_state}.sqlite"
    with sqlite3.connect(path) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=verified)
        db.execute("UPDATE verification_summary SET complete=1,truncated=0")
        if call_state != "__omit__":
            db.execute(
                "INSERT INTO coverage_part(part,language,state_source_calls,files_indexed) "
                "VALUES ('app','python',?,1)",
                (call_state,),
            )
    coverage = query(path, tmp_path, "map", {"parent": "system", "limit": "50"})["coverage"]
    assert coverage is not None
    if expected is None:
        assert "call_coverage_partial" not in coverage
    else:
        assert coverage["call_coverage_partial"] is expected
