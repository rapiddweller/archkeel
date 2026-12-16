# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT

import asyncio
import hashlib
import sqlite3
from collections.abc import Iterator
from contextlib import closing
from pathlib import Path

import pytest
from mcp_support import PYTHON_LOGIC, client_for, python_project

from archkeel.explorer.code.graph import graph_schema, query_graph
from archkeel.explorer.query.dispatch import populate
from archkeel.explorer.source.compare import compare

pytest.importorskip("antlr4_cypher")


@pytest.fixture(params=[["other"]])
def graph(tmp_path: Path, request: pytest.FixtureRequest) -> Iterator[sqlite3.Connection]:
    """Two calls to the same helper, an open call and a cycle with a private test."""
    symbols = ["test_parse", "helper", "parse_integer", "other"]
    calls = [
        ("test_parse", "helper"),
        ("helper", "parse_integer"),
        ("helper", "parse_integer"),
        ("parse_integer", "helper"),
        ("other", None),
    ]
    evidence = request.param
    topology = {
        "observed_only": True,
        "code_index": True,
        "version": 1,
        "components": [],
        "modules": [],
        "edges": [],
        "explorer": [
            {
                "language": "typescript",
                "part": "demo",
                "files": [{"path": "lib.ts", "module": "lib"}],
                "symbols": [
                    {
                        "kind": "method" if name == "parse_integer" else "function",
                        "module": "lib",
                        "id": name,
                        "qualified_name": f"lib.{name}",
                        "is_test": name == "test_parse",
                        "evidence_ids": evidence if name == "other" else [name],
                    }
                    for name in symbols
                ],
                "calls": [
                    {
                        "id": str(i),
                        "source_definition_id": src,
                        "target_definition_id": dst,
                        "targets": [dst] if dst else [],
                        "status": "partially_resolved" if dst else "unknown",
                        "expression": dst or "dynamic",
                        "evidence_ids": [src],
                    }
                    for i, (src, dst) in enumerate(calls)
                ],
            }
        ],
        "locations": {
            name: {"path": "lib.ts", "line": i, "end_line": i} for i, name in enumerate(symbols, 1)
        },
        "collection_gaps": [
            {
                "id": "open",
                "part": "demo",
                "kind": "unresolved",
                "reason": "dynamic",
                "evidence": ["other"],
            }
        ],
    }
    with closing(sqlite3.connect(":memory:", uri=True)) as db:
        data = b"test_parse\nhelper\nparse_integer\nother\n"
        (tmp_path / "lib.ts").write_bytes(data)
        populate(db, topology, tmp_path, file_digests={"lib.ts": hashlib.sha256(data).hexdigest()})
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


def test_observation_is_separate_from_static_candidates(
    graph: sqlite3.Connection, tmp_path: Path
) -> None:
    from archkeel.explorer.code.traces import Trace, ingest

    store = tmp_path / "trace.sqlite3"
    for snapshot in ("baseline", "current"):
        ingest(
            graph,
            store,
            snapshot,
            snapshot + "-run",
            "pytest",
            [Trace(path=["lib.test_parse", "lib.parse_integer"], count=12)],
        )
    result = query_graph(
        graph,
        "MATCH (a:Test)-[r:OBSERVED_CALL]->(b) "
        "RETURN a.name, b.name, r.run_id, r.count, r.resolution",
        {},
        trace_path=store,
        snapshot="current",
    )
    assert result["items"] == [
        {
            "a.name": "test_parse",
            "b.name": "parse_integer",
            "r.run_id": "current-run",
            "r.count": 12,
            "r.resolution": "observed",
        }
    ]
    assert query_graph(graph, "MATCH (a:Test)-[:CALLS]->(b) RETURN b.name", {})["items"] == [
        {"b.name": "helper"}
    ]


def test_query_budget_keeps_the_connection_usable(graph: sqlite3.Connection) -> None:
    result = query_graph(graph, "MATCH (a),(b),(c),(d),(e) RETURN a.id,b.id,c.id,d.id,e.id", {})
    assert result["truncated"] and len(result["items"]) == 1000
    with pytest.raises(ValueError, match="work budget"):
        query_graph(
            graph, "MATCH (a),(b),(c),(d),(e),(f),(g),(h),(i),(j),(k),(l) RETURN count(*)", {}
        )
    assert query_graph(graph, "MATCH (n:Module) RETURN n.name", {})["items"] == [{"n.name": "lib"}]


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
    python_project(peer)

    async def drive() -> None:
        async with client_for(
            root, tmp_path / "cache", "--code", "--compare-root", str(peer)
        ) as client:

            async def tool(name: str, **args: object) -> dict:
                return (await client.call_tool(name, args)).structured_content

            schema = await tool("get_graph_schema")
            assert {"CALLS", "OBSERVED_CALL", "IMPORTS"} <= set(schema["relationships"])
            coverage = await tool(
                "check_index_coverage", paths=["tests/test_logic.py", "missing.txt"]
            )
            files = {f["path"]: f for f in coverage["items"]}
            assert files["missing.txt"]["status"] == "missing"
            assert files["tests/test_logic.py"]["tests"] == 3
            original = coverage["snapshot"]
            assert (await tool("compare_graphs", mode="repository"))["items"] == []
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
            edge = static["items"][0]
            args = {
                "snapshot": original,
                "run_id": "pytest1",
                "label": "pytest",
                "traces": [{**edge, "count": 3}, {"path": [edge["caller"], "missing"]}],
            }
            answer = await tool("ingest_traces", **args)
            assert answer["items"] == [{"symbol": "missing", "reason": "unknown"}]
            assert answer["bound_pairs"] == 1 and not answer["replayed"]
            assert (await tool("ingest_traces", **args))["replayed"]
            observed = "MATCH (a)-[r:OBSERVED_CALL]->(b) RETURN r.count AS n"
            assert (await tool("query_graph", query=observed))["items"] == [{"n": 3}]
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
                "compare_graphs", mode="snapshot", base=original, target=delta["target"]
            )
            assert saved["items"] == delta["items"]
            assert (await tool("query_graph", query=observed))["items"] == []
            assert (await client.call_tool("ingest_traces", args, raise_on_error=False)).is_error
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
        "DELETE FROM code_body WHERE id IN (SELECT id FROM element WHERE name='lib.helper')"
    )
    result = compare(graph, graph, ["node"], [])
    (item,) = result["items"]
    assert item["node"]["name"] == "lib.helper"
    assert item["change"] == "uncompared"


def test_trace_replay_rejects_conflicts_and_preserves_every_step(
    graph: sqlite3.Connection, tmp_path: Path
) -> None:
    from archkeel.explorer.code.traces import Trace, ingest

    path = tmp_path / "run.db"
    chain = ["lib.test_parse", "lib.helper", "lib.parse_integer"]
    first = ingest(graph, path, "s", "id", "label", [Trace(path=chain, count=2)])
    assert first["bound_pairs"] == 2
    with pytest.raises(ValueError, match="different"):
        ingest(graph, path, "s", "id", "label", [Trace(path=chain[:2])])
    with pytest.raises(ValueError, match="positive"):
        ingest(graph, path, "s", "id2", "label", [Trace(path=chain, count=0)])
    result = query_graph(
        graph,
        "MATCH (a)-[r:OBSERVED_CALL]->(b) "
        "RETURN r.trace_index,r.step,r.steps,a.name,b.name,r.count ORDER BY r.step",
        {},
        trace_path=path,
        snapshot="s",
    )
    assert result["items"] == [
        {
            "r.trace_index": 0,
            "r.step": step,
            "r.steps": 2,
            "a.name": caller,
            "b.name": callee,
            "r.count": 2,
        }
        for step, (caller, callee) in enumerate(
            [("test_parse", "helper"), ("helper", "parse_integer")]
        )
    ]
