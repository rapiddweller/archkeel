# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Exercise the Explorer through its public CLI and localhost HTTP surface."""

from concurrent.futures import ThreadPoolExecutor
from http.client import HTTPConnection
from pathlib import Path
from threading import Barrier

import pytest
from corpus_support import commit_tree

from archkeel.cli import core_only
from archkeel.cli.commands import Command as CoreCommand
from archkeel.cli.core_arguments import parse
from archkeel.exchange import scan as scan_request
from archkeel.exchange.core_binding import ProjectRoot
from archkeel.exchange.core_frame import CoreFrame, Status
from archkeel.exchange.core_topology import LIMITS, frame_topology
from archkeel.explorer.http import server as core_explorer_http
from archkeel.explorer.snapshot.core_explorer_identity import fingerprint


def test_explorer_flags() -> None:
    options = parse(["explore", "--port", "9000", "--no-open", "--config", "system.json"])
    assert options.command is CoreCommand.EXPLORE
    assert options.port == 9000
    assert options.no_open and options.config_given
    with pytest.raises(ValueError, match="port"):
        parse(["explore", "--port", "65536"])


@pytest.mark.parametrize("flag", ["--scip", "--no-scip"])
def test_explorer_rejects_removed_scip_flags(flag: str) -> None:
    with pytest.raises(ValueError, match="unknown arguments"):
        parse(["explore", flag])


@pytest.mark.parametrize("command", ["explore", "studio"])
def test_explorer_accepts_a_project_path_and_rejects_two_roots(command: str) -> None:
    assert parse([command, "../repo", "--no-open"]).root == Path("../repo")
    assert parse([command, "--no-open", "../repo"]).root == Path("../repo")
    assert parse([command, "--root", "../repo"]).root == Path("../repo")
    with pytest.raises(ValueError, match="either a project path or --root"):
        parse([command, "../repo", "--root", "../other"])
    with pytest.raises(ValueError, match="either a project path or --root"):
        parse([command, "--root", "../other", "../repo"])


def test_studio_dispatches_and_shows_explorer_help(
    monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    monkeypatch.setattr(
        core_only, "_explore", lambda options, mode: 7 if options.root == Path("repo") else 8
    )
    assert core_only.run(["studio", "repo"]) == 7
    assert core_only.run(["studio", "--help"]) == 0
    assert "studio" in capsys.readouterr().out


def test_explorer_does_not_draft_a_contract(
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    monkeypatch: pytest.MonkeyPatch,
    release_core: Path,
) -> None:
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path.parent / "cache"))
    assert core_only.run(["explore", "--root", str(tmp_path), "--json"]) == 2
    assert "Git work tree with a commit" in capsys.readouterr().out
    assert not list(tmp_path.iterdir())


def test_fingerprint_uses_the_selected_project_directory(tmp_path: Path) -> None:
    root = tmp_path / "nested" / "project"
    stories = root / ".archkeel" / "stories"
    stories.mkdir(parents=True)
    (root / "archkeel.toml").write_text("")
    source = root / "app.py"
    source.write_text("value = 1\n")
    outside = tmp_path / "outside.txt"
    outside.write_text("outside\n")
    binary = tmp_path / "core"
    binary.write_text("core")
    commit_tree(tmp_path)

    project = ProjectRoot.of(root, None)
    original, files = fingerprint(project, binary)
    assert set(files) == {"app.py", "archkeel.toml"}
    outside.write_text("changed\n")
    (stories / "example.story.json").write_text("{}")
    assert fingerprint(project, binary) == (original, files)
    source.write_text("value = 2\n")
    assert fingerprint(project, binary)[0] != original


@pytest.mark.usefixtures("studio_assets")
def test_explore_asks_the_core_for_no_report_page_and_serves_none(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    """The standalone HTML report is gone: the scan request names the Explorer, never a page."""
    root = tmp_path / "project"
    root.mkdir()
    (root / "archkeel.toml").write_text("")
    (root / ".archkeel.json").write_text("{}")
    (root / "app.py").write_text("value = 1\n")
    commit_tree(root)
    binary = tmp_path / "core"
    binary.write_text("core")
    calls: list[dict[str, object]] = []

    def exchange(
        options: scan_request.ScanOptions, project: ProjectRoot, _binary: Path, _sink: list[bytes]
    ) -> tuple[bytes, CoreFrame]:
        calls.append(scan_request._request(options, project))
        document = {
            "scope": "complete",
            "collection_gaps": [],
            "verification": {
                "findings": [],
                "unknown": [],
                "counts": {"PASS": 0, "CONDITIONAL_PASS": 0, "FAIL": 0, "UNKNOWN": 0},
                "gaps_count": 0,
            },
            "self_test": {"collect": {"contract_files": {".archkeel.json": {}}}},
            "topology": {
                "version": 1,
                "complete": True,
                "truncated": False,
                "gaps": [],
                "budgets": dict(LIMITS),
                "total": {key: 0 for key in LIMITS},
                "components": [],
                "modules": [],
                "edges": [],
                "component_edges": [],
                "requires": [],
                "layers": [],
            },
        }
        return b"", CoreFrame(
            document=document,
            engine="core",
            status=Status.UNKNOWN,
            scope="complete",
            rules={},
            violations={},
            explained={},
            beyond={},
            gaps=(),
            missing=(),
            topology=frame_topology(document, {}),
        )

    serve = core_explorer_http._ExplorerServer.serve_forever
    seen: dict[str, int] = {}

    def exercise(server: core_explorer_http._ExplorerServer) -> None:
        def status(route: str) -> int:
            connection = HTTPConnection("127.0.0.1", server.server_port, timeout=5)
            try:
                connection.request("GET", route)
                return connection.getresponse().status
            finally:
                connection.close()

        with ThreadPoolExecutor(1) as pool:
            running = pool.submit(serve, server)
            try:
                seen["page"] = status("/")
                seen["report"] = status("/report")
                seen["gaps"] = status("/archkeel-gaps-" + "0" * 64 + ".json")
            finally:
                server.shutdown()
                running.result(timeout=5)

    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.setattr(core_only, "locate_core", lambda: binary)
    monkeypatch.setattr(scan_request, "exchange_scan", exchange)
    monkeypatch.setattr(core_explorer_http._ExplorerServer, "serve_forever", exercise)
    code = core_only.run(["explore", "--root", str(root), "--no-open", "--port", "0", "--json"])
    assert code == 0, capsys.readouterr().out
    assert len(calls) == 1 and calls[0]["explorer"] is True and not calls[0].get("html")
    assert seen == {"page": 200, "report": 404, "gaps": 404}


@pytest.mark.usefixtures("studio_assets")
def test_explorer_serves_parallel_browser_assets(tmp_path: Path) -> None:
    routes = list(core_explorer_http._ROUTES)[1:]
    barrier = Barrier(len(routes))
    with core_explorer_http._ExplorerServer(tmp_path / "snapshot", tmp_path, 0) as server:
        with ThreadPoolExecutor(max_workers=len(routes) + 1) as pool:
            running = pool.submit(server.serve_forever)

            def fetch(route: str) -> int:
                connection = HTTPConnection("127.0.0.1", server.server_port, timeout=5)
                try:
                    barrier.wait()
                    connection.request("GET", route)
                    response = connection.getresponse()
                    response.read()
                    return response.status
                finally:
                    connection.close()

            try:
                assert list(pool.map(fetch, routes)) == [200] * len(routes)
            finally:
                server.shutdown()
                running.result()


@pytest.mark.usefixtures("studio_assets")
def test_explorer_queries_are_read_only(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    def query(
        path: Path, root: Path, operation: str, arguments: dict[str, object], **options: object
    ) -> dict[str, object]:
        assert path == tmp_path / "snapshot.sqlite3"
        assert root == tmp_path
        if operation == "source":
            raise ValueError("source changed since scan")
        assert operation == "children"
        return {"items": [arguments]}

    monkeypatch.setattr(core_explorer_http, "query", query)
    with (
        core_explorer_http._ExplorerServer(
            tmp_path / "snapshot.sqlite3",
            tmp_path,
            0,
        ) as server,
        ThreadPoolExecutor() as pool,
    ):
        running = pool.submit(server.serve_forever)
        try:
            client = HTTPConnection("127.0.0.1", server.server_port, timeout=3)

            def request(
                path: str, headers: dict[str, str] | None = None, method: str = "GET"
            ) -> tuple[int, bytes]:
                client.request(method, path, headers=headers or {})
                response = client.getresponse()
                return response.status, response.read()

            monkeypatch.setattr(core_explorer_http, "_ASSETS", tmp_path / "after-upgrade")
            code, body = request("/")
            assert code == 200 and b'type="module" src="/explorer-app.js"' in body
            assert request("/explorer-app.js")[0] == 200
            assert request("/api/studio-api.js")[0] == 200
            assert request("/explorer-startup.js")[0] == 404
            assert request("/report")[0] == 404
            assert request("/explorer-tokens.css")[0] == 200
            assert b"--surface-0:" in request("/explorer-tokens.css")[1]
            code, body = request("/api/v1/children?parent=system")
            assert code == 200 and b'"parent": "system"' in body
            assert request("/api/children?parent=a&parent=b")[0] == 400
            code, body = request("/api/v1/source?reference=x")
            assert code == 409 and b"source changed since scan" in body
            assert request("/api/children", {"Host": "example.org"})[0] == 403
            assert request("/api/children", {"Origin": "https://example.org"})[0] == 403
            assert request("/api/children", {"Sec-Fetch-Site": "cross-site"})[0] == 403
            assert request("/api/children", method="POST")[0] == 405
            assert request("/api/anything")[0] == 404
        finally:
            server.shutdown()
            running.result(timeout=3)


def test_studio_system_flag_parsing_and_snapshot_isolation(tmp_path: Path) -> None:
    parsed = parse(["studio", ".", "--system", "--config", "native/archkeel.toml"])
    assert parsed.system is True
    for bad in (
        ["studio", ".", "--system", "--target"],
        ["studio", ".", "--system", "--discovery", "--config", "native/archkeel.toml"],
    ):
        with pytest.raises(ValueError, match="--system"):
            parse(bad)

    (tmp_path / "archkeel.toml").write_text("[scan]\nlanguage = 'python'\n", encoding="utf-8")
    commit_tree(tmp_path)
    binary = tmp_path / "core"
    binary.write_bytes(b"core")
    project = ProjectRoot.of(tmp_path, "archkeel.toml")
    part_id = fingerprint(project, binary, system=False)[0]
    system_id = fingerprint(project, binary, system=True)[0]
    assert part_id != system_id


@pytest.mark.parametrize("command", ["studio", "explore"])
def test_studio_and_explore_target_json_report_invoked_command_name(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
    command: str,
) -> None:
    import json

    from archkeel.cli import core_explorer
    from archkeel.explorer.publish import target as core_target

    root = tmp_path / "empty"
    root.mkdir()
    binary = tmp_path / "core"
    binary.write_bytes(b"core")
    response = {
        "schema_version": "archkeel-core-contract-2",
        "outcome": "completed",
        "contract_schema": None,
        "contract": None,
        "revision": {"digest": "a" * 64, "files": {}},
        "git_head": None,
        "dirty": None,
        "issues": [],
        "components": [],
        "requires": [],
        "layers": [],
        "rules": [],
        "declarations": None,
    }

    class Server:
        server_port = 1234

        def __init__(self, path: Path, *_args: object) -> None:
            self.snapshot = path

        def __enter__(self) -> "Server":
            return self

        def __exit__(self, *_args: object) -> None:
            return None

        def set_rescan(self, *_args: object) -> None:
            pass

        def serve_forever(self) -> None:
            pass

    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.setattr(core_only, "locate_core", lambda: binary)
    monkeypatch.setattr(core_target, "confirm", lambda _: None)
    monkeypatch.setattr(
        core_target, "exchange", lambda *_a, **_k: (json.dumps(response).encode(), 0)
    )
    monkeypatch.setattr(core_explorer, "open_server", Server)
    assert core_only.run([command, "--target", "--root", str(root), "--json", "--no-open"]) == 0
    result = json.loads(capsys.readouterr().out)
    assert result["command"] == command
    assert result["root"] == str(root)


def test_mcp_main_passes_archkeel_version_to_fastmcp(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    import json
    import sys

    from mcp_recording import record_server

    from archkeel.exchange import core_binary
    from archkeel.explorer.mcp import server as explorer_mcp
    from archkeel.explorer.publish import prepare
    from archkeel.explorer.publish import target as core_target

    root = tmp_path / "empty"
    root.mkdir()
    binary = tmp_path / "core"
    binary.write_bytes(b"core")
    response = {
        "schema_version": "archkeel-core-contract-2",
        "outcome": "completed",
        "contract_schema": None,
        "contract": None,
        "revision": {"digest": "a" * 64, "files": {}},
        "git_head": None,
        "dirty": None,
        "issues": [],
        "components": [],
        "requires": [],
        "layers": [],
        "rules": [],
        "declarations": None,
    }
    seen: dict[str, object] = {}

    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    record_server(monkeypatch, seen=seen)
    monkeypatch.setattr(sys, "argv", ["archkeel-mcp", "--target", "--root", str(root)])
    monkeypatch.setattr(prepare, "locate_core", lambda: binary)
    monkeypatch.setattr(core_target, "confirm", lambda _: None)
    monkeypatch.setattr(
        core_target, "exchange", lambda *_a, **_k: (json.dumps(response).encode(), 0)
    )
    explorer_mcp.main()
    assert seen == {
        "name": "ArchKeel Explorer",
        "version": core_binary.installed_version(),
        "transport": "stdio",
    }
