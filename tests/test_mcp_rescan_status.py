# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A rescan reports the active snapshot even if its summary fails."""

from concurrent.futures import ThreadPoolExecutor, wait
from contextlib import ExitStack
from pathlib import Path
from threading import Event

import pytest

from archkeel.explorer.mcp.session import _ActiveSession, _rescan_call
from archkeel.explorer.query import startup
from archkeel.explorer.snapshot.runs import Run


def test_failed_summary_reports_the_published_snapshot(tmp_path: Path) -> None:
    old, new = tmp_path / "old.sqlite", tmp_path / "new.sqlite"
    session = _ActiveSession(old)
    session.set_rescan(lambda: (new, []), [])

    def unavailable():
        raise OSError("fingerprint unavailable")

    result = _rescan_call(session, tmp_path, unavailable)
    assert result["outcome"] == "failed"
    assert result["snapshot"] == session.current().path.stem == "new"
    assert result["previous_snapshot"] == "old"
    assert "published" in result["message"]
    assert session.rescan_lock.acquire(blocking=False)
    session.rescan_lock.release()


def test_failed_publication_keeps_the_previous_snapshot(tmp_path: Path) -> None:
    old = tmp_path / "old.sqlite"
    session = _ActiveSession(old)

    def unavailable():
        raise OSError("publication unavailable")

    session.set_rescan(unavailable, [])
    result = _rescan_call(session, tmp_path, None)
    assert result["outcome"] == "failed"
    assert result["snapshot"] == session.current().path.stem == "old"
    assert "previous_snapshot" not in result
    assert session.rescan_lock.acquire(blocking=False)
    session.rescan_lock.release()


@pytest.mark.parametrize("read", ["previous", "comparison"])
def test_a_scan_waits_for_a_reader_instead_of_reporting_another_scan(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, read: str
) -> None:
    old, new = tmp_path / "old.sqlite", tmp_path / "new.sqlite"
    session = _ActiveSession(new)
    session.set_rescan(lambda: (new, ()), (Run(old, 1), Run(new, 2)))
    reading, proceed = Event(), Event()

    def held(*_args: object, **_options: object) -> ExitStack:
        reading.set()
        assert proceed.wait(5)
        return ExitStack()

    monkeypatch.setattr(startup, "snapshot_lease", held)
    monkeypatch.setattr(startup, "compare_verification", held)
    with ThreadPoolExecutor() as pool, ExitStack() as lease:
        reader = pool.submit(getattr(session, read), *([lease] if read == "previous" else []))
        assert reading.wait(5)
        scan = pool.submit(_rescan_call, session, tmp_path, None)
        done, _ = wait([scan], timeout=0.2)
        try:
            assert not done, scan.result()
        finally:
            proceed.set()
        reader.result(5)
        assert scan.result(5)["outcome"] != "busy"
