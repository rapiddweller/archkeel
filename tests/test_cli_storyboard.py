# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Exercise the Studio chat boundary and the source identity used for playback."""

import json
from concurrent.futures import ThreadPoolExecutor
from http.client import HTTPConnection
from pathlib import Path

import pytest
from corpus_support import commit_tree

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.explorer.http import server as core_explorer_http
from archkeel.explorer.publish.current_store import _call_check_identity
from archkeel.explorer.snapshot.store import SnapshotIdentity


def test_story_output_does_not_invalidate_its_source(tmp_path: Path, release_core: Path) -> None:
    repo = tmp_path / "repo"
    repo.mkdir()
    source = repo / "example.py"
    source.write_text("answer = 42\n")
    (repo / "archkeel.toml").write_text("[scan]\nlanguage='python'\nroots=['.']\nnamespace=''\n")
    commit_tree(repo)
    project = ProjectRoot.top(repo)
    cache_root = tmp_path / "cache"

    def tree_identity() -> SnapshotIdentity:
        entry, _, _ = _call_check_identity(
            project,
            release_core,
            discovery=True,
            system=False,
            cache_root=cache_root,
            cached=False,
        )
        return SnapshotIdentity(entry.git_head, entry.decision_key, entry.evidence_key)

    before = tree_identity()
    folder = repo / ".archkeel" / "stories"
    folder.mkdir(parents=True)
    (folder / "example.story.json").write_text("{}")
    assert tree_identity() == before
    source.write_text("answer = 43\n")
    assert tree_identity() != before


@pytest.mark.usefixtures("studio_assets")
def test_story_routes_require_local_origin_for_creation(tmp_path: Path, monkeypatch) -> None:
    result = {"id": "example", "title": "Create order"}
    calls = []

    def create(root, snapshot, prompt, element, story, *, confirm):
        assert confirm is not None
        confirm()
        calls.append(prompt)
        return result

    def confirm():
        calls.append("check")

    monkeypatch.setattr(core_explorer_http, "create_story", create)
    monkeypatch.setattr(core_explorer_http, "list_stories", lambda root, db: [result])
    monkeypatch.setattr(core_explorer_http, "read_story", lambda root, db, key: result)
    with (
        core_explorer_http._ExplorerServer(tmp_path / "db", tmp_path, 0, confirm) as server,
        ThreadPoolExecutor() as pool,
    ):
        running = pool.submit(server.serve_forever)
        client = HTTPConnection("127.0.0.1", server.server_port, timeout=5)
        try:
            for url, expected in (
                ("/api/v1/stories", {"items": [result]}),
                ("/api/v1/stories?id=example", result),
            ):
                client.request("GET", url)
                response = client.getresponse()
                assert response.status == 200 and json.load(response) == expected
            for origin, expected in (
                (None, 403),
                ("https://example.org", 403),
                (
                    f"http://127.0.0.1:{server.server_port}",
                    201,
                ),
            ):
                headers = {"Content-Type": "application/json"}
                if origin:
                    headers["Origin"] = origin
                client.request("POST", "/api/v1/story-chat", '{"prompt":"create order"}', headers)
                response = client.getresponse()
                assert response.status == expected
                response.read()
            assert calls == ["check", "check", "create order"]
        finally:
            client.close()
            server.shutdown()
            running.result(timeout=5)
