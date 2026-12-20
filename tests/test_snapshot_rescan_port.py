# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The snapshot port retains rescan identity and lease failure behavior."""

import json
import sqlite3
from collections.abc import Callable, Iterator, Sequence
from contextlib import ExitStack
from pathlib import Path

import pytest
from corpus_support import Case, materialized
from shop_system import SHOP_PART, shop_alone
from test_explorer_verdict import ENTITIES, SHOP, _plants

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.exchange.core_json import CoreError
from archkeel.exchange.native_scan import SCAN_PROTOCOL
from archkeel.exchange.store_schema import LEASE_SLOTS
from archkeel.explorer.publish import current_store as publisher
from archkeel.explorer.snapshot import store
from archkeel.explorer.snapshot.runs import Run, attach_rescan
from archkeel.explorer.snapshot.store import SnapshotIdentity


class Server:
    def __init__(self, path: Path) -> None:
        self.snapshot = path
        self.publish: Callable[[], tuple[Path, Sequence[Run]]] | None = None
        self.runs: Sequence[Run] = ()

    def set_rescan(
        self,
        publish: Callable[[], tuple[Path, Sequence[Run]]],
        initial_runs: Sequence[Run],
        collect: Callable[[], tuple[Path, Sequence[Run]]] | None = None,
    ) -> None:
        self.publish = publish
        self.runs = initial_runs


@pytest.fixture
def shop_project() -> Iterator[Path]:
    with materialized(Case("shop", SHOP, files=_plants())) as root:
        yield shop_alone(root).resolve()


def _snapshots(root: Path, cache: Path, core: Path) -> list[tuple[Path, SnapshotIdentity]]:
    project = ProjectRoot.of(root, SHOP_PART)
    changed = root / ENTITIES
    original = changed.read_text(encoding="utf-8")
    snapshots: list[tuple[Path, SnapshotIdentity]] = []
    slots: set[Path] = set()
    seen: set[Path] = set()
    for generation in range(LEASE_SLOTS):
        changed.write_text(original + f"\nRESCAN_GENERATION = {generation}\n", encoding="utf-8")
        published = publisher.current_store(project, core, discovery=False, cache=cache)
        assert published.base_path not in seen
        seen.add(published.base_path)
        slot = store._lease(published.base_path)
        if slot not in slots:
            snapshots.append((published.base_path, published.identity()))
            slots.add(slot)
        if len(snapshots) == 4:
            return snapshots
    raise AssertionError("four native snapshots need separate lease slots")


def _assert_leased(path: Path) -> None:
    with pytest.raises(sqlite3.OperationalError, match="locked"):
        with store._lock(store._lease(path), exclusive=True):
            pytest.fail("the snapshot lease allowed eviction")


def test_three_rescans_lease_only_two_generations_and_keep_history_on_failure(
    tmp_path: Path, shop_project: Path, release_core: Path
) -> None:
    snapshots = _snapshots(shop_project, tmp_path / "cache", release_core)
    paths = [path for path, _ in snapshots]
    reject = fail = False
    index = 0

    def scan(lease: ExitStack) -> tuple[Path, SnapshotIdentity]:
        if fail:
            raise OSError("publication failed")
        path, identity = snapshots[index]
        lease.enter_context(store.snapshot_lease(path))
        return path, identity

    def notify(path: Path, identity: SnapshotIdentity) -> None:
        assert (path, identity) == snapshots[index]
        if reject:
            raise ValueError("notification failed")

    with ExitStack() as owner, ExitStack() as reader:
        server = Server(scan(owner)[0])
        attach_rescan(server, scan, owner, notify)
        assert server.publish is not None
        for index in range(1, 4):
            if index == 2:
                historical = reader.enter_context(store.open_snapshot(*snapshots[0]))
                fail = True
                with pytest.raises(OSError, match="publication failed"):
                    server.publish()
                fail = False
                reject = True
                with pytest.raises(ValueError, match="notification failed"):
                    server.publish()
                reject = False
                assert server.snapshot == paths[1]
                assert [run.path for run in server.runs] == paths[:2]
                for path in paths[:2]:
                    _assert_leased(path)
                with store._lock(store._lease(paths[2]), exclusive=True):
                    assert paths[2].is_file()

            server.snapshot, server.runs = server.publish()
            retained = snapshots[index - 1 : index + 1]
            assert server.snapshot == paths[index]
            assert [run.path for run in server.runs] == [path for path, _ in retained]
            for path, identity in retained:
                _assert_leased(path)
                with store.open_snapshot(path, identity):
                    pass
            if index == 2:
                _assert_leased(paths[0])
                assert (
                    historical.execute("SELECT evidence_key FROM snapshot_meta").fetchone()[0]
                    == snapshots[0][1].source
                )
                reader.close()
            if index > 1:
                with store._lock(store._lease(paths[index - 2]), exclusive=True):
                    pass
    for path in paths:
        with store._lock(store._lease(path), exclusive=True):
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


@pytest.mark.parametrize(
    ("fields", "error"),
    [
        ({}, "dirty"),
        ({"dirty": None}, "dirty"),
        ({"dirty": "false"}, "dirty"),
        ({"dirty": 0}, "dirty"),
        ({"dirty": 1}, "dirty"),
        ({"dirty": []}, "dirty"),
        ({"dirty": True, "evidence_key": ""}, "evidence_key"),
        ({"dirty": False, "changed_inputs": None}, "changed_inputs"),
        ({"dirty": False, "code_store": {"status": "future", "path": "c"}}, "status"),
        ({"dirty": False, "base_store": {"status": "hit", "path": ""}}, "path"),
    ],
)
def test_invalid_identity_receipt_is_never_cached(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, fields: dict[str, object], error: str
) -> None:
    project = ProjectRoot.of(tmp_path, None)
    data = {
        "git_head": "",
        "decision_key": "decision",
        "code_key": "code",
        "evidence_key": "source",
        "base_store": {"status": "incompatible", "path": "b"},
        "code_store": {"status": "missing", "path": "c"},
    }
    response = json.dumps(data | fields).encode()
    monkeypatch.setattr(publisher, "confirm", lambda _: None)
    monkeypatch.setattr(publisher, "exchange", lambda *args, **kwargs: (response, 0))

    def probe(*, cached: bool) -> bool:
        entry, base, code = publisher._call_check_identity(
            project,
            tmp_path / "core",
            discovery=True,
            system=False,
            cache_root=tmp_path,
            cached=cached,
        )
        assert base is publisher.StoreState.STALE
        assert code is publisher.StoreState.MISSING
        return entry.dirty

    with pytest.raises(CoreError, match=error):
        probe(cached=True)
    response = json.dumps(data | {"dirty": False}).encode()
    assert probe(cached=True) is False
    response = json.dumps(data | {"dirty": True}).encode()
    assert probe(cached=False) is True


@pytest.mark.parametrize(
    ("response", "error"),
    [
        (b"{", "JSON"),
        (b'{"status":"built","status":"hit","store_path":"base"}', "repeats"),
        (b'{"status":"future","store_path":"base"}', "status"),
        (b'{"status":"hit"}', "store_path"),
        (b'{"status":"hit","store_path":"base"}', "code_store"),
        (b'{"status":"hit","store_path":"base","code_store":[]}', "code_store"),
        (b'{"status":"built","store_path":"base","code_store":{"status":"hit"}}', "store_path"),
        (b'{"status":"refused","issues":[{}]}', "kind"),
    ],
)
def test_invalid_publication_receipt_is_refused_before_opening_a_store(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, response: bytes, error: str
) -> None:
    monkeypatch.setattr(publisher, "confirm", lambda _: None)
    monkeypatch.setattr(publisher, "exchange", lambda *args, **kwargs: (response, 0))
    with pytest.raises(CoreError, match=error):
        publisher.publish_rust_store(
            tmp_path, tmp_path / "core", {"code_index": True}, cache=tmp_path
        )


@pytest.mark.parametrize(
    "change",
    [
        {"code_key": "b" * 64},
        {"store_path": "other.sqlite3"},
        {"evidence_key": "d" * 64},
    ],
)
def test_code_receipt_must_match_the_probe(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, change: dict[str, str]
) -> None:
    probe = {
        "git_head": "",
        "dirty": False,
        "evidence_key": "c" * 64,
        "decision_key": "d" * 64,
        "code_key": "a" * 64,
        "base_store": {"status": "missing", "path": "base.sqlite3"},
        "code_store": {"status": "missing", "path": "code.sqlite3"},
    }
    receipt = {
        "status": "built",
        "store_path": "base.sqlite3",
        "evidence_key": probe["evidence_key"],
        "code_store": {
            "status": "built",
            "store_path": "code.sqlite3",
            "evidence_key": probe["evidence_key"],
            "code_key": probe["code_key"],
            **change,
        },
    }
    replies = {"check-identity": probe, "scan": receipt}
    monkeypatch.setattr(publisher, "confirm", lambda _: None)
    monkeypatch.setattr(
        publisher,
        "exchange",
        lambda _, command, *args, **kwargs: (json.dumps(replies[command]).encode(), 0),
    )
    with pytest.raises(CoreError, match="Code store identity changed"):
        publisher.current_store(
            ProjectRoot.of(tmp_path, None),
            tmp_path / "core",
            discovery=True,
            code_layer=True,
            cache=tmp_path,
        )


def test_managed_code_store_checks_its_own_profile_on_open(
    tmp_path: Path, shop_project: Path, release_core: Path
) -> None:
    published = publisher.current_store(
        ProjectRoot.of(shop_project, SHOP_PART),
        release_core,
        discovery=False,
        code_layer=True,
        cache=tmp_path,
    )
    code = published.code_path
    assert code is not None
    other = "b" * 64
    assert published.code_key and published.code_key != other
    with sqlite3.connect(published.base_path) as db:
        db.execute("UPDATE snapshot_meta SET code_key=?", (other,))
    with store.open_code_store(published.base_path, code) as db:
        assert (
            db.execute("SELECT code_key FROM code.snapshot_meta").fetchone()[0]
            == published.code_key
        )
    with sqlite3.connect(code) as db:
        db.execute("UPDATE snapshot_meta SET code_key=?", (other,))
    with pytest.raises(ValueError, match="code store identity mismatch"):
        with store.open_code_store(published.base_path, code):
            pytest.fail("the cached file holds another Code profile")


def test_one_rust_store_scan_publishes_base_metadata_and_system_edges(
    tmp_path: Path, shop_project: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    requests: list[tuple[str, tuple[str, ...]]] = []
    real_exchange = publisher.exchange

    def observed_exchange(binary, kind, request, *, arguments, max_output_bytes, compiler_facts):
        requests.append((kind, arguments))
        return real_exchange(
            binary,
            kind,
            request,
            arguments=arguments,
            max_output_bytes=max_output_bytes,
            compiler_facts=compiler_facts,
        )

    monkeypatch.setattr(publisher, "exchange", observed_exchange)
    cache = tmp_path / "cache"
    path, code, identity = publisher.publish_rust_store(
        shop_project,
        release_core,
        {
            "protocol": SCAN_PROTOCOL,
            "mode": "verification",
            "root": str(shop_project),
            "config": SHOP_PART,
            "explorer": True,
            "topology": True,
        },
        cache=cache,
    )
    assert requests == [("scan", ("--store", str(cache)))]
    assert code is None
    with store.open_snapshot(path, identity) as db:
        edges = store.read_system_map(db)
        assert edges is not None
        requires = [edge for edge in edges if edge["kind"] == "requires"]
        assert requires
        assert all(
            db.execute("SELECT kind FROM relation WHERE id=?", (edge["relation_id"],)).fetchone()[0]
            == "requires"
            for edge in requires
        )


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
