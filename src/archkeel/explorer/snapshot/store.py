# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Atomically publish and pin derived SQLite snapshots in a bounded local cache."""

import hashlib
import json
import os
import re
import sqlite3
from collections.abc import Callable, Iterable, Iterator
from contextlib import ExitStack, closing, contextmanager
from contextvars import ContextVar
from dataclasses import dataclass
from pathlib import Path

_FORMAT = 24
_SLIM_FORMAT = 25  # Matches exchange.store_schema.CURRENT_STORE_FORMAT (PR 7 deletes legacy).
_READABLE_FORMATS = frozenset({18, 19, 20, 21, 22, 23, _FORMAT, _SLIM_FORMAT})
_PAGE = 4096
# Keep a leased generation usable during a full-size refresh.
_GENERATION_BYTES = 1024**3
_CACHE_BYTES = 2 * _GENERATION_BYTES
_SUFFIX = ".sqlite3"
_KEY = re.compile(r"[0-9a-f]{64}")
_SNAPSHOT = re.compile(r"([0-9a-f]{64})(?:-[0-9a-f]{32})?")


@dataclass(frozen=True)
class SnapshotIdentity:
    """Revision, effective policy and source fingerprints for one collector build."""

    revision: str
    contract: str
    source: str

    def key(self, version: int = _FORMAT) -> str:
        """Return a versioned, portable cache key."""
        fields = [version, self.revision, self.contract, self.source]
        return hashlib.sha256(json.dumps(fields).encode()).hexdigest()


def cache_path(cache_root: Path, repository: Path, identity: SnapshotIdentity) -> Path:
    """Locate a snapshot within its repository namespace."""
    repo = hashlib.sha256(os.fsencode(repository.resolve())).hexdigest()
    return cache_root / repo / (identity.key() + _SUFFIX)


def _root(path: Path) -> Path:
    return path.parent.parent if _KEY.fullmatch(path.parent.name) else path.parent


def _lease(path: Path) -> Path:
    # Fixed slots keep the lock inventory bounded. Collisions only defer eviction.
    slot = hashlib.sha256(os.fsencode(path.absolute())).hexdigest()[:2]
    return _root(path) / (".lease-" + slot)


@contextmanager
def _lock(path: Path, exclusive: bool, timeout: float = 0) -> Iterator[None]:
    # SQLite's file locks work across processes on both Unix and Windows.
    # A later snapshot is leased by a request thread and released by the main thread. One owner
    # uses the connection at a time: it only holds the file lock.
    with closing(sqlite3.connect(path, timeout=timeout, check_same_thread=False)) as guard:
        guard.execute("PRAGMA journal_mode=MEMORY")
        guard.execute("BEGIN EXCLUSIVE" if exclusive else "BEGIN")
        guard.execute("SELECT name FROM sqlite_schema").fetchall()
        yield


@contextmanager
def repository_writer(path: Path) -> Iterator[None]:
    """Serialize cold scans of a repository before collection starts."""
    _root(path).mkdir(parents=True, mode=0o700, exist_ok=True)
    path.parent.mkdir(mode=0o700, exist_ok=True)
    with _lock(path.parent / ".scanner", exclusive=True, timeout=30):
        yield


@contextmanager
def snapshot_lease(path: Path) -> Iterator[None]:
    """Keep one snapshot generation from eviction."""
    with _lock(_lease(path), exclusive=False, timeout=5):
        yield


@dataclass(frozen=True)
class _Replacement:
    previous: Path
    lease: ExitStack
    publication: ExitStack


_replacement: ContextVar[_Replacement | None] = ContextVar("replacement", default=None)


@contextmanager
def _replacing(previous: Path, lease: ExitStack) -> Iterator[None]:
    """Keep the replacement reversible until the rescan accepts the new run."""
    with ExitStack() as publication:
        token = _replacement.set(_Replacement(previous, lease, publication))
        try:
            yield
        finally:
            _replacement.reset(token)


@contextmanager
def _rotate(old: _Replacement, path: Path, temp: Path) -> Iterator[None]:
    # The publisher lock protects the handoff. Independent readers still veto eviction.
    old.lease.close()
    try:
        with ExitStack() as guard:
            try:
                guard.enter_context(_lock(_lease(old.previous), exclusive=True))
            except sqlite3.OperationalError as error:
                if error.sqlite_errorcode != sqlite3.SQLITE_BUSY:
                    raise
                raise ValueError("Explorer snapshot cache budget exhausted") from error
            temp.replace(path)
            try:
                # The private build slot now holds the rollback copy, at no extra disk cost.
                old.previous.replace(temp)
                yield
                temp.unlink()
            except BaseException:
                if temp.exists():
                    temp.replace(old.previous)
                path.unlink(missing_ok=True)
                raise
    except BaseException:
        old.lease.enter_context(snapshot_lease(old.previous))
        raise


@contextmanager
def open_snapshot(
    path: Path, identity: SnapshotIdentity | None = None
) -> Iterator[sqlite3.Connection]:
    """Pin a published snapshot and verify its format and optional expected identity."""
    with snapshot_lease(path):
        uri = path.resolve().as_uri() + "?mode=ro&immutable=1"
        with closing(sqlite3.connect(uri, uri=True)) as connection:
            connection.row_factory = sqlite3.Row
            version = connection.execute("PRAGMA user_version").fetchone()[0]
            if version not in _READABLE_FORMATS:
                raise ValueError("unsupported Explorer snapshot format")
            has_meta = (
                connection.execute(
                    "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='snapshot_meta'"
                ).fetchone()
                is not None
            )
            if has_meta:
                if version != _SLIM_FORMAT:
                    raise ValueError("unsupported Explorer snapshot format")
                meta = connection.execute(
                    "SELECT format_version, layer, evidence_key, decision_key, "
                    "contract_revision, built_at_head, complete FROM snapshot_meta WHERE complete=1"
                ).fetchone()
                if meta is None or meta["format_version"] != _SLIM_FORMAT:
                    raise ValueError("incomplete Explorer snapshot")
                if meta["layer"] != "base":
                    raise ValueError("unsupported Explorer snapshot layer")
                named = _SNAPSHOT.fullmatch(path.stem)
                if named is not None and named.group(1) != meta["decision_key"]:
                    raise ValueError("Explorer snapshot identity mismatch")
                actual = SnapshotIdentity(
                    str(meta["built_at_head"] or ""),
                    str(meta["contract_revision"] or meta["decision_key"]),
                    str(meta["evidence_key"]),
                )
                if identity is not None and identity != actual:
                    raise ValueError("Explorer snapshot identity mismatch")
                yield connection
                return
            row = connection.execute(
                "SELECT revision, contract, source, coverage FROM snapshot WHERE complete=1"
            ).fetchone()
            if row is None or not row["coverage"]:
                raise ValueError("incomplete Explorer snapshot")
            actual = SnapshotIdentity(row["revision"], row["contract"], row["source"])
            named = _SNAPSHOT.fullmatch(path.stem)
            if (identity is not None and identity != actual) or (
                named is not None and named.group(1) != actual.key(version)
            ):
                raise ValueError("Explorer snapshot identity mismatch")
            yield connection


def read_snapshot_context(db: sqlite3.Connection) -> tuple[str, bool, bool] | None:
    """Read the persisted (config, discovery, system) scan context, or None if absent or invalid."""
    if not db.execute(
        "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='snapshot'"
    ).fetchone():
        return None
    columns = {row[1] for row in db.execute("PRAGMA table_info(snapshot)")}
    if not {"config", "discovery", "system"} <= columns:
        return None
    row = db.execute("SELECT config, discovery, system FROM snapshot WHERE complete=1").fetchone()
    if row is None:
        return None
    config, discovery, system = row["config"], row["discovery"], row["system"]
    if (
        not isinstance(config, str)
        or not config
        or type(discovery) is not int
        or discovery not in (0, 1)
        or type(system) is not int
        or system not in (0, 1)
    ):
        return None
    return config, bool(discovery), bool(system)


def read_system_map(db: sqlite3.Connection) -> list[str] | None:
    """Read the published system edge rows, if the snapshot has the optional table."""
    if not db.execute(
        "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='system_map_edge'"
    ).fetchone():
        return None
    cols = {row[1] for row in db.execute("PRAGMA table_info(system_map_edge)")}
    if "body" in cols:
        return [body for (body,) in db.execute("SELECT body FROM system_map_edge ORDER BY rowid")]
    rows = db.execute(
        "SELECT source, target, kind, resolution, count, aggregate, relation_id, "
        "aggregate_id, origin, source_name, target_name FROM system_map_edge ORDER BY seq"
    ).fetchall()
    encoded: list[str] = []
    for (
        source,
        target,
        kind,
        resolution,
        count,
        aggregate,
        relation_id,
        aggregate_id,
        origin,
        source_name,
        target_name,
    ) in rows:
        edge: dict[str, object] = {
            "id": relation_id,
            "source": source,
            "target": target,
            "kind": kind,
            "resolution": resolution,
            "count": count,
            "aggregate": bool(aggregate),
            "relation_id": relation_id,
            "aggregate_id": aggregate_id,
        }
        if origin is not None:
            edge["origin"] = origin
        if source_name is not None:
            edge["source_name"] = source_name
        if target_name is not None:
            edge["target_name"] = target_name
        encoded.append(json.dumps(edge))
    return encoded


def _usage(root: Path) -> int:
    return sum(
        entry.stat().st_size
        for entry in root.rglob("*")
        if entry.name != ".building.sqlite3" and entry.is_file()
    )


def _managed(item: Path) -> bool:
    return (
        item.suffix == _SUFFIX
        and _KEY.fullmatch(item.parent.name) is not None
        and _SNAPSHOT.fullmatch(item.stem) is not None
    )


def _evict(root: Path, keep: Path, needed: int) -> int:
    candidates = [item for item in root.glob(f"*/*{_SUFFIX}") if item != keep and _managed(item)]
    ordered = sorted((item.stat().st_mtime_ns, item) for item in candidates)
    # Keep this repository usable if a larger replacement still exceeds the budget.
    latest = max((stamp for stamp, item in ordered if item.parent == keep.parent), default=None)
    reclaimed = 0
    for stamp, item in ordered:
        if item.parent == keep.parent and stamp == latest:
            continue
        try:
            with _lock(_lease(item), exclusive=True):
                size = item.stat().st_size
                item.unlink()
                reclaimed += size
                if reclaimed >= needed:
                    break
        except sqlite3.OperationalError as exc:
            if exc.sqlite_errorcode != sqlite3.SQLITE_BUSY:
                raise
    return reclaimed


def _build(
    temp: Path,
    identity: SnapshotIdentity,
    populate: Callable[[sqlite3.Connection], None],
    coverage: str,
    available: int,
    system_edges: Callable[[sqlite3.Connection], Iterable[str]] | None,
    context: tuple[str | None, bool | None, bool | None] = (None, None, None),
) -> None:
    if available < _PAGE:
        raise ValueError("Explorer snapshot cache budget exhausted")
    config, discovery, system = context
    with closing(sqlite3.connect(temp)) as connection:
        connection.execute(f"PRAGMA page_size={_PAGE}")
        connection.execute(f"PRAGMA max_page_count={available // _PAGE}")
        # The build is private and discarded on error. No WAL or temporary disk spill.
        connection.execute("PRAGMA journal_mode=MEMORY")
        connection.execute("PRAGMA temp_store=MEMORY")
        connection.execute("BEGIN")
        populate(connection)
        if system_edges is not None:
            connection.execute("CREATE TABLE system_map_edge(body TEXT NOT NULL)")
            connection.executemany(
                "INSERT INTO system_map_edge VALUES (?)",
                ((body,) for body in system_edges(connection)),
            )
        connection.execute(
            "CREATE TABLE snapshot(revision TEXT,contract TEXT,source TEXT,coverage TEXT,"
            "complete INTEGER,config TEXT,discovery INTEGER,system INTEGER)"
        )
        connection.execute(
            "INSERT INTO snapshot VALUES (?,?,?,?,1,?,?,?)",
            (
                identity.revision,
                identity.contract,
                identity.source,
                coverage,
                config,
                None if discovery is None else int(discovery),
                None if system is None else int(system),
            ),
        )
        connection.execute(f"PRAGMA user_version={_FORMAT}")
        connection.commit()


def publish_snapshot(
    path: Path,
    identity: SnapshotIdentity,
    populate: Callable[[sqlite3.Connection], None],
    coverage: str,
    *,
    max_bytes: int = _CACHE_BYTES,
    system_edges: Callable[[sqlite3.Connection], Iterable[str]] | None = None,
    config: str | None = None,
    discovery: bool | None = None,
    system: bool | None = None,
) -> None:
    """Publish a completed private build within the global cap."""
    if not coverage or max_bytes < _PAGE:
        raise ValueError("missing coverage or invalid Explorer snapshot cache budget")
    named = _SNAPSHOT.fullmatch(path.stem)
    if named is not None and named.group(1) != identity.key():
        raise ValueError("Explorer snapshot path and identity mismatch")
    root = _root(path)
    root.mkdir(parents=True, mode=0o700, exist_ok=True)
    path.parent.mkdir(mode=0o700, exist_ok=True)
    # Different repositories can index concurrently. Each keeps at most one
    # private build. A crashed writer leaves a known file for the next writer.
    with ExitStack() as locks:
        locks.enter_context(_lock(path.parent / ".builder", exclusive=True, timeout=30))
        temp = path.parent / ".building.sqlite3"
        temp.unlink(missing_ok=True)
        try:
            _build(
                temp,
                identity,
                populate,
                coverage,
                min(max_bytes, _GENERATION_BYTES),
                system_edges,
                (config, discovery, system),
            )
            locks.enter_context(_lock(root / ".publisher", exclusive=True, timeout=30))
            needed = _usage(root) + temp.stat().st_size - max_bytes
            if needed > 0:
                needed -= _evict(root, path, needed)
            if needed > 0:
                old = _replacement.get()
                if (
                    old is None
                    or old.previous.parent != path.parent
                    or not _managed(old.previous)
                    or path.exists()
                    or old.previous.stat().st_size < needed
                ):
                    raise ValueError("Explorer snapshot cache budget exhausted")
                old.publication.enter_context(locks.pop_all())
                old.publication.enter_context(_rotate(old, path, temp))
                return
            if path.exists():
                with _lock(_lease(path), exclusive=True, timeout=30):
                    temp.replace(path)
            else:
                temp.replace(path)
        except BaseException:
            temp.unlink(missing_ok=True)
            raise
