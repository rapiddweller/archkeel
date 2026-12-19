# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""HTTP and MCP transport checks for the `proposals` operation."""

from __future__ import annotations

import json
import subprocess
from collections.abc import Iterator
from http.client import HTTPConnection
from pathlib import Path
from threading import Thread
from typing import Any

import pytest
from test_proposals_operation import SCHEMA, VALIDATOR, _sidecar

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.explorer.http import server as core_explorer_http
from archkeel.explorer.mcp import server as explorer_mcp
from archkeel.explorer.publish.current_store import _call_check_identity, current_store
from archkeel.explorer.query.proposals import SIDECAR
from archkeel.explorer.snapshot.store import SnapshotIdentity


class _Served:
    """A real Explorer server on a repository with one commit and a sidecar of its identity."""

    def __init__(
        self,
        tmp_path: Path,
        monkeypatch: pytest.MonkeyPatch,
        release_core: Path,
        *,
        measure_tree: bool,
    ) -> None:
        assets = tmp_path / "assets"
        assets.mkdir()
        for route, (file, _) in core_explorer_http._ROUTES.items():
            (assets / file).parent.mkdir(parents=True, exist_ok=True)
            (assets / file).write_bytes(route.encode())
        (assets / "explorer-tokens.css").write_bytes(b"")
        monkeypatch.setattr(core_explorer_http, "_ASSETS", assets)
        self.repo = tmp_path / "repo"
        (self.repo / "src").mkdir(parents=True)
        (self.repo / "archkeel.toml").write_text(
            "[scan]\nlanguage = 'python'\nroots = ['src']\nnamespace = 'app'\n"
        )
        (self.repo / "src/a.py").write_text("value = 1\n")
        (self.repo / ".archkeel.json").write_text(
            '{"schema": "archkeel-contract-6", "id": "r", "responsibilities": ["x"]}',
            encoding="utf-8",
        )
        for command in (
            ["init", "-q"],
            ["add", "."],
            ["-c", "user.name=t", "-c", "user.email=t@e.x", "commit", "-qm", "x"],
        ):
            subprocess.run(["git", *command], cwd=self.repo, check=True)
        self.project = ProjectRoot.of(self.repo, "archkeel.toml")
        cache = tmp_path / "cache"

        def current_tree() -> SnapshotIdentity:
            entry, _, _ = _call_check_identity(
                self.project,
                release_core,
                discovery=False,
                system=False,
                cache_root=cache,
                cached=False,
            )
            return SnapshotIdentity(entry.git_head, entry.decision_key, entry.evidence_key)

        self.current_tree = current_tree
        store = current_store(self.project, release_core, discovery=False, cache=cache)
        self.identity = store.identity()
        document = _sidecar(self.identity.revision, self.identity.source)
        document["snapshot"]["contract"] = self.identity.contract
        (self.repo / SIDECAR).write_text(json.dumps(document), encoding="utf-8")
        self.server = core_explorer_http._ExplorerServer(
            store.base_path,
            self.repo,
            0,
            None,
            current_tree if measure_tree else None,
        )
        Thread(target=self.server.serve_forever, daemon=True).start()

    def get(self) -> dict[str, Any]:
        connection = HTTPConnection("127.0.0.1", self.server.server_port, timeout=10)
        connection.request("GET", "/api/v1/proposals")
        response = connection.getresponse()
        assert response.status == 200
        reply = json.loads(response.read())
        VALIDATOR.validate(reply)
        return reply  # type: ignore[no-any-return]

    def close(self) -> None:
        self.server.shutdown()
        self.server.server_close()


@pytest.fixture
def served(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, release_core: Path
) -> Iterator[_Served]:
    server = _Served(tmp_path, monkeypatch, release_core, measure_tree=True)
    yield server
    server.close()


def test_http_serves_the_sidecar_of_the_tree_as_proposed(served: _Served) -> None:
    reply = served.get()
    assert (reply["status"], reply["reason"]) == ("proposed", None)
    assert [g["status"] for g in reply["grants"]] == ["proposed"]


def test_http_refuses_the_sidecar_after_a_source_edit_without_a_new_scan(served: _Served) -> None:
    (served.repo / "src/a.py").write_text("value = 2\n")
    reply = served.get()
    assert (reply["status"], reply["reason"]) == ("refused", "tree_changed")
    assert reply["grants"] == reply["operations"] == reply["gaps"] == []


def test_http_refuses_the_sidecar_after_a_contract_edit_without_a_new_scan(served: _Served) -> None:
    (served.repo / ".archkeel.json").write_text(
        '{"schema": "archkeel-contract-6", "id": "r", "responsibilities": ["changed"]}',
        encoding="utf-8",
    )
    assert served.get()["reason"] == "tree_changed"


def test_http_refuses_an_invalid_contract(served: _Served) -> None:
    (served.repo / ".archkeel.json").write_text('{"schema":"archkeel-contract-6"}')
    connection = HTTPConnection("127.0.0.1", served.server.server_port, timeout=10)
    try:
        connection.request("GET", "/api/v1/proposals")
        assert connection.getresponse().status == 409
    finally:
        connection.close()


def test_http_refuses_the_sidecar_when_the_tree_cannot_be_measured(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, release_core: Path
) -> None:
    served = _Served(tmp_path, monkeypatch, release_core, measure_tree=False)
    try:
        assert served.get()["reason"] == "tree_unknown"
    finally:
        served.close()


# --- the same query over MCP ----------------------------------------------------------------------


def _mcp_tool(served: _Served, *, measure_tree: bool = True) -> Any:
    registered: dict[str, Any] = {}

    class Server:
        def tool(self, operation: Any) -> None:
            registered[operation.__name__] = operation

    current = served.current_tree if measure_tree else None
    explorer_mcp._verdict_tools(Server(), served.server.snapshot, served.repo, current)
    return registered["proposals"]


def test_mcp_answers_with_the_same_reply_as_http(served: _Served) -> None:
    answer = _mcp_tool(served)()
    VALIDATOR.validate(answer)
    assert answer == served.get()
    assert answer["status"] == "proposed"


def test_mcp_refuses_a_stale_sidecar_by_name_like_http(served: _Served) -> None:
    (served.repo / "src/a.py").write_text("value = 2\n")
    answer = _mcp_tool(served)()
    assert (answer["status"], answer["reason"]) == ("refused", "tree_changed")
    assert answer == served.get()
    assert answer["grants"] == answer["operations"] == answer["gaps"] == []


def test_mcp_refuses_an_unknown_tree_by_name(served: _Served) -> None:
    answer = _mcp_tool(served, measure_tree=False)()
    assert (answer["status"], answer["reason"]) == ("refused", "tree_unknown")


def test_mcp_refuses_another_identity_invalid_and_unreadable_sidecars_by_name(
    served: _Served,
) -> None:
    tool = _mcp_tool(served)
    path = served.repo / SIDECAR
    document = json.loads(path.read_text())
    document["snapshot"]["source"] = "older"
    path.write_text(json.dumps(document))
    assert tool()["reason"] == "identity_mismatch"
    path.write_text("{not json")
    assert tool()["reason"] == "invalid"
    path.unlink()
    path.mkdir()
    assert tool()["reason"] == "unreadable"


def test_the_mcp_tool_and_the_schema_say_what_an_identity_match_means(served: _Served) -> None:
    sentence = "identity match only means the proposal belongs to this snapshot"
    assert sentence in " ".join((_mcp_tool(served).__doc__ or "").split())
    assert "matching identity means only that the proposal belongs to this snapshot" in " ".join(
        SCHEMA["description"].split()
    )
    assert "no authorization and no authentic measurement" in SCHEMA["description"]


def test_a_new_source_file_in_a_new_directory_changes_the_identity_and_the_sidecar_does_not(
    served: _Served,
) -> None:
    repo = served.repo
    before = served.current_tree()
    (repo / SIDECAR).write_text(json.dumps(_sidecar()), encoding="utf-8")
    assert served.current_tree() == before
    (repo / "src/newdir" / "deeper").mkdir(parents=True)
    (repo / "src/newdir" / "deeper" / "c.py").write_text("value = 3\n")
    assert served.current_tree() != before
