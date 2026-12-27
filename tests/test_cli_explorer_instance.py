# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""One Studio for each repository root: a second start reuses the running one (AD-3925)."""

from __future__ import annotations

import json
from collections.abc import Iterator
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack, contextmanager, nullcontext
from http.client import HTTPConnection
from pathlib import Path

import pytest

from archkeel.cli import core_explorer
from archkeel.cli.core_arguments import parse
from archkeel.exchange.core_binding import ProjectRoot
from archkeel.exchange.core_frame import CoreError
from archkeel.explorer.http import instance as core_explorer_instance
from archkeel.explorer.http import server as core_explorer_http
from archkeel.explorer.http.instance import (
    SHUTDOWN_PATH,
    TOKEN_HEADER,
    new_token,
    record,
    running_url,
    stop_running,
)
from archkeel.explorer.http.server import StudioServer
from archkeel.explorer.http.state import StudioState
from archkeel.explorer.snapshot.store import SnapshotIdentity

SHAPE = "default:archkeel.toml"


@pytest.fixture(autouse=True)
def isolated_cache(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))


@contextmanager
def studio(root: Path, *, recorded: str | None = SHAPE) -> Iterator[StudioServer]:
    """A real Studio server; with `recorded` it is recorded as `archkeel studio` records it."""
    assets = root.parent / "assets"
    for route in core_explorer_http._ROUTES.values():
        (assets / route[0]).parent.mkdir(parents=True, exist_ok=True)
        (assets / route[0]).write_text("<html></html>")
    token = new_token()
    server = StudioServer(root / "none.sqlite3", root, 0, assets_dir=assets, token=token)
    with server, ThreadPoolExecutor() as pool:
        running = pool.submit(server.serve_forever)
        if recorded is not None:
            record(root, recorded, server.server_port, token)
        try:
            yield server
        finally:
            server.shutdown()
            running.result(timeout=5)


def call(port: int, method: str, path: str, headers: dict[str, str] | None = None) -> int:
    client = HTTPConnection("127.0.0.1", port, timeout=5)
    sent = {"Host": f"127.0.0.1:{port}", "Origin": f"http://127.0.0.1:{port}"}
    client.request(method, path, headers=sent | (headers or {}))
    return client.getresponse().status


def make_root(tmp_path: Path, name: str) -> Path:
    root = (tmp_path / name).resolve()
    root.mkdir()
    return root


def project(root: Path) -> ProjectRoot:
    return ProjectRoot.top(root)


def test_one_port_serves_the_studio_page_and_names_its_root(tmp_path: Path) -> None:
    root = make_root(tmp_path, "repo")
    with studio(root, recorded=None) as server:
        assert call(server.server_port, "GET", "/") == 200
        assert call(server.server_port, "GET", "/api/v1/studio") == 200


def test_concurrent_start_waits_for_identity_or_refuses_a_second_server(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = make_root(tmp_path, "repo")
    options = parse(["studio", "--target", "--no-open", "--root", str(root)])
    shape = core_explorer._shape(options, project(root))
    starts = []

    def prepare(*args):
        starts.append(root)
        if len(starts) == 1:
            with pytest.raises(CoreError, match="another Studio"):
                start()
            with studio(root, recorded=shape):
                assert start() == 0
        raise CoreError("started preparation")

    def start():
        return core_explorer.launch_target(
            options, core_explorer.OutputMode.TEXT, project(root), root
        )

    monkeypatch.setattr(core_explorer, "prepare_target", prepare)
    monkeypatch.setattr(core_explorer_instance, "_START_SECONDS", 0)
    for _ in range(2):
        with pytest.raises(CoreError, match="started preparation"):
            start()
    assert starts == [root, root]


def test_a_second_start_reuses_the_live_studio_of_the_same_root(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    root = make_root(tmp_path, "repo")
    options = parse(["studio", "--no-open", "--json", "--root", str(root)])
    shape = core_explorer._shape(options, project(root))
    with studio(root, recorded=shape) as server, ExitStack() as owner:
        port = server.server_port
        assert (
            core_explorer.reuse_running(
                options, core_explorer.OutputMode.JSON, project(root), owner
            )
            == 0
        )
        shown = json.loads(capsys.readouterr().out)
        assert shown["url"] == f"http://127.0.0.1:{port}/" and shown["reused"] is True
        for argv in (["--target"], ["--port", "0"], ["--config", "other.toml"]):
            other = parse(["studio", "--no-open", "--root", str(root), *argv])
            chosen = ProjectRoot.of(root, other.config if other.config_given else None)
            assert (
                core_explorer.reuse_running(other, core_explorer.OutputMode.JSON, chosen, owner)
                is None
            )


def test_the_scan_configuration_is_part_of_the_shape(tmp_path: Path) -> None:
    root = make_root(tmp_path, "repo")
    first = parse(["studio", "--root", str(root), "--config", "a.toml"])
    second = parse(["studio", "--root", str(root), "--config", "b.toml"])
    one = core_explorer._shape(first, ProjectRoot.of(root, Path("a.toml")))
    two = core_explorer._shape(second, ProjectRoot.of(root, Path("b.toml")))
    assert one != two


def test_a_dead_port_a_foreign_pid_or_a_bad_record_is_stale(tmp_path: Path) -> None:
    root = make_root(tmp_path, "repo")
    with studio(root) as server:
        assert running_url(root, SHAPE) is not None
        path = record(root, SHAPE, server.server_port, new_token())
        body = json.loads(path.read_text())
        path.write_text(json.dumps(body | {"pid": body["pid"] + 1}))
        assert running_url(root, SHAPE) is None
        path.write_text(json.dumps(body | {"port": "x"}))
        assert running_url(root, SHAPE) is None
        path.write_text("[1]")
        assert running_url(root, SHAPE) is None
        port = server.server_port
    record(root, SHAPE, port, new_token())  # the server has stopped: the port is dead
    assert running_url(root, SHAPE) is None
    stop_running(root, SHAPE)  # a stale record is ignored


def test_the_record_is_private_to_its_owner(tmp_path: Path) -> None:
    path = record(make_root(tmp_path, "repo"), SHAPE, 1, new_token())
    assert path.stat().st_mode & 0o777 == 0o600


def test_different_roots_keep_independent_studios(tmp_path: Path) -> None:
    first, second = make_root(tmp_path, "one"), make_root(tmp_path, "two")
    with studio(first) as one, studio(second) as two:
        assert running_url(first, SHAPE) == f"http://127.0.0.1:{one.server_port}/"
        assert running_url(second, SHAPE) == f"http://127.0.0.1:{two.server_port}/"
        # A record that points at the server of another root is refused.
        record(first, SHAPE, two.server_port, new_token())
        assert running_url(first, SHAPE) is None


def test_restart_stops_the_studio_through_its_own_token(tmp_path: Path) -> None:
    root = make_root(tmp_path, "repo")
    with studio(root):
        stop_running(root, SHAPE)
        assert running_url(root, SHAPE) is None


def test_a_wrong_token_does_not_stop_the_studio(tmp_path: Path) -> None:
    root = make_root(tmp_path, "repo")
    with studio(root) as server:
        port = server.server_port
        assert call(port, "POST", SHUTDOWN_PATH, {TOKEN_HEADER: "wrong"}) == 403
        assert call(port, "POST", SHUTDOWN_PATH) == 403
        path = record(
            root, SHAPE, port, new_token()
        )  # the record now holds a token that the server lacks
        with pytest.raises(CoreError, match="refused --restart"):
            stop_running(root, SHAPE)
        assert path.exists() and running_url(root, SHAPE) is not None


def test_restart_fails_when_the_studio_stays_live(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = make_root(tmp_path, "repo")
    monkeypatch.setattr(core_explorer_instance, "_STOP_SECONDS", 0.2)
    with studio(root) as server:
        with monkeypatch.context() as ignoring:
            ignoring.setattr(server, "shutdown", lambda: None)  # a Studio that ignores the request
            with pytest.raises(CoreError, match="did not stop"):
                stop_running(root, SHAPE)


def test_restart_with_an_explicit_port_is_refused(tmp_path: Path) -> None:
    with pytest.raises(ValueError, match="omit --port"):
        parse(["studio", "--restart", "--port", "0", "--root", str(tmp_path)])


def test_an_explicit_port_studio_leaves_the_default_record_intact(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = make_root(tmp_path, "repo")
    options = parse(["studio", "--no-open", "--json", "--root", str(root)])
    shape = core_explorer._shape(options, project(root))
    forced = parse(["studio", "--no-open", "--json", "--port", "9", "--root", str(root)])
    seen: list[str | None] = []

    class Forced:
        server_port = 9

        def __init__(self, *args: object) -> None:
            seen.append(args[-1] if isinstance(args[-1], str) else None)  # the token argument
            path, served, _port, confirm, fingerprint, core, _assets, reasons, token = args
            self.state = StudioState(path, served, confirm, fingerprint, core, token, reasons)

        def answer_callers(self, _callers: object) -> None:
            return None

        def __enter__(self) -> Forced:
            return self

        def __exit__(self, *_args: object) -> None:
            return None

        def serve_forever(self) -> None:
            assert running_url(root, shape) is not None  # intact while the forced server runs

    monkeypatch.setattr(core_explorer, "open_server", Forced)
    monkeypatch.setattr(core_explorer, "open_snapshot", lambda *_a: nullcontext())
    monkeypatch.setattr(core_explorer, "attach_rescan", lambda *_a: None)
    with studio(root, recorded=shape):
        before = core_explorer_instance._record_path(root, shape).read_text()
        snapshot = SnapshotIdentity("r", "c", "s")
        core_explorer._launch_snapshot(
            forced,
            core_explorer.OutputMode.JSON,
            project(root),
            tmp_path / "core",
            (snapshot, ExitStack()),
            tmp_path / "snapshot.sqlite3",
            lambda _lease, _startup: (tmp_path / "snapshot.sqlite3", snapshot),
            {},
        )
        assert seen == [None]  # no token: the forced server has no shutdown endpoint
        assert core_explorer_instance._record_path(root, shape).read_text() == before
        assert running_url(root, shape) is not None
