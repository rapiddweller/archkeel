# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Explorer verdicts through MCP and HTTP."""

import hashlib
import json
import sqlite3
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
from http.client import HTTPConnection
from pathlib import Path
from urllib.parse import urlencode

import pytest
from core_support import EMPTY_GRAPH, HONEST, case_root, run
from corpus_support import Case, commit_tree, materialized
from test_cli_native_python_imports import component
from test_explorer_verdict import ENTITIES, Scan, _scan
from test_explorer_verdict import broken as broken

from archkeel import explorer_mcp
from archkeel.cli import core_explorer, core_only
from archkeel.cli.core_arguments import Options, OutputMode, parse
from archkeel.cli.core_binding import ProjectRoot
from archkeel.cli.core_explorer_http import _ExplorerServer
from archkeel.cli.core_explorer_identity import current_identity
from archkeel.explorer_queries import query
from archkeel.explorer_store import SnapshotIdentity, publish_snapshot

pytestmark = pytest.mark.usefixtures("studio_assets")


@pytest.mark.parametrize(
    "tail",
    [b"!\n", b"\r\r\n", b"\r" * (65536 - 4096) + b"\n"],
    ids=["ordinary", "content-cr", "split-crlf"],
)
def test_source_marks_only_lines_with_omitted_bytes(tmp_path: Path, tail: bytes) -> None:
    exact = b"a" * 4096
    split = "b" * 4093
    source = tmp_path / "source.py"
    content = exact + b"\r\n" + exact + tail + b"keep\r\r\n" + (split + "😀").encode()
    source.write_bytes(content)

    def write(db: sqlite3.Connection) -> None:
        db.execute("CREATE TABLE analysis(root TEXT,coverage TEXT)")
        db.execute("INSERT INTO analysis VALUES (?, '{}')", (str(tmp_path),))
        db.execute("CREATE TABLE location(id TEXT,path TEXT,line INTEGER,digest TEXT)")
        db.execute(
            "INSERT INTO location VALUES ('ref', 'source.py', 2, ?)",
            (hashlib.sha256(content).hexdigest(),),
        )

    path = tmp_path / "snapshot.sqlite"
    publish_snapshot(path, SnapshotIdentity("rev", "contract", "tree"), write, "UNKNOWN")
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
    with _ExplorerServer(path, tmp_path, None, 0) as server, ThreadPoolExecutor() as pool:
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
        (root / "architecture-contract.json").rename(root / "unused-contract.json")
        options = parse(["explore", "--root", str(root), "--discovery", "--no-open"])
        core_only._explore(options, OutputMode.TEXT)
        _, _, project, binary, scan, report = launched[0]
        assert report is None
        path, _ = core_explorer._prepare_snapshot(project, binary, scan, observed=True)
        overview = query(path, root, "overview", {})
        assert overview["items"]
        assert all(item["kind"] == "module" for item in overview["items"])
        windows = query(path, root, "windows", {})
        assert windows["items"] == []
        assert windows["scoped_coverage"]
        assert query(path, root, "verify", {})["exit_code"] != 0
        with sqlite3.connect(path) as db:
            frame = json.loads(db.execute("SELECT document FROM frame").fetchone()[0])
        assert frame["mode"] == "discovery" and frame["outcome"] == "completed"
        assert "status" not in frame and "rules" not in frame
        assert not (root / "architecture-contract.json").exists()
        calls = []

        def rescan(target: ProjectRoot):
            calls.append(True)
            return scan(target)

        assert core_explorer._prepare_snapshot(project, binary, rescan, observed=True)[0] != path
        assert calls == [True]


def test_published_windows_keep_rejection_origin_and_evidence(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path))
    with materialized(Case("approved-window", "fixtures/Q-approved-window")) as root:
        project = ProjectRoot.of(root, None)

        def scan(target: ProjectRoot):
            return core_only._exchange_scan(
                Options(topology=True, explorer=True), target, release_core, []
            )

        path, _ = core_explorer._prepare_snapshot(project, release_core, scan, observed=False)
        answer = query(path, root, "windows", {"component": "COMP-SERVICE"})
        registered = {}

        class Server:
            def tool(self, operation):
                registered[operation.__name__] = operation

        explorer_mcp._verdict_tools(Server(), path, root)
        assert registered["windows"]("COMP-SERVICE", limit=50) == answer
        with _ExplorerServer(path, root, None, 0) as server, ThreadPoolExecutor() as pool:
            running = pool.submit(server.serve_forever)
            try:
                client = HTTPConnection("127.0.0.1", server.server_port, timeout=3)
                client.request("GET", "/api/windows?component=COMP-SERVICE")
                assert json.loads(client.getresponse().read()) == answer
            finally:
                server.shutdown()
                running.result(timeout=3)
        (item,) = answer["items"]
        window = item["window"]
        assert window.get("approval") is None
        assert window["rejected_approvals"][0]["reason"] == "human_authorization_missing"
        assert window["origin"]["id"] == window["id"]
        assert window["component"]["component_id"] == "COMP-SERVICE"
        assert window["evidence"][0] in answer["locations"]
        assert answer["scoped_coverage"][0]["gap_ids"] == [window["id"]]
        current = current_identity(project, release_core)
        assert query(path, root, "windows", {}, current=current)["freshness"] == "fresh"

        contract = root / "architecture-contract.json"
        data = json.loads(contract.read_text())
        data["declarations"]["window_patterns"][0]["entry_digest"] = "0" * 64
        contract.write_text(json.dumps(data))
        current = current_identity(project, release_core)
        assert query(path, root, "windows", {}, current=current)["freshness"] == "stale"
        path, _ = core_explorer._prepare_snapshot(project, release_core, scan, observed=False)
        answer = query(path, root, "windows", {"component": "COMP-SERVICE"})
        (item,) = answer["items"]
        assert item["window"].get("approval") is None
        assert item["window"]["rejected_approvals"][0]["reason"] == "digest_changed"


def test_real_system_gap_parts_and_fail_match_mcp_and_http(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path))
    with materialized(Case("system", "fixtures/H-uml-typescript")) as root:
        source = root / "src/core.ts"
        source.write_text('import "./missing";\n' + source.read_text())
        contract = json.loads((root / "architecture-contract.json").read_text())
        contract["schema_version"] = "3.26.0"
        contract["declarations"] = {}
        parts = []
        for part in ("shop", "control"):
            contract["components"][0]["id"] = f"{part}-component"
            contract["components"][0]["packages"] = [part]
            contract["components"][0]["public"] = []
            contract["rules"] = [
                {
                    "id": f"{part}-FILE",
                    "kind": "file_size",
                    "source": {"include": ["src/core.ts"]},
                    "max_lines": 1,
                    "rationale": "Limit lines.",
                    "provenance": ["docs/target.md"],
                    "decided_by": "architect",
                }
            ]
            (root / f"{part}.json").write_text(json.dumps(contract))
            (root / f"{part}.toml").write_text(
                f'[scan]\nlanguage = "typescript"\nroots = ["src"]\nnamespace = "{part}"\n'
                f'contract = "{part}.json"\ntsconfig = "tsconfig.json"\n'
            )
            parts.append(
                {
                    "id": part,
                    "title": part,
                    "config": f"{part}.toml",
                    "responsibilities": ["Check code."],
                    "forbidden_responsibilities": ["Change code."],
                    "provides": ["Verdict."],
                }
            )
        (root / "system.json").write_text(
            json.dumps(
                {
                    "schema_version": "archkeel-system-contract-1",
                    "kind": "system",
                    "title": "Example",
                    "parts": parts,
                    "interfaces": [],
                    "rules": [],
                }
            )
        )
        project = ProjectRoot.of(root, "system.json")

        def scan(target: ProjectRoot):
            return core_only._exchange_scan(
                Options(config=target.config, topology=True, explorer=True),
                target,
                release_core,
                [],
            )

        snapshot, _ = core_explorer._prepare_snapshot(project, release_core, scan, observed=False)
        with sqlite3.connect(snapshot) as db:
            frame = json.loads(db.execute("SELECT document FROM frame").fetchone()[0])
        assert frame["status"] == "FAIL"
        assert frame["rules"]["shop-FILE"][1] == "FAIL"
        gaps = frame["collection_gaps"]
        assert {gap["part"] for gap in gaps} == {"shop", "control"}
        assert all(
            gap["id"]
            in next(row for row in frame["coverage"] if row["part"] == gap["part"])["gap_ids"]
            for gap in gaps
        )
        assert query(snapshot, root, "findings", {"rule": "shop-FILE"})["total"] == 1
        answer = query(snapshot, root, "unknowns", {"kind": "source_resolution_gap"})
        assert {(item["part"], item["fact_id"]) for item in answer["items"]} == {
            (gap["part"], gap["id"]) for gap in gaps
        }
        registered = {}

        class Server:
            def tool(self, operation):
                registered[operation.__name__] = operation

        explorer_mcp._verdict_tools(Server(), snapshot, root)
        assert registered["unknowns"]("source_resolution_gap") == answer
        with _ExplorerServer(snapshot, root, None, 0) as server, ThreadPoolExecutor() as pool:
            running = pool.submit(server.serve_forever)
            try:
                client = HTTPConnection("127.0.0.1", server.server_port, timeout=3)
                client.request("GET", "/api/unknowns?kind=source_resolution_gap")
                response = client.getresponse()
                assert response.status == 200
                assert json.loads(response.read()) == answer
            finally:
                server.shutdown()
                running.result(timeout=3)


@pytest.mark.parametrize(("decided", "exit_code"), [(False, 2), (True, 0)])
def test_real_system_homonyms_keep_calls_and_report_edges_in_their_part(
    release_core: Path,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    decided: bool,
    exit_code: int,
) -> None:
    root = tmp_path / "source"
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    parts = []
    for part in ("one", "two"):
        package = root / part / "app"
        package.mkdir(parents=True)
        (package / "__init__.py").write_text("")
        (package / "consumer.py").write_text(
            "from app.provider import serve\n\ndef run():\n    return serve()\n"
        )
        (package / "provider.py").write_text(f"def serve():\n    return {part!r}\n")
        (root / f"{part}.toml").write_text(
            f'[scan]\nlanguage = "python"\nroots = ["{part}"]\nnamespace = "app"\n'
            f'contract = "{part}.json"\n'
        )
        (root / f"{part}.json").write_text(
            json.dumps(
                {
                    "schema_version": "2.2.0",
                    "components": [component(part, ["app"])],
                    "rules": [
                        {
                            "id": f"{part}-CYCLES",
                            "kind": "no_component_cycles",
                            "rationale": "Keep the boundary.",
                            "provenance": ["p"],
                            "decided_by": "architect",
                        }
                    ]
                    if decided
                    else [],
                }
            )
        )
        parts.append(
            {
                "id": part,
                "title": part,
                "config": f"{part}.toml",
                "responsibilities": ["Check these modules."],
                "forbidden_responsibilities": ["Check another part."],
                "provides": ["The result."],
            }
        )
    (root / "p").write_text(EMPTY_GRAPH)
    (root / "pyproject.toml").write_text('[project]\nrequires-python = ">=3.11"\n')
    (root / "system.json").write_text(
        json.dumps(
            {
                "schema_version": "archkeel-system-contract-1",
                "kind": "system",
                "title": "Module names by part",
                "parts": parts,
                "interfaces": [],
                "rules": [],
            }
        )
    )
    commit_tree(root)
    project = ProjectRoot.of(root, "system.json")

    def scan(target: ProjectRoot):
        return core_only._exchange_scan(
            Options(config=target.config, topology=True, explorer=True), target, release_core, []
        )

    snapshot, _ = core_explorer._prepare_snapshot(project, release_core, scan, observed=False)
    registered = {}

    class Server:
        def tool(self, operation):
            registered[operation.__name__] = operation

    explorer_mcp._query_tools(Server(), snapshot, root)
    consumers = query(snapshot, root, "search", {"text": "app.consumer"})["items"]
    providers = query(snapshot, root, "search", {"text": "app.provider.serve"})["items"]
    assert {row["part"] for row in providers} == {"one", "two"}
    with _ExplorerServer(snapshot, root, None, 0) as server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            for part in ("one", "two"):
                (module,) = (
                    row for row in consumers if row["part"] == part and row["kind"] == "module"
                )
                (function,) = query(snapshot, root, "children", {"parent": module["id"]})["items"]
                (provider,) = (row for row in providers if row["part"] == part)
                args = {"element": function["id"], "direction": "out", "kind": "call"}
                answer = query(snapshot, root, "relations", args)
                (call,) = answer["items"]
                assert (call["part"], call["target"]) == (part, provider["id"])
                assert call["source_definition_id"] == function["fact_id"]
                assert call["target_definition_id"] == provider["fact_id"]
                assert registered["relations"](**args) == answer
                with closing(HTTPConnection("127.0.0.1", server.server_port, timeout=3)) as client:
                    client.request("GET", "/api/relations?" + urlencode(args))
                    response = client.getresponse()
                    assert response.status == 200 and json.loads(response.read()) == answer
        finally:
            server.shutdown()
            running.result(timeout=3)

    report = tmp_path / "system.html"
    code, result = run(
        "report", "--root", str(root), "--config", "system.json", "--output", str(report)
    )
    assert code == exit_code, result
    data = json.loads(
        report.read_text().split('id="flow-data" type="application/json">')[1].split("</script>")[0]
    )
    atlas = data["atlas"]
    assert {
        (atlas["modules"][source]["path"], atlas["modules"][target]["path"])
        for source, target, *_ in atlas["cells"]
    } == {(f"{part}/app/consumer.py", f"{part}/app/provider.py") for part in ("one", "two")}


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
        _ExplorerServer(broken.snapshot, broken.root, None, 0) as server,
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
        frame = json.loads(db.execute("SELECT document FROM frame").fetchone()[0])
    assert item["detail"] == frame["details"][rule][0]
    assert item["detail"]["id"]
    assert item["detail"]["fact_ids"]
    assert item["detail"]["evidence"]


@pytest.mark.parametrize("endpoint", ["source_component", "target_component", "unrelated"])
def test_real_cycle_component_filter_matches_mcp_and_http(broken: Scan, endpoint: str) -> None:
    rule = "COMPONENT-NO-CYCLES"
    with sqlite3.connect(broken.snapshot) as db:
        frame = json.loads(db.execute("SELECT document FROM frame").fetchone()[0])
    detail = frame["details"][rule][0]
    all_owners = {
        step[key] for step in detail["path"] for key in ("source_component", "target_component")
    }
    assert None not in all_owners and all_owners
    owners = (
        {"COMP-RENDER"} if endpoint == "unrelated" else {step[endpoint] for step in detail["path"]}
    )
    assert owners and (endpoint != "unrelated" or owners.isdisjoint(all_owners))
    registered = {}

    class Server:
        def tool(self, operation):
            registered[operation.__name__] = operation

    explorer_mcp._verdict_tools(Server(), broken.snapshot, broken.root)
    with (
        _ExplorerServer(broken.snapshot, broken.root, None, 0) as server,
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
                    assert item["detail"] == detail and item["basis"] == "proven"
        finally:
            server.shutdown()
            running.result(timeout=3)


def test_real_parse_gap_keeps_subjects_and_detail_in_mcp_and_http(
    release_core: Path, tmp_path: Path
) -> None:
    with _scan(release_core, tmp_path / "cache", {ENTITIES: "def broken(:\n"}) as scan:
        with sqlite3.connect(scan.snapshot) as db:
            frame = json.loads(db.execute("SELECT document FROM frame").fetchone()[0])
        gap = next(row for row in frame["collection_gaps"] if row.get("detail"))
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
            _ExplorerServer(scan.snapshot, scan.root, None, 0) as server,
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
