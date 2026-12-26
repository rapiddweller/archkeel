# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Explorer verdicts through MCP and HTTP."""

import hashlib
import json
import sqlite3
from concurrent.futures import ThreadPoolExecutor
from http.client import HTTPConnection
from pathlib import Path

import pytest
from core_support import HONEST, case_root
from corpus_support import Case, materialized
from test_explorer_identity import _store
from test_explorer_verdict import ENTITIES, Scan, _scan
from test_explorer_verdict import broken as broken

from archkeel.cli import core_explorer, core_only
from archkeel.cli.core_arguments import OutputMode, parse
from archkeel.exchange.core_binding import ProjectRoot
from archkeel.exchange.scan import discovery_reason
from archkeel.explorer.http.server import _ExplorerServer
from archkeel.explorer.mcp import server as explorer_mcp
from archkeel.explorer.publish import prepare as publisher
from archkeel.explorer.publish.current_store import check_store_identity
from archkeel.explorer.query.dispatch import query

pytestmark = pytest.mark.usefixtures("studio_assets")


@pytest.mark.parametrize(
    "tail",
    [b"!\n", b"\r\r\n", b"\r" * (65536 - 4096) + b"\n"],
    ids=["ordinary", "content-cr", "split-crlf"],
)
def test_source_marks_only_lines_with_omitted_bytes(
    tmp_path: Path, tail: bytes, native_schema: str
) -> None:
    exact = b"a" * 4096
    split = "b" * 4093
    source = tmp_path / "source.py"
    content = exact + b"\r\n" + exact + tail + b"keep\r\r\n" + (split + "😀").encode()
    source.write_bytes(content)

    path = tmp_path / "snapshot.sqlite"
    with sqlite3.connect(path) as db:
        _store(db, native_schema, root=tmp_path)
        db.execute(
            "INSERT INTO source_file(file_id,path,digest) VALUES (1,?,?)",
            ("source.py", hashlib.sha256(content).hexdigest()),
        )
        db.execute("INSERT INTO location(loc_id,ref_id,file_id,line) VALUES (1,'ref',1,2)")
    answer = query(path, tmp_path, "source", {"reference": "ref", "start": 1, "limit": 4})
    assert (answer["start"], answer["line"]) == (1, 2)
    assert answer["truncated_lines"] == [2, 4]
    assert answer["lines"] == [exact.decode(), exact.decode(), "keep\r", split]

    registered = {}

    class Server:
        def tool(self, operation):
            registered[operation.__name__] = operation

    explorer_mcp._query_tools(Server(), path, tmp_path)
    assert registered["source"]("ref", start=1, limit=4) == answer
    with _ExplorerServer(path, tmp_path, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            client = HTTPConnection("127.0.0.1", server.server_port, timeout=3)
            client.request("GET", "/api/v1/source?reference=ref&start=1&limit=4")
            response = client.getresponse()
            assert response.status == 200 and json.loads(response.read()) == answer
        finally:
            server.shutdown()
            running.result(timeout=3)

    omitted = len(exact) * 2 + len(b"\r\n")
    source.write_bytes(content[:omitted] + b"?" + content[omitted + 1 :])
    with pytest.raises(ValueError, match="changed"):
        query(path, tmp_path, "source", {"reference": "ref"})


def test_discovery_explorer_keeps_observations_without_a_contract(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    launched: list[tuple[object, ...]] = []
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path))
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    monkeypatch.setattr(core_explorer, "launch", lambda *args: launched.append(args) or 0)
    with case_root(HONEST) as root:
        for node_file in root.rglob(".archkeel.json"):
            node_file.rename(node_file.with_name("unused-contract.json"))
        options = parse(["explore", "--root", str(root), "--discovery", "--no-open"])
        core_only._explore(options, OutputMode.TEXT)
        _, _, project, binary, scan = launched[0]
        assert discovery_reason(project, scan)
        path, _ = publisher._prepare_snapshot(project, binary, observed=True)
        overview = query(path, root, "overview", {})
        assert overview["items"]
        assert all(item["kind"] == "module" for item in overview["items"])
        windows = query(path, root, "windows", {})
        assert windows["items"] == []
        assert windows["scoped_coverage"]
        assert query(path, root, "verify", {})["exit_code"] != 0
        with sqlite3.connect(path) as db:
            art_kind = db.execute("SELECT artifact_kind FROM snapshot_meta").fetchone()[0]
            rule_cnt = db.execute("SELECT count(*) FROM rule_verdict").fetchone()[0]
        assert art_kind == "discovery" and rule_cnt == 0
        assert not (root / "architecture-contract.json").exists()
        assert publisher._prepare_snapshot(project, binary, observed=True)[0] == path


def test_published_windows_keep_rejection_origin_and_evidence(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path))
    with materialized(Case("approved-window", "fixtures/Q-approved-window")) as root:
        project = ProjectRoot.of(root, None)

        path, _ = publisher._prepare_snapshot(project, release_core, observed=False)
        answer = query(path, root, "windows", {"component": "service"})
        registered = {}

        class Server:
            def tool(self, operation):
                registered[operation.__name__] = operation

        explorer_mcp._verdict_tools(Server(), path, root)
        assert registered["windows"]("service", limit=50) == answer
        with _ExplorerServer(path, root, 0) as server, ThreadPoolExecutor() as pool:
            running = pool.submit(server.serve_forever)
            try:
                client = HTTPConnection("127.0.0.1", server.server_port, timeout=3)
                client.request("GET", "/api/windows?component=service")
                assert json.loads(client.getresponse().read()) == answer
            finally:
                server.shutdown()
                running.result(timeout=3)
        (item,) = answer["items"]
        window = item["window"]
        assert window.get("approval") is None
        assert window["rejected_approvals"][0]["reason"] == "human_authorization_missing"
        assert window["origin"]["id"] == window["id"]
        assert window["component"]["component_id"] == "service"
        assert answer["locations"][window["evidence"][0]] == {
            "path": "src/app/service/model.py",
            "line": 4,
            "end_line": 4,
            "column": 4,
        }
        assert answer["scoped_coverage"][0]["gap_ids"] == [window["id"]]
        chk1 = check_store_identity(path, root, release_core)
        assert chk1 is not None
        assert query(path, root, "windows", {}, current=chk1.identity())["freshness"] == "fresh"

        contract = root / ".archkeel.json"
        data = json.loads(contract.read_text())
        data["declarations"]["window_patterns"][0]["entry_digest"] = "0" * 64
        contract.write_text(json.dumps(data))
        chk2 = check_store_identity(path, root, release_core)
        assert chk2 is not None
        assert query(path, root, "windows", {}, current=chk2.identity())["freshness"] == "stale"
        path, _ = publisher._prepare_snapshot(project, release_core, observed=False)
        answer = query(path, root, "windows", {"component": "service"})
        (item,) = answer["items"]
        assert item["window"].get("approval") is None
        assert item["window"]["rejected_approvals"][0]["reason"] == "digest_changed"


# Not claimed (the system document is retired, and `explore` has no `--system`): homonym modules of
# two parts keep their calls and report edges in their own part. A v6 system run decides one
# root rule set (`test_cli_system_run.py`); the Explorer reads one part at a time.


def test_real_findings_match_shared_mcp_and_http_queries(broken: Scan) -> None:
    rule = "DEP-MODEL-NO-STORE"
    answer = query(broken.snapshot, broken.root, "findings", {"rule": rule})
    registered = {}

    class Server:
        def tool(self, operation):
            registered[operation.__name__] = operation

    explorer_mcp._verdict_tools(Server(), broken.snapshot, broken.root)
    assert registered["findings"](rule) == answer
    with (
        _ExplorerServer(broken.snapshot, broken.root, 0) as server,
        ThreadPoolExecutor() as pool,
    ):
        running = pool.submit(server.serve_forever)
        try:
            client = HTTPConnection("127.0.0.1", server.server_port, timeout=3)
            client.request("GET", f"/api/findings?rule={rule}")
            response = client.getresponse()
            assert response.status == 200
            assert json.loads(response.read()) == answer
        finally:
            server.shutdown()
            running.result(timeout=3)
    [item] = answer["items"]
    with sqlite3.connect(broken.snapshot) as db:
        expected = json.loads(
            db.execute("SELECT body_json FROM violation WHERE rule=?", (rule,)).fetchone()[0]
        )
    assert "detail" not in item
    assert item["id"] == expected["id"] and item["id"]
    assert item["evidence"] == expected["evidence"] and item["evidence"]
    assert item["locations"] == expected["locations"] and item["locations"]
    assert item["source"] == expected["source"] and item["target"] == expected["target"]
    assert item["source_component"] == expected["source_component"]
    assert item["target_component"] == expected["target_component"]


@pytest.mark.parametrize("endpoint", ["from", "to", "unrelated"])
def test_real_cycle_component_filter_matches_mcp_and_http(broken: Scan, endpoint: str) -> None:
    rule = "COMPONENT-NO-CYCLES"
    with sqlite3.connect(broken.snapshot) as db:
        canonical = json.loads(
            db.execute("SELECT body_json FROM violation WHERE rule=?", (rule,)).fetchone()[0]
        )
    all_owners = {step[key] for step in canonical["path"] for key in ("from", "to")}
    assert all_owners and all_owners == set(canonical["members"])
    owners = (
        {"COMP-RENDER"}
        if endpoint == "unrelated"
        else {step[endpoint] for step in canonical["path"]}
    )
    assert owners and (endpoint != "unrelated" or owners.isdisjoint(all_owners))
    if endpoint == "unrelated":
        # A component that the snapshot does not hold is refused, not answered with no findings.
        with pytest.raises(ValueError, match="unknown component"):
            query(
                broken.snapshot, broken.root, "findings", {"rule": rule, "component": "COMP-RENDER"}
            )
        return
    registered = {}

    class Server:
        def tool(self, operation):
            registered[operation.__name__] = operation

    explorer_mcp._verdict_tools(Server(), broken.snapshot, broken.root)
    with (
        _ExplorerServer(broken.snapshot, broken.root, 0) as server,
        ThreadPoolExecutor() as pool,
    ):
        running = pool.submit(server.serve_forever)
        try:
            client = HTTPConnection("127.0.0.1", server.server_port, timeout=3)
            for owner in sorted(owners):
                answer = query(
                    broken.snapshot, broken.root, "findings", {"rule": rule, "component": owner}
                )
                assert registered["findings"](rule, owner) == answer
                client.request("GET", f"/api/findings?rule={rule}&component={owner}")
                response = client.getresponse()
                assert response.status == 200
                assert json.loads(response.read()) == answer
                if endpoint == "unrelated":
                    assert not answer["items"]
                else:
                    [item] = answer["items"]
                    assert "detail" not in item
                    assert item["id"] == canonical["id"] and item["basis"] == "proven"
                    assert item["members"] == canonical["members"]
                    assert item["path"] == canonical["path"]
        finally:
            server.shutdown()
            running.result(timeout=3)


def test_real_parse_gap_keeps_subjects_and_detail_in_mcp_and_http(
    release_core: Path, tmp_path: Path
) -> None:
    with _scan(release_core, tmp_path / "cache", {ENTITIES: "def broken(:\n"}) as scan:
        with sqlite3.connect(scan.snapshot) as db:
            gaps = [
                json.loads(r[0])
                for r in db.execute(
                    "SELECT body_json FROM collection_gap WHERE body_json IS NOT NULL"
                )
            ]
        gap = next(row for row in gaps if row.get("detail"))
        answer = query(scan.snapshot, scan.root, "unknowns", {"kind": gap["kind"]})
        item = next(row for row in answer["items"] if row["fact_id"] == gap["id"])
        assert item["subjects"] == gap["subjects"]
        assert item["detail"] == gap["detail"]
        assert item["evidence_ids"] == gap["evidence"]
        registered = {}

        class Server:
            def tool(self, operation):
                registered[operation.__name__] = operation

        explorer_mcp._verdict_tools(Server(), scan.snapshot, scan.root)
        assert registered["unknowns"](gap["kind"]) == answer
        with (
            _ExplorerServer(scan.snapshot, scan.root, 0) as server,
            ThreadPoolExecutor() as pool,
        ):
            running = pool.submit(server.serve_forever)
            try:
                client = HTTPConnection("127.0.0.1", server.server_port, timeout=3)
                client.request("GET", f"/api/unknowns?kind={gap['kind']}")
                response = client.getresponse()
                assert response.status == 200 and json.loads(response.read()) == answer
            finally:
                server.shutdown()
                running.result(timeout=3)
