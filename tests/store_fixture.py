# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Test-only format-26 SQLite snapshot builder (`populate`, `publish_snapshot`, and row helpers)."""

from __future__ import annotations

import hashlib
import json
import os
import re
import sqlite3
from collections.abc import Callable, Iterable, Mapping
from contextlib import ExitStack, closing, contextmanager
from pathlib import Path
from typing import Any

from archkeel.explorer.records.rows import ContractRevision
from archkeel.explorer.snapshot.store import SnapshotIdentity
from archkeel.explorer.verification.finding import VerdictRows
from store_fixture_code import code_projection, populate_code_layer
from store_fixture_ddl import (
    CURRENT_STORE_FORMAT,
    LocationIndex,
    Row,
    collect_auto_digests,
    compact_json,
    init_base_schema,
    init_code_schema,
    is_sha256_hex,
    location_reference,
)
from store_fixture_elements import build_elements_and_symbols
from store_fixture_frames import apply_frame_overrides
from store_fixture_relations import build_relations
from store_fixture_system_map import (
    _field_sources,
    call_records,
    populate_system_map_edges,
    system_map_edges,
)
from store_fixture_verdict import store_metadata_and_coverage, store_verdict

_PAGE = 4096
_GENERATION_BYTES = 1024**3
_CACHE_BYTES = 2 * _GENERATION_BYTES
_SUFFIX = ".sqlite3"
_KEY = re.compile(r"[0-9a-f]{64}")
_SNAPSHOT = re.compile(r"([0-9a-f]{64})(?:-[0-9a-f]{32})?")


def populate(
    connection: sqlite3.Connection,
    topology: Row,
    root: Path,
    verdict: VerdictRows | None = None,
    *,
    file_digests: Mapping[str, str] | None = None,
    contract_revision: ContractRevision | None = None,
    target_layers: tuple[Row, ...] = (),
    target_rules: tuple[Row, ...] = (),
    target_declarations: Row | None = None,
) -> None:
    """Project a synthetic test topology + verdict into format-26 Base (and optional Code) tables."""
    if topology.get("version") != 1:
        raise ValueError("unsupported topology version")
    init_base_schema(connection)
    auto_digests = collect_auto_digests(topology, root, file_digests)
    index = LocationIndex(dict(auto_digests))
    work_topology = code_projection(topology) if topology.get("code_index") else topology
    store_metadata_and_coverage(
        connection,
        work_topology,
        root,
        verdict,
        contract_revision,
        target_layers,
        target_rules,
        target_declarations,
        index,
    )
    ctx = build_elements_and_symbols(work_topology, index)
    build_relations(work_topology, ctx, index)
    connection.executemany("INSERT OR REPLACE INTO source_file VALUES (?,?,?,?,?)", index.file_rows)
    connection.executemany("INSERT OR REPLACE INTO location VALUES (?,?,?,?,?,?)", index.location_rows)
    connection.executemany(
        "INSERT OR REPLACE INTO element VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?)", ctx.elements
    )
    connection.executemany(
        "INSERT OR REPLACE INTO relation VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)", ctx.relations
    )
    connection.executemany(
        "INSERT OR REPLACE INTO relation_evidence VALUES (?,?,?,?,?,?)", ctx.relation_evidence
    )
    populate_system_map_edges(connection)
    if work_topology.get("code_index"):
        populate_code_layer(connection, work_topology, root, auto_digests, file_digests)


def _root(path: Path) -> Path:
    return path.parent.parent if _KEY.fullmatch(path.parent.name) else path.parent


def _lease(path: Path) -> Path:
    digest = hashlib.sha256(os.fsencode(path.resolve())).digest()
    return _root(path) / f".lease-{digest[0]:02x}"


@contextmanager
def _lock(path: Path, *, exclusive: bool, timeout: float = 0) -> None:  # type: ignore[misc]
    path.parent.mkdir(parents=True, mode=0o700, exist_ok=True)
    with closing(
        sqlite3.connect(path, isolation_level=None, timeout=timeout, check_same_thread=False)
    ) as conn:
        conn.execute("BEGIN EXCLUSIVE" if exclusive else "BEGIN DEFERRED")
        if not exclusive:
            conn.execute("SELECT 1 FROM sqlite_schema LIMIT 1").fetchall()
        try:
            yield
        finally:
            if conn.in_transaction:
                conn.execute("ROLLBACK")


def _managed(item: Path) -> bool:
    return (
        item.suffix == _SUFFIX
        and _KEY.fullmatch(item.parent.name) is not None
        and _SNAPSHOT.fullmatch(item.stem) is not None
    )


def _usage(root: Path) -> int:
    return sum(
        entry.stat().st_size
        for entry in root.rglob("*")
        if entry.name != ".building.sqlite3"
        and not entry.name.startswith(".")
        and entry.is_file()
    )


def _evict(root: Path, keep: Path, needed: int) -> int:
    candidates = [item for item in root.glob(f"*/*{_SUFFIX}") if item != keep and _managed(item)]
    ordered = sorted((item.stat().st_mtime_ns, item) for item in candidates)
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


def publish_snapshot(
    path: Path,
    identity: SnapshotIdentity,
    populate_cb: Callable[[sqlite3.Connection], None],
    coverage: str,
    *,
    max_bytes: int = _CACHE_BYTES,
    system_edges: Callable[[sqlite3.Connection], Iterable[str]] | None = None,
    config: str | None = None,
    discovery: bool | None = None,
    system: bool | None = None,
) -> None:
    """Build and atomically publish a test-only format-26 SQLite snapshot within `max_bytes`."""
    if not coverage or max_bytes < _PAGE:
        raise ValueError("missing coverage or invalid Explorer snapshot cache budget")
    named = _SNAPSHOT.fullmatch(path.stem)
    if named is not None and named.group(1) not in (identity.contract, identity.key()):
        raise ValueError("Explorer snapshot path and identity mismatch")
    root = _root(path)
    root.mkdir(parents=True, mode=0o700, exist_ok=True)
    path.parent.mkdir(parents=True, mode=0o700, exist_ok=True)
    available = min(max_bytes, _GENERATION_BYTES)
    with ExitStack() as locks:
        locks.enter_context(_lock(root / ".builder", exclusive=True, timeout=30))
        temp = path.parent / ".building.sqlite3"
        temp.unlink(missing_ok=True)
        try:
            with closing(sqlite3.connect(temp)) as conn:
                conn.execute(f"PRAGMA page_size={_PAGE}")
                conn.execute(f"PRAGMA max_page_count={available // _PAGE}")
                conn.execute("PRAGMA journal_mode=MEMORY")
                conn.execute("PRAGMA temp_store=MEMORY")
                conn.execute("BEGIN")
                init_base_schema(conn)
                populate_cb(conn)
                if system_edges is not None:
                    raw_edges = [json.loads(item) for item in system_edges(conn)]
                    conn.execute("DELETE FROM system_map_edge")
                    for seq, e in enumerate(raw_edges):
                        conn.execute(
                            "INSERT INTO system_map_edge VALUES (?,?,?,?,?,?,?,?,?,?,?,?)",
                            (
                                seq,
                                str(e.get("source") or ""),
                                e.get("target"),
                                str(e.get("kind") or ""),
                                str(e.get("resolution") or "declared"),
                                int(e.get("count", 1)),
                                int(bool(e.get("aggregate"))),
                                str(e.get("relation_id") or e.get("id") or ""),
                                str(e.get("aggregate_id") or ""),
                                e.get("origin"),
                                e.get("source_name"),
                                e.get("target_name"),
                            ),
                        )
                elif not conn.execute("SELECT 1 FROM system_map_edge LIMIT 1").fetchone():
                    populate_system_map_edges(conn)
                art_kind = "discovery" if discovery else "verification"
                if not conn.execute("SELECT 1 FROM snapshot_meta LIMIT 1").fetchone():
                    conn.execute(
                        "INSERT INTO snapshot_meta VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
                        (
                            CURRENT_STORE_FORMAT,
                            "base",
                            art_kind,
                            identity.source,
                            identity.contract,
                            None,
                            None,
                            None,
                            ".",
                            None,
                            None,
                            identity.revision,
                            None,
                            None,
                            None,
                            0,
                            config or "archkeel.toml",
                            int(bool(system)),
                            1,
                        ),
                    )
                else:
                    explicit_head = conn.execute(
                        "SELECT 1 FROM sqlite_temp_master WHERE type='table' AND name='_explicit_head'"
                    ).fetchone()
                    conn.execute(
                        "UPDATE snapshot_meta SET format_version=?, layer='base', "
                        "evidence_key=?, decision_key=?, "
                        "built_at_head=CASE WHEN ? THEN built_at_head ELSE coalesce(built_at_head,?) END, "
                        "complete=1",
                        (
                            CURRENT_STORE_FORMAT,
                            identity.source,
                            identity.contract,
                            1 if explicit_head else 0,
                            identity.revision,
                        ),
                    )
                    if config is not None:
                        conn.execute("UPDATE snapshot_meta SET config_path=?", (config,))
                    if discovery is not None:
                        conn.execute(
                            "UPDATE snapshot_meta SET artifact_kind=?",
                            ("discovery" if discovery else "verification",),
                        )
                    if system is not None:
                        conn.execute("UPDATE snapshot_meta SET system_mode=?", (int(system),))
                conn.execute(f"PRAGMA user_version={CURRENT_STORE_FORMAT}")
                conn.commit()

            locks.enter_context(_lock(root / ".publisher", exclusive=True, timeout=30))
            needed = _usage(root) + temp.stat().st_size - max_bytes
            if needed > 0:
                needed -= _evict(root, path, needed)
            if needed > 0:
                prev_candidates = sorted(
                    (item.stat().st_mtime_ns, item)
                    for item in path.parent.glob(f"*{_SUFFIX}")
                    if item != path and _managed(item)
                )
                if prev_candidates:
                    _, prev = prev_candidates[-1]
                    if needed <= prev.stat().st_size:
                        try:
                            with _lock(_lease(prev), exclusive=True):
                                prev.unlink()
                                needed = 0
                        except sqlite3.OperationalError as exc:
                            if exc.sqlite_errorcode == sqlite3.SQLITE_BUSY:
                                raise ValueError("Explorer snapshot cache budget exhausted") from exc
                            raise
                if needed > 0:
                    raise ValueError("Explorer snapshot cache budget exhausted")
            temp.replace(path)
        finally:
            temp.unlink(missing_ok=True)


def insert_test_location(
    db: sqlite3.Connection,
    path: str,
    line: int,
    digest: str | None = None,
    *,
    ref_id: str | None = None,
    end_line: int | None = None,
    col: int | None = None,
) -> tuple[int, str]:
    """Insert a normalized `source_file` + `location` row and return `(loc_id, ref_id)`."""
    init_base_schema(db)
    clean_d = digest if is_sha256_hex(digest) else None
    row = db.execute("SELECT file_id FROM source_file WHERE path=?", (path,)).fetchone()
    if row is None:
        fid = int(db.execute("SELECT coalesce(max(file_id),0)+1 FROM source_file").fetchone()[0])
        db.execute("INSERT INTO source_file VALUES (?,?,?,NULL,NULL)", (fid, path, clean_d))
    else:
        fid = int(row[0])
        if clean_d is not None:
            db.execute("UPDATE source_file SET digest=coalesce(digest,?) WHERE file_id=?", (clean_d, fid))
    rid = ref_id or location_reference(path, line)
    existing = db.execute("SELECT loc_id FROM location WHERE ref_id=?", (rid,)).fetchone()
    if existing is not None:
        return int(existing[0]), rid
    lid = int(db.execute("SELECT coalesce(max(loc_id),0)+1 FROM location").fetchone()[0])
    db.execute("INSERT INTO location VALUES (?,?,?,?,?,?)", (lid, rid, fid, line, end_line, col))
    return lid, rid


def insert_test_element(
    db: sqlite3.Connection,
    el_id: str,
    name: str,
    kind: str,
    parent: str,
    body: Mapping[str, Any] | str = "{}",
    *,
    source_loc_id: int | None = None,
) -> None:
    """Insert a format-26 `element` row from legacy 5-column `(id, name, kind, parent, body)` arguments."""
    init_base_schema(db)
    obj = json.loads(body) if isinstance(body, str) else dict(body)
    db.execute(
        "INSERT OR REPLACE INTO element VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
        (
            el_id,
            name,
            kind,
            parent,
            obj.get("part") if isinstance(obj.get("part"), str) else None,
            obj.get("language") if isinstance(obj.get("language"), str) else None,
            obj.get("path") if isinstance(obj.get("path"), str) else None,
            obj.get("fact_id") if isinstance(obj.get("fact_id"), str) else None,
            source_loc_id,
            obj.get("body_end_line") if type(obj.get("body_end_line")) is int else None,
            int(bool(obj.get("is_test", False))),
            obj.get("layer") if isinstance(obj.get("layer"), str) else None,
            obj.get("ownership") if isinstance(obj.get("ownership"), str) else None,
            compact_json(obj),
        ),
    )


def insert_test_relation(
    db: sqlite3.Connection,
    rel_id: str,
    source: str,
    target: str | None,
    kind: str,
    body: Mapping[str, Any] | str = "{}",
) -> None:
    """Insert a format-26 `relation` (and any `evidence` locations) from legacy 5-column arguments."""
    init_base_schema(db)
    obj = json.loads(body) if isinstance(body, str) else dict(body)
    ev_list = obj.get("evidence") if isinstance(obj.get("evidence"), list) else []
    first_lid: int | None = None
    for seq, ev in enumerate(ev_list):
        if isinstance(ev, Mapping) and isinstance(p := ev.get("path"), str) and type(ln := ev.get("line")) is int and ln >= 1:
            lid, _ = insert_test_location(
                db,
                p,
                ln,
                ev.get("digest") if isinstance(ev.get("digest"), str) else None,
                ref_id=ev.get("reference") if isinstance(ev.get("reference"), str) else None,
            )
            if first_lid is None:
                first_lid = lid
            db.execute(
                "INSERT OR REPLACE INTO relation_evidence VALUES (?,?,?,?,?,?)",
                (
                    rel_id,
                    seq,
                    lid,
                    ev.get("role") if isinstance(ev.get("role"), str) else None,
                    (ev.get("part") if isinstance(ev.get("part"), str) else None)
                    or (obj.get("part") if isinstance(obj.get("part"), str) else None),
                    ev.get("evidence_id") if isinstance(ev.get("evidence_id"), str) else None,
                ),
            )
    clean_body = {k: v for k, v in obj.items() if k != "evidence"}
    db.execute(
        "INSERT OR REPLACE INTO relation VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
        (
            rel_id,
            source,
            target,
            kind,
            obj.get("part") if isinstance(obj.get("part"), str) else None,
            obj.get("resolution") if isinstance(obj.get("resolution"), str) else "declared",
            obj.get("fact_id") if isinstance(obj.get("fact_id"), str) else None,
            obj.get("edge_id") if isinstance(obj.get("edge_id"), str) else None,
            first_lid,
            obj.get("count") if type(obj.get("count")) is int else 1,
            len(ev_list),
            int(bool(obj.get("origin_evidence_incomplete", False))),
            obj.get("source_name") if isinstance(obj.get("source_name"), str) else None,
            obj.get("target_name") if isinstance(obj.get("target_name"), str) else None,
            compact_json(clean_body),
        ),
    )


__all__ = [
    "_field_sources",
    "apply_frame_overrides",
    "call_records",
    "init_base_schema",
    "init_code_schema",
    "insert_test_element",
    "insert_test_location",
    "insert_test_relation",
    "populate",
    "populate_system_map_edges",
    "publish_snapshot",
    "store_verdict",
    "system_map_edges",
]
