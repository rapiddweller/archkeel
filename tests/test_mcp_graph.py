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

from archkeel.exchange.store_schema import RelationResolution
from archkeel.explorer.records.locations import location_reference
from archkeel.explorer.source._cypher import GraphBudgetExceeded
from archkeel.explorer.source.call_evidence import (
    CallQuery,
    DefinitionQuery,
    read_calls,
    read_definitions,
)
from archkeel.explorer.source.compare import compare
from archkeel.explorer.source.graph import (
    GraphQuery,
    graph_schema,
    query_graph,
)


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
    (row,) = query_graph(graph, GraphQuery(query, {"target": "parse_integer"}))["items"]
    assert row["a.name"] == "helper" and row["b.qualified_name"] == "lib.parse_integer"
    assert row["r.resolution"] == "source_candidate"
    assert row["r.binding"] == {"kind": "compiler_signature"}
    assert row["r.line"] == 2
    assert row["r.evidence"][0]["part"] == "demo" and row["r.evidence"][0]["reference"]
    assert query_graph(graph, GraphQuery(query, {"target": "' OR 1=1 --"}))["items"] == []
    assert query_graph(
        graph,
        GraphQuery(
            "MATCH (a)-[r:CALLS]->(b) "
            "RETURN b.name, count(DISTINCT a) AS callers, count(*) AS sites, "
            "min(r.line) AS first, max(r.line) AS last, sum(r.line) AS total "
            "ORDER BY callers DESC LIMIT 1"
        ),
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
    copy_site = "INSERT INTO code.code_relation_evidence SELECT * FROM relation_evidence "
    graph.execute(copy_site + "WHERE relation_id=?", (key,))
    query = GraphQuery("MATCH (a)-[r:CALLS]->(b) WHERE r.id=$id RETURN r.evidence", {"id": key})
    (row,) = query_graph(graph, query)["items"]
    assert row["r.evidence"] == [{"path": "extra.ts", "line": 19, "reference": ref, "part": "demo"}]
    matches = read_calls(graph, CallQuery("INTEGER"))["items"]
    assert [(hit["path"], hit["line"]) for hit in matches] == [("extra.ts", 19), ("lib.ts", 2)]
    assert matches[0]["id"] == key and matches[0]["reference"] == ref
    assert read_calls(graph, CallQuery("INTEGER", "extra.ts"))["items"] == [matches[0]]
    assert read_calls(graph, CallQuery("INTEGER", "lib.ts"))["items"] == [matches[1]]
    graph.execute("UPDATE code.code_relation_evidence SET seq=1")
    missing = read_calls(graph, CallQuery("INTEGER"))["items"][0]
    assert missing["id"] == key
    assert missing["path"] is missing["line"] is missing["reference"] is None
    assert not read_calls(graph, CallQuery("INTEGER", "extra.ts"))["items"]


def test_call_target_survives_without_a_caller(graph: sqlite3.Connection) -> None:
    graph.execute("UPDATE relation SET source='module:lib' WHERE fact_id='0'")
    hit, other = read_calls(graph, CallQuery("helper", "lib.ts"))["items"]
    assert hit["line"] == 1 and hit["caller"] is None
    assert hit["caller_name"] is None and hit["caller_reason"] == "module_level"
    assert hit["callee"] == 'definition@["demo","helper"]'
    assert hit["resolution"] is RelationResolution.SOURCE_CANDIDATE
    assert other["line"] == 3 and other["caller"] == 'definition@["demo","parse_integer"]'
    assert other["caller_reason"] is None
    assert read_calls(graph, CallQuery("helper", "other.ts")) == {"items": [], "truncated": False}
    graph.execute("UPDATE relation SET source='' WHERE fact_id='0'")
    empty = read_calls(graph, CallQuery("helper", "lib.ts"))["items"][0]
    assert empty["caller"] is None and empty["caller_reason"] == "missing_caller_id"
    graph.execute("UPDATE relation SET source='module@lib' WHERE fact_id='0'")
    at_mod = read_calls(graph, CallQuery("helper", "lib.ts"), code_layer=False)["items"][0]
    assert at_mod["caller"] is None and at_mod["caller_reason"] == "module_level"
    assert at_mod["caller_name"] is None


def test_unknown_test_status_stays_unknown(graph: sqlite3.Connection) -> None:
    graph.execute("UPDATE element SET is_test=NULL WHERE name='lib.parse_integer'")
    page = read_definitions(graph, DefinitionQuery("PARSE", "lib.ts"))
    assert [(item["line"], item["is_test"]) for item in page["items"]] == [(1, True), (3, None)]
    tests = read_definitions(graph, DefinitionQuery("parse", tests_only=True))
    assert tests == {"items": [page["items"][0]], "truncated": False}


def test_call_budget_needs_one_more_match_to_mark_truncation(graph: sqlite3.Connection) -> None:
    insert = "INSERT INTO relation(id,source,kind,body) VALUES (?, 'module:lib', 'call', ?)"
    body = '{"expression":"pending"}'
    graph.executemany(insert, ((f"site:{n:04d}", body) for n in range(1000)))
    query = CallQuery("pending")
    page = read_calls(graph, query)
    assert len(page["items"]) == 1000 and not page["truncated"]
    assert page["items"][0]["reference"] is None
    graph.execute(insert, ("site:1000", body))
    assert read_calls(graph, query) == {"items": page["items"], "truncated": True}


def test_bounded_trails_direction_and_join(graph: sqlite3.Connection) -> None:
    assert query_graph(
        graph,
        GraphQuery(
            "MATCH (t:Test)-[:CALLS*1..5]->(f) WHERE f.name='parse_integer' "
            "RETURN DISTINCT t.name, t.path"
        ),
    )["items"] == [{"t.name": "test_parse", "t.path": "lib.ts"}]
    assert query_graph(
        graph,
        GraphQuery(
            "MATCH (a:Method)<-[:CALLS]-(h)<-[:CALLS]-(t:Test) "
            "WHERE NOT (a.name = 'helper' OR t.part IS NULL) "
            "RETURN DISTINCT a.name, h.name, t.is_test"
        ),
    )["items"] == [{"a.name": "parse_integer", "h.name": "helper", "t.is_test": True}]
    assert query_graph(
        graph,
        GraphQuery(
            "MATCH (a:Test)-[:CALLS]-(b), (b)-[:CALLS]->(m:Method) "
            "WHERE a.name STARTS WITH 'test' AND b.name CONTAINS 'elp' "
            "RETURN count(m) AS paths"
        ),
    )["items"] == [{"paths": 2}]
    assert (
        query_graph(graph, GraphQuery("MATCH (a:Test)-[:CALLS*5..9]->(b) RETURN b.name"))["items"]
        == []
    )


def test_file_inventory_and_gaps(graph: sqlite3.Connection) -> None:
    assert "HAS_GAP" in graph_schema()["relationships"]
    assert query_graph(
        graph,
        GraphQuery(
            "MATCH (a:File)-[:HAS_GAP]->(g:Gap) WHERE a.path ENDS WITH '.ts' "
            "RETURN a.status,g.line,g.reason,g.evidence"
        ),
    )["items"] == [
        {"a.status": "partial", "g.line": 4, "g.reason": "dynamic", "g.evidence": "other"}
    ]
    assert query_graph(
        graph,
        GraphQuery(
            "MATCH (a:File)-[:DEFINES]->(f:Definition) WHERE f.is_test=true RETURN f.name, a.tests"
        ),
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
        query_graph(graph, GraphQuery(query))
    assert query_graph(graph, GraphQuery("MATCH (d:Definition) RETURN count(*) AS total"))[
        "items"
    ] == [{"total": 4}]


def test_query_budget_keeps_the_connection_usable(graph: sqlite3.Connection) -> None:
    result = query_graph(
        graph, GraphQuery("MATCH (a),(b),(c),(d),(e) RETURN a.id,b.id,c.id,d.id,e.id")
    )
    assert result["truncated"] and len(result["items"]) == 1000
    with pytest.raises(GraphBudgetExceeded, match="work budget"):
        query_graph(
            graph,
            GraphQuery("MATCH (a),(b),(c),(d),(e),(f),(g),(h),(i),(j),(k),(l) RETURN count(*)"),
        )
    assert query_graph(graph, GraphQuery("MATCH (n:Module) RETURN n.name"))["items"] == [
        {"n.name": "lib"}
    ]


def test_oversized_graph_cell_does_not_imply_absence(graph: sqlite3.Connection) -> None:
    graph.execute("UPDATE code.code_file SET reason=?", ("é" * (2**21 + 1),))
    result = query_graph(graph, GraphQuery("MATCH (f:File) RETURN f.reason"))
    assert result == {"items": [], "truncated": True, "reason": "graph_byte_budget"}
    assert query_graph(graph, GraphQuery("MATCH (f:File) RETURN f.path"))["items"] == [
        {"f.path": "lib.ts"}
    ]


def test_reused_file_binding_selects_the_same_relationships(graph: sqlite3.Connection) -> None:
    for pattern in (
        "(f)-[:DEFINES]->(d:Definition)",
        "(d:Definition)<-[:DEFINES]-(f)",
        "(d:Definition)-[:DEFINES]-(f)",
        "(f)-[:CONTAINS]->(d:Definition)",
    ):
        query = f"MATCH (f:File) MATCH {pattern} RETURN d.name"
        assert query_graph(graph, GraphQuery(query))["items"] == [
            {"d.name": name} for name in ("helper", "other", "parse_integer", "test_parse")
        ]
    gaps = "MATCH (f:File) MATCH (g:Gap)<-[:HAS_GAP]-(f) RETURN g.reason"
    assert query_graph(graph, GraphQuery(gaps))["items"] == [{"g.reason": "dynamic"}]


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


def test_whole_records_restore_canonical_columns(graph: sqlite3.Connection) -> None:
    def one(pattern: str, **params: str) -> dict:
        (row,) = query_graph(graph, GraphQuery("MATCH " + pattern, params))["items"]
        return row

    module = one("(n:Module) RETURN n")["n"]
    assert module["id"] == 'module@["demo","lib"]'
    assert (module["name"], module["kind"], module["parent"]) == ("lib", "module", "system")
    assert module["path"] == "lib.ts"

    key = 'relation:call:["demo","1"]'
    pattern = "(a)-[r:CALLS]->(b:Method) WHERE r.id=$id"
    row = one(f"{pattern} RETURN a, r, b, r.id, b.name, b.qualified_name", id=key)
    edge = row["r"]
    assert edge["id"] == row["r.id"]
    assert edge["source"] == row["a"]["id"] and edge["target"] == row["b"]["id"]
    assert edge["kind"] == "call" and edge["evidence"][0]["line"] == 2
    assert row["b"]["name"] == row["b.qualified_name"] == "lib.parse_integer"
    assert row["b"]["display_name"] == row["b.name"] == "parse_integer"
    reverse = one("(b:Method)-[r:CALLS]-(a) WHERE r.id=$id RETURN r", id=key)
    assert reverse["r"] == edge

    gap = one("(f:File)-[r:HAS_GAP]->(g:Gap) RETURN f, r, g")
    assert gap["f"]["id"] == gap["r"]["source"]
    assert gap["g"]["id"] == gap["r"]["target"]
    assert gap["f"]["name"] == "lib.ts" and gap["g"]["kind"] == "unresolved"
    assert gap["g"]["fact_id"] == "open"

    graph.execute("UPDATE code.code_file_gap SET body=NULL")
    linked = one("(f:File)-[r:HAS_GAP]->(g:Gap) RETURN g, r")
    bare = linked["g"]
    assert bare["evidence"] == linked["r"]["evidence"][0]["evidence"] == "other"
    assert bare["id"] == gap["g"]["id"] and bare["fact_id"] is None
    assert (bare["reason"], bare["line"]) == ("dynamic", 4)


def test_undirected_gap_lookup_stays_in_budget(graph: sqlite3.Connection) -> None:
    for n in range(1, 500):
        graph.execute("INSERT INTO code.code_file(path,status) VALUES (?, 'partial')", (str(n),))
        graph.execute(
            "INSERT INTO code.code_file_gap(seq,path,kind,reason) VALUES (?,?,'gap','x')",
            (n, str(n)),
        )
    query = GraphQuery("MATCH (f:File)-[r:HAS_GAP]-(g:Gap) RETURN r.id")
    page = query_graph(graph, query)
    assert not page["truncated"] and len(page["items"]) == 500


def test_late_file_callers_use_endpoint_index_within_budget(graph: sqlite3.Connection) -> None:
    """#3283: late CALLS targeting one file must not scan relation_kind_res across every edge."""
    n_el, n_rel, n_late = 10_000, 60_000, 13
    graph.executemany(
        "INSERT OR IGNORE INTO source_file(file_id,path) VALUES (?,?)",
        [(i + 10, f"pkg/mod_{i}.py") for i in range(500)] + [(999, "example/operations.py")],
    )
    graph.executemany(
        "INSERT INTO location(loc_id,ref_id,file_id,line,end_line,col) VALUES (?,?,?,?,?,?)",
        [(i + 10, f"bulk:{i}", (i % 500) + 10, (i % 200) + 1, None, None) for i in range(n_el)]
        + [(n_el + 10, "bulk:target", 999, 10, None, None)],
    )
    graph.executemany(
        "INSERT INTO element(id,name,kind,parent,part,language,source_loc_id,is_test,body) "
        "VALUES (?,?, 'function', 'module:bulk', 'demo', 'python', ?, 0, ?)",
        [
            (f"definition@bulk_{i}", f"bulk_{i}", i + 10, json.dumps({"display_name": f"bulk_{i}"}))
            for i in range(n_el)
        ]
        + [("definition@target_op", "target_op", n_el + 10, '{"display_name":"target_op"}')],
    )
    rels = [
        (
            f"relation:call:bulk:{i}",
            f"definition@bulk_{i % n_el}",
            f"definition@bulk_{(i * 7) % n_el}",
            "call",
            "demo",
            "source_candidate",
            f"b{i}",
            (i % n_el) + 10,
            1,
            '{"expression":"bulk"}',
        )
        for i in range(n_rel - n_late)
    ] + [
        (
            f"relation:call:late:{i}",
            f"definition@bulk_{i % n_el}",
            "definition@target_op",
            "call",
            "demo",
            "source_candidate",
            f"l{i}",
            (i % n_el) + 10,
            1,
            '{"expression":"target_op"}',
        )
        for i in range(n_late)
    ]
    graph.executemany(
        "INSERT INTO relation(id,source,target,kind,part,resolution,fact_id,loc_id,"
        "evidence_count,body) VALUES (?,?,?,?,?,?,?,?,?,?)",
        rels,
    )
    graph.executemany(
        "INSERT INTO relation_evidence VALUES (?,0,?,NULL,'demo',?)",
        [(r[0], r[7], r[6]) for r in rels],
    )

    count_q = (
        "MATCH (a)-[r:CALLS]->(b) WHERE b.path = 'example/operations.py' "
        "RETURN b.name, COUNT(r) AS calls ORDER BY calls DESC LIMIT 25"
    )
    list_q = (
        "MATCH (a)-[r:CALLS]->(b) WHERE b.path = 'example/operations.py' "
        "RETURN a.path, b.name LIMIT 10"
    )
    count_page = query_graph(graph, GraphQuery(count_q))
    assert count_page == {"items": [{"b.name": "target_op", "calls": 13}], "truncated": False}
    list_page = query_graph(graph, GraphQuery(list_q))
    assert not list_page["truncated"] and len(list_page["items"]) == 10
    assert all(row["b.name"] == "target_op" and row["a.path"] for row in list_page["items"])

    ev_page = query_graph(
        graph,
        GraphQuery(
            "MATCH (a)-[r:CALLS]->(b) WHERE b.path = 'example/operations.py' "
            "AND r.resolution = 'source_candidate' RETURN a.name, r.line, r.evidence LIMIT 10"
        ),
    )
    assert not ev_page["truncated"] and len(ev_page["items"]) == 10
    assert all(row["r.line"] and row["r.evidence"] for row in ev_page["items"])

    point_page = query_graph(
        graph,
        GraphQuery(
            "MATCH (a)-[r:CALLS]->(b) WHERE r.id = 'relation:call:late:0' "
            "RETURN a.name, b.name, r.line"
        ),
    )
    assert len(point_page["items"]) == 1 and point_page["items"][0]["b.name"] == "target_op"

    zero_page = query_graph(
        graph,
        GraphQuery(
            "MATCH (a)-[r:CALLS]->(b) WHERE b.path = 'nonexistent/file.py' "
            "RETURN a.path, b.name LIMIT 10"
        ),
    )
    assert zero_page == {"items": [], "truncated": False}

    both_page = query_graph(
        graph,
        GraphQuery(
            "MATCH (a)-[r:CALLS]->(b) WHERE a.id IS NOT NULL AND b.id IS NOT NULL "
            "RETURN COUNT(r) AS n"
        ),
    )
    assert both_page == {"items": [{"n": n_rel + 4}], "truncated": False}

    both_selective = query_graph(
        graph,
        GraphQuery(
            "MATCH (a)-[r:CALLS]->(b) WHERE a.name = 'bulk_0' AND b.path = 'example/operations.py' "
            "RETURN a.name, b.name"
        ),
    )
    assert both_selective == {
        "items": [{"a.name": "bulk_0", "b.name": "target_op"}],
        "truncated": False,
    }

    # Check the compiled query plan locks endpoint lookup before relation scanning.
    from archkeel.explorer.source._cypher import parse
    from archkeel.explorer.source.graph import _Compiler

    compiler = _Compiler({})
    sql = compiler.compile(parse(list_q))
    plan = " | ".join(r[-1] for r in graph.execute("EXPLAIN QUERY PLAN " + sql, compiler.values))
    assert "inbound (target=?)" in plan and "relation_kind_res" not in plan

    # A relationship ID lookup must not materialize broad node predicates first.
    id_q = (
        "MATCH (a)-[r:CALLS]->(b) WHERE r.id = 'relation:call:late:0' AND b.kind = 'function' "
        "RETURN a.id, b.id"
    )
    id_page = query_graph(graph, GraphQuery(id_q))
    assert len(id_page["items"]) == 1
    id_comp = _Compiler({})
    id_sql = id_comp.compile(parse(id_q))
    id_plan = " | ".join(
        r[-1] for r in graph.execute("EXPLAIN QUERY PLAN " + id_sql, id_comp.values)
    )
    assert "MATERIALIZE" not in id_plan and "sqlite_autoindex_relation_1 (id=?)" in id_plan

    # A non-selective r.id guard must keep endpoint pushdown on the selective b.path query.
    guard_q = (
        "MATCH (a)-[r:CALLS]->(b) WHERE b.path = 'example/operations.py' AND r.id IS NOT NULL "
        "RETURN a.path, b.name LIMIT 10"
    )
    guard_page = query_graph(graph, GraphQuery(guard_q))
    assert len(guard_page["items"]) == 10 and not guard_page["truncated"]
    guard_comp = _Compiler({})
    guard_sql = guard_comp.compile(parse(guard_q))
    guard_plan = " | ".join(
        r[-1] for r in graph.execute("EXPLAIN QUERY PLAN " + guard_sql, guard_comp.values)
    )
    assert "inbound (target=?" in guard_plan and "relation_kind_res" not in guard_plan

    # A negated r.id comparison must also keep endpoint pushdown on the selective b.path query.
    neq_q = (
        "MATCH (a)-[r:CALLS]->(b) WHERE b.path = 'example/operations.py' "
        "AND NOT (r.id = 'excluded') RETURN a.path, b.name LIMIT 10"
    )
    neq_page = query_graph(graph, GraphQuery(neq_q))
    assert len(neq_page["items"]) == 10 and not neq_page["truncated"]
    neq_comp = _Compiler({})
    neq_sql = neq_comp.compile(parse(neq_q))
    neq_plan = " | ".join(
        r[-1] for r in graph.execute("EXPLAIN QUERY PLAN " + neq_sql, neq_comp.values)
    )
    assert "inbound (target=?" in neq_plan and "relation_kind_res" not in neq_plan

    # A node-only LIMIT query must stream without materializing every node.
    node_q = "MATCH (a) WHERE a.id IS NOT NULL RETURN a.id LIMIT 10"
    node_page = query_graph(graph, GraphQuery(node_q))
    assert len(node_page["items"]) == 10 and not node_page["truncated"]
    node_comp = _Compiler({})
    node_sql = node_comp.compile(parse(node_q))
    node_plan = " | ".join(
        r[-1] for r in graph.execute("EXPLAIN QUERY PLAN " + node_sql, node_comp.values)
    )
    assert "MATERIALIZE" not in node_plan


def test_has_gap_with_filtered_file_keeps_automatic_index(graph: sqlite3.Connection) -> None:
    """CODEX-5084455874: synthetic HAS_GAP has no endpoint index so unary + must not disable it."""
    count = 3_000
    q = "MATCH (f:File)-[r:HAS_GAP]->(g:Gap) WHERE f.status = 'partial' RETURN COUNT(r) AS n"
    before = query_graph(graph, GraphQuery(q))["items"][0]["n"]
    graph.executemany(
        "INSERT INTO code.code_file("
        "path,part,language,digest,status,reason,source_state,source_calls_state,"
        "definitions,imports,calls,tests,unlinked_calls) "
        "VALUES (?,'demo','python','d','partial',NULL,'complete','complete',0,0,0,0,0)",
        [(f"pkg/gap_{i}.py",) for i in range(count)],
    )
    graph.executemany(
        "INSERT INTO code.code_file_gap("
        "path,part,seq,kind,reason,line,end_line,col,evidence_id,body) "
        "VALUES (?,'demo',?,'unparsed','syntax',1,1,0,'ev','{}')",
        [(f"pkg/gap_{i}.py", i + 10) for i in range(count)],
    )
    page = query_graph(graph, GraphQuery(q))
    assert page == {"items": [{"n": before + count}], "truncated": False}
    from archkeel.explorer.source._cypher import parse
    from archkeel.explorer.source.graph import _Compiler

    comp = _Compiler({})
    sql = comp.compile(parse(q))
    plan = " | ".join(r[-1] for r in graph.execute("EXPLAIN QUERY PLAN " + sql, comp.values))
    assert "AUTOMATIC" in plan and "INDEX" in plan, plan


@pytest.mark.parametrize(
    ("body", "expected"),
    [
        ({"binding": "direct"}, "direct"),
        ({"binding": "123"}, "123"),
        ({"binding": "true"}, "true"),
        ({"binding": "null"}, "null"),
        ({"binding": 42}, 42),
        ({"binding": True}, True),
        ({"binding": None}, None),
        ({"connector": {"binding": None}, "binding": "fallback"}, "fallback"),
        ({"connector": {"binding": "plain-http"}, "binding": {"kind": "other"}}, "plain-http"),
        ({"binding": {"kind": "written_name"}}, {"kind": "written_name"}),
    ],
)
def test_graph_binding_preserves_json_types(
    graph: sqlite3.Connection, body: dict[str, object], expected: object
) -> None:
    """Issue #3018: plain-text and scalar bindings must not crash or change type on projection."""
    src, dst = graph.execute("SELECT id FROM element LIMIT 2").fetchall()
    rel_id = f"binding-type-{id(body)}"
    graph.execute(
        "INSERT INTO code.code_relation(id, part, fact_id, kind, source, target, resolution, body) "
        "VALUES (?, 'demo', ?, 'call', ?, ?, 'source_candidate', ?)",
        (rel_id, rel_id, src[0], dst[0], json.dumps(body)),
    )
    try:
        page = query_graph(
            graph,
            GraphQuery("MATCH ()-[r:CALLS]->() WHERE r.id = $id RETURN r.binding", {"id": rel_id}),
        )
        assert page == {"items": [{"r.binding": expected}], "truncated": False}
        if expected == "direct":
            filtered = query_graph(
                graph,
                GraphQuery(
                    "MATCH ()-[r:CALLS]->() WHERE r.id = $id AND r.binding = 'direct' "
                    "RETURN r.binding",
                    {"id": rel_id},
                ),
            )
            assert filtered == {"items": [{"r.binding": "direct"}], "truncated": False}
    finally:
        graph.execute("DELETE FROM code.code_relation WHERE id = ?", (rel_id,))


def test_graph_binding_order_by_keeps_numeric_order(graph: sqlite3.Connection) -> None:
    """Issue #3018: ORDER BY on JSON-projected numeric bindings sorts numerically, not as text."""
    src, dst = graph.execute("SELECT id FROM element LIMIT 2").fetchall()
    ids = []
    for val in (10, 2):
        rel_id = f"binding-order-{val}"
        ids.append(rel_id)
        graph.execute(
            "INSERT INTO code.code_relation("
            "id, part, fact_id, kind, source, target, resolution, body"
            ") VALUES (?, 'demo', ?, 'call', ?, ?, 'source_candidate', ?)",
            (rel_id, rel_id, src[0], dst[0], json.dumps({"binding": val})),
        )
    try:
        q = (
            "MATCH ()-[r:CALLS]->() WHERE r.id STARTS WITH 'binding-order-' "
            "RETURN r.binding AS b ORDER BY b LIMIT 1"
        )
        assert query_graph(graph, GraphQuery(q))["items"] == [{"b": 2}]
    finally:
        for rel_id in ids:
            graph.execute("DELETE FROM code.code_relation WHERE id = ?", (rel_id,))
