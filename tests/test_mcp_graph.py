# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT

import asyncio
import hashlib
import json
import sqlite3
from collections.abc import Iterator
from contextlib import closing
from pathlib import Path

import pytest
from mcp_support import PYTHON_LOGIC, client_for, python_project

from archkeel.explorer.code.graph import graph_schema, query_graph
from archkeel.explorer.records.locations import location_reference
from archkeel.explorer.source.compare import compare

pytest.importorskip("antlr4_cypher")


@pytest.fixture(params=[["other"]])
def graph(
    tmp_path: Path, request: pytest.FixtureRequest, native_schemas: tuple[str, str]
) -> Iterator[sqlite3.Connection]:
    """Two calls to the same helper, an open call and a cycle with a private test."""
    names = ["test_parse", "helper", "parse_integer", "other"]
    calls = [
        ("test_parse", "helper"),
        ("helper", "parse_integer"),
        ("helper", "parse_integer"),
        ("parse_integer", "helper"),
        ("other", None),
    ]
    data = b"test_parse\nhelper\nparse_integer\nother\n"
    (tmp_path / "lib.ts").write_bytes(data)
    digest = hashlib.sha256(data).hexdigest()
    with closing(sqlite3.connect(":memory:")) as db:
        db.executescript(native_schemas[0])
        with sqlite3.connect(":memory:") as code:
            code.executescript(native_schemas[1])
            db.execute("ATTACH ':memory:' AS code")
            db.deserialize(code.serialize(), name="code")
        db.execute("INSERT INTO code.code_coverage VALUES (1,1,1,0,0,1,NULL)")
        db.execute("INSERT INTO coverage_part(part,language) VALUES ('demo','typescript')")
        db.execute("INSERT INTO source_file(file_id,path,digest) VALUES (1,'lib.ts',?)", (digest,))
        for index, _name in enumerate(names, 1):
            db.execute(
                "INSERT INTO location VALUES (?,?,?,?,?,?)",
                (index, location_reference("lib.ts", index), 1, index, index, None),
            )
        module = 'module@["demo","lib"]'
        db.execute(
            "INSERT INTO element(id,name,kind,parent,part,language,path,source_loc_id,"
            "ownership,body) VALUES (?,?,'module','system','demo','typescript','lib.ts',1,"
            "'unknown',?)",
            (
                module,
                "lib",
                json.dumps(
                    {
                        "path": "lib.ts",
                        "part": "demo",
                        "language": "typescript",
                        "ownership": "unknown",
                    }
                ),
            ),
        )
        for index, name in enumerate(names, 1):
            key = f'definition@["demo","{name}"]'
            loc = index if name != "other" or len(request.param) == 1 else None
            body = {
                "module": "lib",
                "is_test": name == "test_parse",
                "fact_id": name,
                "display_name": name,
                "language": "typescript",
                "part": "demo",
            }
            db.execute(
                "INSERT INTO element(id,name,kind,parent,part,language,fact_id,"
                "source_loc_id,is_test,body) VALUES (?,?,?,?,'demo','typescript',?,?,?,?)",
                (
                    key,
                    f"lib.{name}",
                    "method" if name == "parse_integer" else "function",
                    module,
                    name,
                    loc,
                    int(name == "test_parse"),
                    json.dumps(body),
                ),
            )
            if loc is not None:
                db.execute(
                    "INSERT INTO code.code_body VALUES (?,?)",
                    (key, hashlib.sha256((name + "\n").encode()).hexdigest()),
                )
        for index, (source, target) in enumerate(calls):
            key = f'relation:call:["demo","{index}"]'
            source_id = f'definition@["demo","{source}"]'
            target_id = f'definition@["demo","{target}"]' if target else None
            loc = names.index(source) + 1
            resolution = "source_candidate" if target else "unknown"
            body = {
                "expression": target or "dynamic",
                "status": resolution,
                "binding": {"kind": "compiler_signature"} if target else None,
            }
            db.execute(
                "INSERT INTO relation(id,source,target,kind,part,resolution,fact_id,"
                "loc_id,evidence_count,body) VALUES (?,?,?,'call','demo',?,?,?,1,?)",
                (key, source_id, target_id, resolution, str(index), loc, json.dumps(body)),
            )
            db.execute(
                "INSERT INTO relation_evidence VALUES (?,0,?,NULL,'demo',?)", (key, loc, source)
            )
        db.execute(
            "INSERT INTO code.code_file(path,part,language,digest,status,reason,"
            "definitions,tests,calls,unlinked_calls) "
            "VALUES ('lib.ts','demo','typescript',?,'partial','collection_gap',4,1,5,1)",
            (digest,),
        )
        db.execute(
            "INSERT INTO code.code_file_gap(seq,path,part,kind,reason,line,end_line,"
            "evidence_id,body) VALUES (0,'lib.ts','demo','unresolved','dynamic',4,4,'other',?)",
            (
                json.dumps(
                    {
                        "id": "open",
                        "part": "demo",
                        "kind": "unresolved",
                        "reason": "dynamic",
                        "evidence": "other",
                        "path": "lib.ts",
                        "line": 4,
                        "end_line": 4,
                    }
                ),
            ),
        )
        yield db


def test_compiler_binding_evidence_and_aggregate(graph: sqlite3.Connection) -> None:
    query = (
        "MATCH (a)-[r:CALLS]->(b:Method) WHERE b.name = $target "
        "RETURN a.name, b.qualified_name, r.resolution, r.binding, r.line, r.evidence LIMIT 1"
    )
    (row,) = query_graph(graph, query, {"target": "parse_integer"})["items"]
    assert row["a.name"] == "helper" and row["b.qualified_name"] == "lib.parse_integer"
    assert row["r.resolution"] == "source_candidate"
    assert row["r.binding"] == {"kind": "compiler_signature"}
    assert row["r.line"] == 2
    assert row["r.evidence"][0]["part"] == "demo" and row["r.evidence"][0]["reference"]
    assert query_graph(graph, query, {"target": "' OR 1=1 --"})["items"] == []
    assert query_graph(
        graph,
        "MATCH (a)-[r:CALLS]->(b) "
        "RETURN b.name, count(DISTINCT a) AS callers, count(*) AS sites, "
        "min(r.line) AS first, max(r.line) AS last, sum(r.line) AS total "
        "ORDER BY callers DESC LIMIT 1",
        {},
    )["items"] == [
        {"b.name": "helper", "callers": 2, "sites": 2, "first": 1, "last": 3, "total": 4}
    ]


def test_call_evidence_uses_only_the_owning_store(graph: sqlite3.Connection) -> None:
    # Both stores assign location 2. Only Code owns the replacement call.
    key = 'relation:call:["demo","1"]'
    ref = location_reference("extra.ts", 19)
    graph.execute("INSERT INTO code.source_file(file_id,path) VALUES (1,'extra.ts')")
    graph.execute("INSERT INTO code.location VALUES (2,?,1,19,NULL,NULL)", (ref,))
    graph.execute("INSERT INTO code.code_superseded_relation VALUES (?)", (key,))
    graph.execute("INSERT INTO code.code_relation SELECT * FROM relation WHERE id=?", (key,))
    graph.execute(
        "INSERT INTO code.code_relation_evidence SELECT * FROM relation_evidence "
        "WHERE relation_id=?",
        (key,),
    )
    (row,) = query_graph(
        graph,
        "MATCH (a)-[r:CALLS]->(b) WHERE r.id=$id RETURN r.evidence",
        {"id": key},
    )["items"]
    assert row["r.evidence"] == [{"path": "extra.ts", "line": 19, "reference": ref, "part": "demo"}]


def test_bounded_trails_direction_and_join(graph: sqlite3.Connection) -> None:
    assert query_graph(
        graph,
        "MATCH (t:Test)-[:CALLS*1..5]->(f) WHERE f.name='parse_integer' "
        "RETURN DISTINCT t.name, t.path",
        {},
    )["items"] == [{"t.name": "test_parse", "t.path": "lib.ts"}]
    assert query_graph(
        graph,
        "MATCH (a:Method)<-[:CALLS]-(h)<-[:CALLS]-(t:Test) "
        "WHERE NOT (a.name = 'helper' OR t.part IS NULL) "
        "RETURN DISTINCT a.name, h.name, t.is_test",
        {},
    )["items"] == [{"a.name": "parse_integer", "h.name": "helper", "t.is_test": True}]
    assert query_graph(
        graph,
        "MATCH (a:Test)-[:CALLS]-(b), (b)-[:CALLS]->(m:Method) "
        "WHERE a.name STARTS WITH 'test' AND b.name CONTAINS 'elp' "
        "RETURN count(m) AS paths",
        {},
    )["items"] == [{"paths": 2}]
    assert query_graph(graph, "MATCH (a:Test)-[:CALLS*5..9]->(b) RETURN b.name", {})["items"] == []


def test_file_inventory_and_gaps(graph: sqlite3.Connection) -> None:
    assert "HAS_GAP" in graph_schema()["relationships"]
    assert query_graph(
        graph,
        "MATCH (a:File)-[:HAS_GAP]->(g:Gap) WHERE a.path ENDS WITH '.ts' "
        "RETURN a.status,g.line,g.reason,g.evidence",
        {},
    )["items"] == [
        {"a.status": "partial", "g.line": 4, "g.reason": "dynamic", "g.evidence": "other"}
    ]
    assert query_graph(
        graph,
        "MATCH (a:File)-[:DEFINES]->(f:Definition) WHERE f.is_test=true RETURN f.name, a.tests",
        {},
    )["items"] == [{"f.name": "test_parse", "a.tests": 1}]


@pytest.mark.parametrize(
    "query",
    [
        "MATCH (n) DELETE n",
        "MATCH (n) RETURN n; DELETE FROM element",
        "CALL db.labels()",
        "MATCH (n) RETURN n UNION MATCH (n) RETURN n",
        "MATCH (n) RETURN load_extension('foo')",
        "MATCH (a)-[:EXPORTS]->(b) RETURN a",
        "MATCH (n) RETURN n.fake",
        "MATCH (n) WHERE n.name = $missing RETURN n",
        "MATCH (n) WHERE n.name =~ 'x' RETURN n",
        "MATCH (n) RETURN n, n",
        "MATCH (a)-[:CALLS*]->(b) RETURN b",
        "MATCH (a)-[:CALLS*1..11]->(b) RETURN b",
        "MATCH (a)-[:CALLS*0..1]->(b) RETURN b",
    ],
)
def test_query_rejects_unsupported_and_unsafe_input(graph: sqlite3.Connection, query: str) -> None:
    with pytest.raises(ValueError):
        query_graph(graph, query, {})
    assert query_graph(graph, "MATCH (d:Definition) RETURN count(*) AS total", {})["items"] == [
        {"total": 4}
    ]


def test_query_budget_keeps_the_connection_usable(graph: sqlite3.Connection) -> None:
    result = query_graph(graph, "MATCH (a),(b),(c),(d),(e) RETURN a.id,b.id,c.id,d.id,e.id", {})
    assert result["truncated"] and len(result["items"]) == 1000
    with pytest.raises(ValueError, match="work budget"):
        query_graph(
            graph, "MATCH (a),(b),(c),(d),(e),(f),(g),(h),(i),(j),(k),(l) RETURN count(*)", {}
        )
    assert query_graph(graph, "MATCH (n:Module) RETURN n.name", {})["items"] == [{"n.name": "lib"}]


def test_oversized_graph_cell_does_not_imply_absence(graph: sqlite3.Connection) -> None:
    graph.execute("UPDATE code.code_file SET reason=?", ("é" * (2**21 + 1),))
    result = query_graph(graph, "MATCH (f:File) RETURN f.reason", {})
    assert result == {"items": [], "truncated": True, "reason": "graph_byte_budget"}
    assert query_graph(graph, "MATCH (f:File) RETURN f.path", {})["items"] == [{"f.path": "lib.ts"}]


def test_reused_file_binding_selects_the_same_relationships(graph: sqlite3.Connection) -> None:
    for pattern in (
        "(f)-[:DEFINES]->(d:Definition)",
        "(d:Definition)<-[:DEFINES]-(f)",
        "(d:Definition)-[:DEFINES]-(f)",
        "(f)-[:CONTAINS]->(d:Definition)",
    ):
        query = f"MATCH (f:File) MATCH {pattern} RETURN d.name"
        assert query_graph(graph, query, {})["items"] == [
            {"d.name": name} for name in ("helper", "other", "parse_integer", "test_parse")
        ]
    gaps = "MATCH (f:File) MATCH (g:Gap)<-[:HAS_GAP]-(f) RETURN g.reason"
    assert query_graph(graph, gaps, {})["items"] == [{"g.reason": "dynamic"}]


def test_file_graph_and_run_identity_over_stdio(tmp_path: Path, release_core: Path) -> None:
    root = tmp_path / "live"
    logic = python_project(root)
    peer = tmp_path / "copy"
    peer_logic = python_project(peer)

    async def drive() -> None:
        async with client_for(
            root, tmp_path / "cache", "--code", "--compare-root", str(peer)
        ) as client:

            async def tool(name: str, **args: object) -> dict:
                return (await client.call_tool(name, args)).structured_content

            schema = await tool("get_graph_schema")
            assert {"CALLS", "IMPORTS"} <= set(schema["relationships"])
            assert "OBSERVED_CALL" not in schema["relationships"]
            coverage = await tool(
                "check_index_coverage", paths=["tests/test_logic.py", "missing.txt"]
            )
            files = {f["path"]: f for f in coverage["items"]}
            assert files["missing.txt"]["status"] == "missing"
            assert files["tests/test_logic.py"]["tests"] == 3
            original = coverage["snapshot"]
            peer_same = await tool("compare_graphs", mode="repository")
            assert peer_same["items"] == [] and peer_same["base"] != original
            assert (
                await tool(
                    "compare_graphs", mode="snapshot", base=peer_same["base"], target=original
                )
            )["items"] == []
            peer_logic.write_text(PYTHON_LOGIC.replace("return 1", "return 3"))
            peer_delta = await tool("compare_graphs", mode="repository")
            peer_saved = await tool(
                "compare_graphs",
                mode="snapshot",
                base=peer_delta["base"],
                target=peer_delta["target"],
            )
            assert peer_saved["items"] == peer_delta["items"]
            found = await tool("search_code", pattern="return 1")
            assert [(r["path"], r["line"]) for r in found["items"]] == [("src/app/logic.py", 2)]
            static = await tool(
                "query_graph",
                query=(
                    "MATCH (a)-[:CALLS]->(b) WHERE b.name=$n "
                    "RETURN a.qualified_name AS caller,b.qualified_name AS callee ORDER BY caller"
                ),
                parameters={"n": "calculate"},
            )
            assert len(static["items"]) == 2
            logic.write_text("\n" + PYTHON_LOGIC)
            assert (await tool("compare_graphs"))["items"] == []
            logic.write_text(PYTHON_LOGIC.replace("return 1", "return 2"))
            delta = await tool("compare_graphs")
            assert [(r["change"], r["node"]["name"].split(".")[-1]) for r in delta["items"]] == [
                ("changed", "calculate")
            ]
            revision = delta["base_revision"]
            for mode in ("version", "branch"):
                against = await tool("compare_graphs", mode=mode, base=revision)
                assert against["items"] == delta["items"]
            submitted = await tool("compare_graphs", mode="mr", base=revision, target=revision)
            assert submitted["items"] == []
            assert submitted["target_revision"] == revision
            saved = await tool(
                "compare_graphs", mode="snapshot", base=delta["base"], target=delta["target"]
            )
            assert saved["items"] == delta["items"]
            assert (
                await tool("compare_graphs", mode="snapshot", base=original, target=delta["target"])
            )["items"] == delta["items"]
            assert (
                await client.call_tool(
                    "compare_graphs",
                    {"mode": "snapshot", "base": "../other", "target": original},
                    raise_on_error=False,
                )
            ).is_error

    asyncio.run(drive())


@pytest.mark.parametrize("graph", [[], ["other", "helper"]], indirect=True)
def test_missing_or_multiple_declarations_are_uncomparable(graph: sqlite3.Connection) -> None:
    result = compare(graph, graph, [], [])
    assert result["before"]["nodes_without_unique_location"] == 1
    assert result["items"] == []


def test_unavailable_body_is_not_a_match(graph: sqlite3.Connection) -> None:
    graph.execute(
        "DELETE FROM code.code_body WHERE id IN (SELECT id FROM element WHERE name='lib.helper')"
    )
    result = compare(graph, graph, ["node"], [])
    (item,) = result["items"]
    assert item["node"]["name"] == "lib.helper"
    assert item["change"] == "uncompared"
