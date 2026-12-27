# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Pin and read immutable Rust Explorer SQLite snapshots."""

from __future__ import annotations

import hashlib
import json
import os
import re
import sqlite3
from collections.abc import Iterator
from contextlib import closing, contextmanager
from dataclasses import dataclass
from pathlib import Path

from ...exchange.store_schema import CURRENT_STORE_FORMAT

_SUFFIX = ".sqlite3"
_KEY = re.compile(r"[0-9a-f]{64}")
# A publication holds the lease of its store while it replaces the file. The Rust readers wait as
# long: READER_TIMEOUT_MS in src/engine/store/src/locks.rs.
_READER_TIMEOUT_SECONDS = 5.0
_SNAPSHOT = re.compile(r"([0-9a-f]{64})(?:-[0-9a-f]{32})?")
_CODE_SNAPSHOT = re.compile(rf"({_KEY.pattern})--code-({_KEY.pattern})")


@dataclass(frozen=True)
class SnapshotIdentity:
    """Revision, decision/contract key, and source/evidence key for one snapshot."""

    revision: str
    contract: str
    source: str

    def key(self, version: int = CURRENT_STORE_FORMAT) -> str:
        """Return a versioned, portable cache key."""
        fields = [version, self.revision, self.contract, self.source]
        return hashlib.sha256(json.dumps(fields).encode()).hexdigest()


def cache_path(cache_root: Path, repository: Path, identity: SnapshotIdentity) -> Path:
    """Locate a snapshot within its repository namespace."""
    repo = hashlib.sha256(os.fsencode(repository.resolve())).hexdigest()
    return cache_root / repo / (identity.key() + _SUFFIX)


def _root(path: Path) -> Path:
    # Unmanaged direct snapshot paths keep lock files inside their own directory so isolated
    # callers do not share parent-directory lease slots.
    return path.parent.parent if _KEY.fullmatch(path.parent.name) else path.parent


def _lease(path: Path) -> Path:
    """Keep lease files out of the cache directory listing and bounded in count."""
    digest = hashlib.sha256(os.fsencode(path.resolve())).digest()
    return _root(path) / f".lease-{digest[0]:02x}"


@contextmanager
def _lock(path: Path, *, exclusive: bool, timeout: float = 0) -> Iterator[None]:
    path.parent.mkdir(parents=True, mode=0o700, exist_ok=True)
    with closing(
        sqlite3.connect(path, isolation_level=None, timeout=timeout, check_same_thread=False)
    ) as connection:
        mode = "EXCLUSIVE" if exclusive else "DEFERRED"
        connection.execute(f"BEGIN {mode}")
        if not exclusive:
            connection.execute("SELECT 1 FROM sqlite_schema LIMIT 1").fetchall()
        try:
            yield
        finally:
            if connection.in_transaction:
                connection.execute("ROLLBACK")


@contextmanager
def snapshot_lease(path: Path) -> Iterator[None]:
    """Keep a snapshot from eviction while a connection or session holds it open."""
    with _lock(_lease(path), exclusive=False, timeout=_READER_TIMEOUT_SECONDS):
        yield


def _stored_identity(
    head: str | bytes | None, decision: str | bytes | None, evidence: str | bytes | None
) -> SnapshotIdentity | None:
    # SQLite can return a BLOB in a TEXT column. Only the Git revision can be absent.
    if (
        (head is not None and not isinstance(head, str))
        or not isinstance(decision, str)
        or not decision
        or not isinstance(evidence, str)
        or not evidence
    ):
        return None
    return SnapshotIdentity(head or "", decision, evidence)


@contextmanager
def open_snapshot(
    path: Path, identity: SnapshotIdentity | None = None
) -> Iterator[sqlite3.Connection]:
    """Pin a published Base snapshot and verify its metadata and optional identity."""
    with snapshot_lease(path):
        uri = path.resolve().as_uri() + "?mode=ro&immutable=1"
        with closing(sqlite3.connect(uri, uri=True)) as connection:
            connection.row_factory = sqlite3.Row
            version = connection.execute("PRAGMA user_version").fetchone()[0]
            if version != CURRENT_STORE_FORMAT:
                raise ValueError("unsupported Explorer snapshot format")
            meta = connection.execute(
                "SELECT format_version, layer, built_at_head, decision_key, evidence_key "
                "FROM main.snapshot_meta WHERE complete=1"
            ).fetchone()
            if meta is None or meta["format_version"] != CURRENT_STORE_FORMAT:
                raise ValueError("incomplete Explorer snapshot")
            if meta["layer"] != "base":
                raise ValueError("unsupported Explorer snapshot layer")
            actual = _stored_identity(
                meta["built_at_head"], meta["decision_key"], meta["evidence_key"]
            )
            if actual is None:
                raise ValueError("invalid Explorer snapshot identity")
            named = _SNAPSHOT.fullmatch(path.stem)
            if named is not None and named.group(1) not in (actual.contract, actual.key()):
                raise ValueError("Explorer snapshot identity mismatch")
            if identity is not None and identity != actual:
                raise ValueError("Explorer snapshot identity mismatch")
            yield connection


@contextmanager
def open_code_store(
    base_path: Path, code_path: Path, identity: SnapshotIdentity | None = None
) -> Iterator[sqlite3.Connection]:
    """Pin an immutable Base store and attach its matching read-only Code delta store."""
    with open_snapshot(base_path, identity) as connection, snapshot_lease(code_path):
        code_uri = code_path.resolve().as_uri() + "?mode=ro&immutable=1"
        connection.execute("ATTACH DATABASE ? AS code", (code_uri,))
        code_version = connection.execute("PRAGMA code.user_version").fetchone()[0]
        if code_version != CURRENT_STORE_FORMAT:
            raise ValueError("unsupported Explorer code store format")
        base = read_snapshot_context(connection)
        if base is None:
            raise ValueError("invalid Explorer snapshot context")
        code_meta = connection.execute(
            "SELECT format_version, layer, evidence_key, code_key "
            "FROM code.snapshot_meta WHERE complete=1"
        ).fetchone()
        if (
            code_meta is None
            or code_meta["format_version"] != CURRENT_STORE_FORMAT
            or code_meta["layer"] != "code"
            or code_meta["evidence_key"] != base.identity.source
        ):
            raise ValueError("Explorer code store does not match Base store")
        # A Base can serve several Code profiles for the same source.
        named = _CODE_SNAPSHOT.fullmatch(code_path.stem)
        if named and named.groups() != (code_meta["evidence_key"], code_meta["code_key"]):
            raise ValueError("Explorer code store identity mismatch")
        yield connection


@dataclass(frozen=True, slots=True)
class SnapshotContext:
    """Inputs and identity recorded by the Rust store for a freshness check."""

    config_path: str
    discovery: bool
    system_mode: bool
    identity: SnapshotIdentity
    code_key: str | None


def read_snapshot_context(db: sqlite3.Connection) -> SnapshotContext | None:
    """Reject incomplete metadata before the publisher checks the live project."""
    row = db.execute(
        "SELECT artifact_kind, config_path, system_mode, built_at_head, decision_key, "
        "evidence_key, code_key FROM main.snapshot_meta WHERE complete=1"
    ).fetchone()
    if row is None:
        return None
    kind, config, system, head, decision, evidence, code_key = row
    identity = _stored_identity(head, decision, evidence)
    if (
        identity is None
        or kind not in ("verification", "discovery", "target")
        or not isinstance(config, str)
        or not config
        or type(system) is not int
        or system not in (0, 1)
        or (code_key is not None and not isinstance(code_key, str))
    ):
        return None
    return SnapshotContext(
        config,
        kind == "discovery",
        bool(system),
        identity,
        code_key,
    )


def read_system_map(db: sqlite3.Connection) -> list[dict[str, object]] | None:
    """Read typed `system_map_edge` rows directly as dicts (no JSON round-trip)."""
    if not db.execute(
        "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='system_map_edge'"
    ).fetchone():
        return None
    rows = db.execute(
        "SELECT e.source,e.target,e.kind,e.resolution,e.count,e.aggregate,e.relation_id,"
        "e.aggregate_id,e.origin,e.source_name,e.target_name,json_extract(r.body,'$.title') "
        "FROM system_map_edge e LEFT JOIN relation r "
        "ON e.aggregate=0 AND e.relation_id=r.id ORDER BY e.seq"
    ).fetchall()
    edges: list[dict[str, object]] = []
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
        title,
    ) in rows:
        edge: dict[str, object] = {
            "id": relation_id,
            "relation_id": relation_id,
            "source": source,
            "target": target,
            "kind": kind,
            "resolution": resolution,
            "count": count,
            "aggregate": bool(aggregate),
        }
        if aggregate_id:
            edge["aggregate_id"] = aggregate_id
        if origin is not None:
            edge["origin"] = origin
        if source_name is not None:
            edge["source_name"] = source_name
        if target_name is not None:
            edge["target_name"] = target_name
        if title is not None:
            edge["title"] = title
        edges.append(edge)
    return edges
