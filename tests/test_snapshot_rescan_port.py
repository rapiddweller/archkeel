# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The snapshot port retains rescan identity and lease failure behavior."""

from collections.abc import Callable, Sequence
from contextlib import ExitStack
from pathlib import Path

import pytest

from archkeel.cli.core_explorer_runs import attach_rescan as legacy_attach
from archkeel.explorer.snapshot.runs import Run, attach_rescan
from archkeel.explorer.snapshot.store import SnapshotIdentity


class Server:
    def __init__(self, path: Path) -> None:
        self.snapshot = path
        self.publish: Callable[[], tuple[Path, Sequence[Run]]] | None = None
        self.runs: Sequence[Run] = ()

    def set_rescan(
        self, publish: Callable[[], tuple[Path, Sequence[Run]]], initial_runs: Sequence[Run]
    ) -> None:
        self.publish = publish
        self.runs = initial_runs


def test_legacy_rescan_binding_is_the_same_function() -> None:
    assert legacy_attach is attach_rescan


@pytest.mark.parametrize("failure", ["scan", "callback"])
def test_failed_publication_closes_new_lease_without_advancing_history(
    tmp_path: Path, failure: str
) -> None:
    old = tmp_path / "old.sqlite"
    new = tmp_path / "new.sqlite"
    old.touch()
    new.touch()
    server = Server(old)
    closed: list[str] = []
    seen: list[SnapshotIdentity] = []
    identity = SnapshotIdentity("r", "c", "s")

    def scan(lease: ExitStack) -> tuple[Path, SnapshotIdentity]:
        lease.callback(closed.append, "closed")
        if failure == "scan":
            raise ValueError("scan failed")
        return new, identity

    def published(value: SnapshotIdentity) -> None:
        seen.append(value)
        raise ValueError("callback failed")

    with ExitStack() as owner:
        attach_rescan(server, scan, owner, published)
        assert server.publish is not None
        with pytest.raises(ValueError, match="failed"):
            server.publish()
        assert closed == ["closed"]
        assert [run.path for run in server.runs] == [old]
        assert server.snapshot == old
        assert seen == ([] if failure == "scan" else [identity])
    assert closed == ["closed"]


def test_full_cache_retries_population_and_edge_callbacks(tmp_path: Path, monkeypatch) -> None:
    import sqlite3

    from archkeel.explorer.snapshot import store

    calls: list[str] = []
    real_build = store._build

    def populate(db: sqlite3.Connection) -> None:
        calls.append("populate")
        db.execute("CREATE TABLE control(value TEXT)")

    def edges(_db: sqlite3.Connection) -> list[str]:
        calls.append("edges")
        return []

    def first_full(*args, **kwargs) -> None:
        real_build(*args, **kwargs)
        if calls.count("populate") == 1:
            error = sqlite3.OperationalError("full")
            error.sqlite_errorcode = sqlite3.SQLITE_FULL
            raise error

    monkeypatch.setattr(store, "_build", first_full)
    monkeypatch.setattr(store, "_evict", lambda *_args: 4096)
    path = tmp_path / "snapshot.sqlite"
    identity = SnapshotIdentity("r", "c", "s")
    store.publish_snapshot(path, identity, populate, "complete", system_edges=edges)
    assert calls == ["populate", "edges", "populate", "edges"]
    with store.open_snapshot(path, identity) as db:
        assert db.execute("SELECT count(*) FROM control").fetchone()[0] == 0


@pytest.mark.parametrize("failure", ["missing", "unreadable"])
def test_unreadable_published_file_closes_lease_before_notification(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, failure: str
) -> None:
    old = tmp_path / "old.sqlite"
    new = tmp_path / "new.sqlite"
    old.touch()
    server = Server(old)
    events: list[str] = []
    if failure == "unreadable":
        new.touch()
        original_stat = Path.stat

        def stat(path: Path, *, follow_symlinks: bool = True):
            if path == new:
                raise PermissionError("unreadable snapshot")
            return original_stat(path, follow_symlinks=follow_symlinks)

        monkeypatch.setattr(Path, "stat", stat)

    def scan(lease: ExitStack) -> tuple[Path, SnapshotIdentity]:
        lease.callback(events.append, "closed")
        return new, SnapshotIdentity("r", "c", "s")

    with ExitStack() as owner:
        attach_rescan(server, scan, owner, lambda _: events.append("announced"))
        assert server.publish is not None
        with pytest.raises(OSError):
            server.publish()
        assert events == ["closed"]
        assert [run.path for run in server.runs] == [old]
        assert server.snapshot == old
    assert events == ["closed"]
