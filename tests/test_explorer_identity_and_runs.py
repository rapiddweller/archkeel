# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A snapshot without the revision that it evaluated is never current, and Studio keeps two runs.

Real Core and a real snapshot. Not claimed: the field names of the frame (the Data owner owns them;
Studio reads `revision.contract_revision` of the verification result).
"""

from __future__ import annotations

import json
import sqlite3
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
from pathlib import Path

import pytest
from explorer_support import browser
from studio_dataset import READY
from test_explorer_verification_view_browser import _clean_project, _explore_scan

from archkeel.cli.core_explorer_http import _ExplorerServer
from archkeel.explorer.snapshot.runs import KEPT, attach_rescan


def _without_identity(snapshot: Path, old_name: bool = False) -> None:
    """Make the snapshot an older one: the frame does not name the revision that it evaluated.

    With `old_name` the frame carries the old field `contract_digest` instead: that is no
    identity."""
    connection = sqlite3.connect(snapshot)
    document = json.loads(connection.execute("SELECT document FROM frame").fetchone()[0])
    revision = document["verification"]["revision"]
    named = revision.pop("contract_revision")
    if old_name:
        revision["contract_digest"] = named
    connection.execute("UPDATE frame SET document = ?", (json.dumps(document),))
    connection.commit()
    connection.close()


@pytest.mark.parametrize("old_name", [False, True], ids=["no revision", "old field name"])
def test_a_snapshot_without_the_revision_is_historical_and_makes_none_up(
    release_core: Path, tmp_path: Path, old_name: bool
) -> None:
    with _explore_scan(release_core, tmp_path / "cache", _clean_project(tmp_path / "p")) as scan:
        fresh = scan.ask("verification")
        assert fresh["kind"] == "current" and fresh["identity_known"] is True
        assert len(fresh["verification"]["revision"]["contract_revision"]) == 64
        _without_identity(scan.snapshot, old_name)
        old = scan.ask("verification")
        verdict = scan.ask("verdict")
        overview = scan.ask("overview")
    assert old["kind"] == "historical" and old["identity_known"] is False
    assert "contract_revision" not in old["verification"]["revision"]
    assert verdict["kind"] == "historical" and verdict["contract_revision"] is None
    assert overview["identity"]["contract_revision"] is None


@pytest.mark.parametrize("old_name", [False, True], ids=["no revision", "old field name"])
@pytest.mark.usefixtures("studio_assets")
def test_studio_marks_an_older_snapshot_as_identity_unknown_and_never_current(
    release_core: Path, tmp_path: Path, old_name: bool
) -> None:
    with _explore_scan(release_core, tmp_path / "cache", _clean_project(tmp_path / "p")) as scan:
        _without_identity(scan.snapshot, old_name)
        server = _ExplorerServer(scan.snapshot, scan.root, 0, fingerprint=scan.fingerprint)
        with server, ThreadPoolExecutor() as pool, browser(tmp_path / "profile") as page:
            running = pool.submit(server.serve_forever)
            try:
                page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                page.wait(READY, 60)
                page.evaluate("document.getElementById('studio-more').open = true")
                page.evaluate("document.getElementById('verification').open = true")
                page.wait("document.getElementById('verification-draft') !== null", 30)
                kind = page.evaluate("document.getElementById('verification-kind').dataset.kind")
                text = page.evaluate("document.getElementById('verification-draft').textContent")
                assert kind == "historical"
                assert "Identity unknown (older snapshot)" in text and "not established" in text
                assert (
                    page.evaluate("document.getElementById('verification-draft').dataset.revision")
                    == ""
                )
            finally:
                server.shutdown()
                running.result(timeout=5)


def test_the_server_keeps_the_last_two_runs_and_frees_the_older_ones(tmp_path: Path) -> None:
    first = tmp_path / "first.sqlite3"
    first.write_bytes(b"")

    class FakeServer:
        def __init__(self, snapshot: Path) -> None:
            self.snapshot = snapshot
            self.runs: list[object] = []
            self.rescan = None

        def set_rescan(self, publish, initial_runs) -> None:
            self.runs = list(initial_runs)

            def swap() -> str:
                path, kept = publish()
                self.runs = list(kept)
                self.snapshot = path
                return path.stem

            self.rescan = swap

    server = FakeServer(first)
    later, closed, made = ExitStack(), [], []

    def scan(lease: ExitStack) -> tuple[Path, object]:
        path = tmp_path / f"run-{len(made)}.sqlite3"
        made.append(path)
        path.write_bytes(b"")
        lease.callback(lambda: closed.append(path))
        return path, object()

    attach_rescan(server, scan, later)  # type: ignore[arg-type]
    assert server.rescan is not None
    names = [server.rescan() for _ in range(4)]
    assert len(server.runs) == KEPT == 2
    assert [run.path.stem for run in server.runs] == names[-2:]  # type: ignore[attr-defined]
    assert server.snapshot == server.runs[-1].path  # type: ignore[attr-defined]
    # The two runs that fell out were released at once; the two that are kept are still held.
    assert len(closed) == 2 and all(
        path not in {run.path for run in server.runs}  # type: ignore[attr-defined]
        for path in closed
    )
    later.close()
    assert len(closed) == 4
