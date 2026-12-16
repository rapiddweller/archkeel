# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The browser can see progress before the first live snapshot exists."""

import json
from concurrent.futures import ThreadPoolExecutor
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
from archkeel.exchange import native_scan
from archkeel.exchange.core_arguments import Options, OutputMode
from archkeel.exchange.core_binding import ProjectRoot
from archkeel.exchange.core_frame import CoreError
from archkeel.explorer.http.server import _ExplorerServer
from archkeel.explorer.publish import prepare as publisher
from archkeel.explorer.query.dispatch import query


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
    root, binary = _init_repo(tmp_path)
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    child = _core(tmp_path, "time.sleep(15)")
    running = Event()
    sleep = native_scan.sleep

    def observe(seconds):
        running.set()
        sleep(seconds)

    def scan(_project):
        native_scan.exchange(child, "scan", b"{}")
        pytest.fail("The Core ran to completion after shutdown")

    def stop(_server):
        assert running.wait(5)

    monkeypatch.setattr(native_scan, "sleep", observe)
    monkeypatch.setattr(_ExplorerServer, "serve_forever", stop)
    code = core_explorer.launch(
        Options(port=0, no_open=True),
        OutputMode.TEXT,
        ProjectRoot.of(root, None),
        binary,
        scan,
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
    populate = publisher.populate

    def serving(server):
        servers.put(server)
        serve(server)

    def scan(project):
        nonlocal fail
        assert collect.wait(30)
        if fail:
            fail = False
            raise CoreError("Cannot read project files")
        return b"", _verification_frame(project.path)

    def build(*args, **kwargs):
        assert publish.wait(30)
        populate(*args, **kwargs)

    monkeypatch.setattr(_ExplorerServer, "serve_forever", serving)
    monkeypatch.setattr(publisher, "populate", build)
    with ThreadPoolExecutor() as pool:
        running = pool.submit(
            core_explorer.launch,
            Options(port=0, no_open=True),
            OutputMode.TEXT,
            ProjectRoot.of(root, None),
            binary,
            scan,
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
