# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""One Studio for each repository root: a second start reuses the running one (AD-3925)."""

from __future__ import annotations

import json
from collections.abc import Iterator
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
from http.client import HTTPConnection
from pathlib import Path

import pytest

from archkeel.cli import core_explorer, core_explorer_http, core_explorer_instance
from archkeel.cli.core_arguments import parse
from archkeel.cli.core_binding import ProjectRoot
from archkeel.cli.core_explorer_http import _ExplorerServer
from archkeel.cli.core_explorer_instance import record, running_url


@pytest.fixture(autouse=True)
def isolated_cache(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))


@contextmanager
def studio(root: Path) -> Iterator[int]:
    assets = root.parent / "assets"
    for route in core_explorer_http._ROUTES.values():
        (assets / route[0]).parent.mkdir(parents=True, exist_ok=True)
        (assets / route[0]).write_text("<html></html>")
    server = _ExplorerServer(root / "none.sqlite3", root, 0, assets_dir=assets)
    with server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        try:
            yield server.server_port
        finally:
            server.shutdown()
            running.result(timeout=5)


def get(port: int, path: str) -> tuple[int, bytes]:
    client = HTTPConnection("127.0.0.1", port, timeout=5)
    client.request("GET", path, headers={"Host": f"127.0.0.1:{port}"})
    answer = client.getresponse()
    return answer.status, answer.read()


def make_root(tmp_path: Path, name: str) -> Path:
    root = (tmp_path / name).resolve()
    root.mkdir()
    return root


def test_one_port_serves_the_studio_page_and_names_its_root(tmp_path: Path) -> None:
    root = make_root(tmp_path, "repo")
    with studio(root) as port:
        status, page = get(port, "/")
        assert status == 200 and b"<html" in page.lower()
        status, body = get(port, "/api/v1/studio")
        assert status == 200 and json.loads(body)["root"] == str(root)


def test_a_second_start_reuses_the_live_studio_of_the_same_root(
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    root = make_root(tmp_path, "repo")
    monkeypatch.setattr(
        core_explorer, "_open_server", lambda *_a, **_k: pytest.fail("a second server started")
    )
    with studio(root) as port:
        marker = record(root, port, "default")
        options = parse(["studio", "--no-open", "--json", "--root", str(root)])
        assert (
            core_explorer.reuse_running(
                options, core_explorer.OutputMode.JSON, ProjectRoot.top(root)
            )
            == 0
        )
        shown = json.loads(capsys.readouterr().out)
        assert shown["url"] == f"http://127.0.0.1:{port}/" and shown["reused"] is True
        # A different shape does not reuse it; an explicit port always starts a new server.
        other = parse(["studio", "--no-open", "--target", "--root", str(root)])
        assert running_url(root, "target") is None
        assert (
            core_explorer.reuse_running(other, core_explorer.OutputMode.JSON, ProjectRoot.top(root))
            is None
        )
        forced = parse(["studio", "--no-open", "--port", "9", "--root", str(root)])
        assert (
            core_explorer.reuse_running(
                forced, core_explorer.OutputMode.JSON, ProjectRoot.top(root)
            )
            is None
        )
        core_explorer_instance.forget(marker)
        assert running_url(root, "default") is None


def test_a_dead_port_or_a_foreign_process_is_stale(tmp_path: Path) -> None:
    root = make_root(tmp_path, "repo")
    with studio(root) as port:
        record(root, port, "default")
        assert running_url(root, "default") is not None
        # The record names another pid than the server that answers: not this Studio.
        path = record(root, port, "default")
        body = json.loads(path.read_text())
        path.write_text(json.dumps(body | {"pid": body["pid"] + 1}))
        assert running_url(root, "default") is None
    record(root, port, "default")  # the server has stopped: the port is dead
    assert running_url(root, "default") is None


def test_different_roots_keep_independent_studios(tmp_path: Path) -> None:
    first, second = make_root(tmp_path, "one"), make_root(tmp_path, "two")
    with studio(first) as port_one, studio(second) as port_two:
        record(first, port_one, "default")
        record(second, port_two, "default")
        assert running_url(first, "default") == f"http://127.0.0.1:{port_one}/"
        assert running_url(second, "default") == f"http://127.0.0.1:{port_two}/"
        # A record that points at the server of another root is refused.
        record(first, port_two, "default")
        assert running_url(first, "default") is None


def test_restart_stops_the_running_studio_before_a_new_start(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = make_root(tmp_path, "repo")
    stopped: list[Path] = []
    monkeypatch.setattr(core_explorer, "stop_running", stopped.append)
    options = parse(["studio", "--no-open", "--restart", "--root", str(root)])
    assert (
        core_explorer.reuse_running(options, core_explorer.OutputMode.JSON, ProjectRoot.top(root))
        is None
    )
    assert stopped == [root]
