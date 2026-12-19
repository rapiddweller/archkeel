# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The snapshot port retains rescan identity and lease failure behavior."""

import json
from collections.abc import Callable, Sequence
from contextlib import ExitStack
from pathlib import Path

import pytest

from archkeel.explorer.snapshot import store
from archkeel.explorer.snapshot.runs import Run, attach_rescan
from archkeel.explorer.snapshot.store import SnapshotIdentity
from store_fixture import publish_snapshot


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


def test_three_rescans_share_two_generations_with_readers_and_failures(tmp_path: Path) -> None:
    paths: list[Path] = []
    identities: list[SnapshotIdentity] = []
    for i in range(100):
        identity = SnapshotIdentity(str(i), "c", "s")
        path = store.cache_path(tmp_path, tmp_path, identity)
        if store._lease(path) not in {store._lease(p) for p in paths}:
            paths.append(path)
            identities.append(identity)
        if len(paths) == 4:
            break
    cap = 2 * 65536
    reject = False

    def scan(lease: ExitStack) -> tuple[Path, SnapshotIdentity]:
        path, identity = paths[index], identities[index]
        lease.enter_context(store.snapshot_lease(path))
        publish_snapshot(path, identity, lambda _: None, "complete", max_bytes=cap)
        return path, identity

    def notify(path: Path, _: SnapshotIdentity) -> None:
        assert path == paths[index]
        if reject:
            raise ValueError("notification failed")

    with ExitStack() as owner:
        index = 0
        server = Server(scan(owner)[0])
        attach_rescan(server, scan, owner, notify)
        assert server.publish is not None
        for index in range(1, 4):
            if index == 2:
                with store.open_snapshot(paths[0]) as reader:
                    with pytest.raises(ValueError, match="budget exhausted"):
                        server.publish()
                    assert (
                        reader.execute("SELECT built_at_head FROM snapshot_meta").fetchone()[0]
                        == "0"
                    )
                reject = True
                with pytest.raises(ValueError, match="notification failed"):
                    server.publish()
                reject = False
                assert server.snapshot == paths[1]
                assert paths[0].exists() and paths[1].exists() and not paths[2].exists()
            server.snapshot, server.runs = server.publish()
            kept = paths[index - 1 : index + 1]
            assert [run.path for run in server.runs] == kept
            assert set(tmp_path.glob("*/*.sqlite3")) == set(kept)
            for path in kept:
                with store.open_snapshot(path, identities[paths.index(path)]):
                    pass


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

    def published(path: Path, value: SnapshotIdentity) -> None:
        assert path == new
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


def test_full_cache_publishes_system_edges_in_one_build(tmp_path: Path) -> None:
    import sqlite3

    calls: list[str] = []

    edge_row = {
        "id": "edge-1",
        "relation_id": "edge-1",
        "source": "component:a",
        "target": "component:b",
        "kind": "requires",
        "resolution": "declared",
        "count": 1,
        "aggregate": False,
    }

    def populate(db: sqlite3.Connection) -> None:
        calls.append("populate")
        db.execute("CREATE TABLE control(value TEXT)")
        db.execute("INSERT INTO control VALUES (?)", (json.dumps(edge_row),))

    def edges(db: sqlite3.Connection) -> list[str]:
        calls.append("edges")
        return [db.execute("SELECT value FROM control").fetchone()[0]]

    old = SnapshotIdentity("old", "c", "s")
    first = store.cache_path(tmp_path, tmp_path / "one", old)
    publish_snapshot(first, old, populate, "complete", system_edges=edges)
    cap = first.stat().st_size
    calls.clear()
    identity = SnapshotIdentity("new", "c", "s")
    path = store.cache_path(tmp_path, tmp_path / "two", identity)
    publish_snapshot(path, identity, populate, "complete", max_bytes=cap, system_edges=edges)
    assert not first.exists()
    assert calls == ["populate", "edges"]
    with store.open_snapshot(path, identity) as db:
        assert store.read_system_map(db) == [edge_row]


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
        attach_rescan(server, scan, owner, lambda *_: events.append("announced"))
        assert server.publish is not None
        with pytest.raises(OSError):
            server.publish()
        assert events == ["closed"]
        assert [run.path for run in server.runs] == [old]
        assert server.snapshot == old
    assert events == ["closed"]
