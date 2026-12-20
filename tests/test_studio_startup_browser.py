# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The browser can see progress before the first live snapshot exists."""

import json
import time
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
from http.client import HTTPConnection
from pathlib import Path
from queue import Queue
from threading import Event

import pytest
from explorer_support import browser
from studio_dataset import READY
from test_cli_core_heartbeat import _core
from test_explorer_identity_freshness import _init_repo, _verification_frame

from archkeel.cli import core_explorer
from archkeel.cli.core_arguments import Options, OutputMode
from archkeel.exchange.core_binding import ProjectRoot
from archkeel.exchange.core_frame import CoreError
from archkeel.explorer.http.server import _ExplorerServer
from archkeel.explorer.publish import current_store
from archkeel.explorer.query.dispatch import query
from archkeel.explorer.snapshot.store import SnapshotIdentity


@pytest.mark.parametrize("mode", [OutputMode.TEXT, OutputMode.JSON])
def test_studio_reports_published_paths(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
    mode: OutputMode,
) -> None:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    root, binary = _init_repo(tmp_path)
    paths: list[Path] = []

    def serve(server: _ExplorerServer) -> None:
        if server.state.startup is not None:
            assert server.state.startup.result(timeout=10) is None
        paths.append(server.snapshot)
        (root / "src" / "b.py").write_text("value = 99\n", encoding="utf-8")
        server.state.run_rescan()
        paths.append(server.snapshot)

    monkeypatch.setattr(_ExplorerServer, "serve_forever", serve)
    assert (
        core_explorer.launch(
            Options(port=0, port_given=True, no_open=True),
            mode,
            ProjectRoot.of(root, None),
            binary,
            lambda _: (b"", _verification_frame(root)),
            verified=True,
        )
        == 0
    )
    output = capsys.readouterr().out
    if mode == OutputMode.JSON:
        assert json.loads(output)["snapshot"] == str(paths[0])
    else:
        assert output.startswith("ArchKeel Explorer: http://127.0.0.1:")
        assert [line for line in output.splitlines() if line.startswith("Snapshot:")] == [
            f"Snapshot: {path}" for path in paths
        ]
    assert paths[0] != paths[1]
    for path in paths:
        assert query(path, root, "overview", {})["identity"]


@pytest.mark.usefixtures("studio_assets")
def test_shutdown_cancels_the_live_core(tmp_path: Path, monkeypatch, capsys) -> None:
    root, _ = _init_repo(tmp_path)
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    running = tmp_path / "running"
    child = _core(
        tmp_path, f"from pathlib import Path; Path({str(running)!r}).touch(); time.sleep(15)"
    )

    def stop(_server):
        deadline = time.monotonic() + 5
        while not running.exists():
            assert time.monotonic() < deadline
            time.sleep(0.01)

    monkeypatch.setattr(current_store, "confirm", lambda _: None)
    monkeypatch.setattr(_ExplorerServer, "serve_forever", stop)
    code = core_explorer.launch(
        Options(port=0, no_open=True),
        OutputMode.TEXT,
        ProjectRoot.of(root, None),
        Path(child),
        lambda _p: (b"", {}),
        True,
    )
    assert code == 2
    assert "the scan was cancelled" in capsys.readouterr().err


@pytest.mark.usefixtures("studio_assets")
@pytest.mark.parametrize("fail", [False, True])
def test_studio_shows_the_first_scan_before_publication(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, fail: bool
) -> None:
    root, binary = _init_repo(tmp_path)
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    servers: Queue[_ExplorerServer] = Queue()
    collect, publish = Event(), Event()
    serve = _ExplorerServer.serve_forever
    real_exchange = current_store.exchange
    snapshot_identity = current_store._snapshot_identity

    def serving(server):
        servers.put(server)
        serve(server)

    def gated_exchange(binary_path, command, payload, **kwargs):
        nonlocal fail
        if command == "scan":
            assert collect.wait(30)
            if fail:
                fail = False
                raise CoreError("Cannot read project files")
        return real_exchange(binary_path, command, payload, **kwargs)

    def gated_identity(
        path: Path, code_path: Path | None, lease: ExitStack | None
    ) -> SnapshotIdentity:
        assert publish.wait(30)
        return snapshot_identity(path, code_path, lease)

    monkeypatch.setattr(_ExplorerServer, "serve_forever", serving)
    monkeypatch.setattr(current_store, "exchange", gated_exchange)
    monkeypatch.setattr(current_store, "_snapshot_identity", gated_identity)
    with ThreadPoolExecutor() as pool:
        running = pool.submit(
            core_explorer.launch,
            Options(port=0, no_open=True),
            OutputMode.TEXT,
            ProjectRoot.of(root, None),
            binary,
            lambda _p: (b"", _verification_frame(root)),
            True,
        )
        server = servers.get(timeout=5)
        url = f"http://127.0.0.1:{server.server_port}"
        try:
            with browser(tmp_path / "profile") as page:
                page.send("Page.navigate", url=url + "/")
                step = "document.querySelector('[aria-current=step]')?.innerText"
                page.wait(f"{step}?.includes('Scanning the project')", 10)
                assert page.evaluate("document.title") == f"{root.name} · ArchKeel Studio"
                assert (
                    page.evaluate("document.querySelector('.studio-project').textContent")
                    == root.name
                )
                assert page.evaluate("document.querySelectorAll('.studio-start li').length") == 3
                assert not page.evaluate("document.querySelector('#flow') !== null")
                api = HTTPConnection("127.0.0.1", server.server_port, timeout=5)
                api.request("POST", "/api/v1/contract/rescan", headers={"Origin": url})
                assert api.getresponse().status == 503
                api.close()
                expect_failure = fail
                collect.set()
                if expect_failure:
                    page.wait(
                        "document.querySelector('[role=alert]')?.innerText.includes('Cannot read')",
                        10,
                    )
                    assert not server.state.can_rescan()
                    page.evaluate("document.querySelector('.studio-start button').click()")
                page.wait(f"{step}?.includes('Building the snapshot')", 10)
                publish.set()
                page.wait(READY, 15)
                assert page.evaluate("document.querySelector('.studio-project').title") == root.name
                assert server.state.can_rescan()
                assert server.snapshot == server.state.current().runs[0].path
        finally:
            collect.set()
            publish.set()
            server.shutdown()
        assert running.result(timeout=5) == 0
