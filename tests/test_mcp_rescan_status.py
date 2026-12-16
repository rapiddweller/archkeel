# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A rescan reports the active snapshot even if its summary fails."""

from pathlib import Path

from archkeel.explorer_mcp_session import _ActiveSession, _rescan_call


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
