# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Read slim Rust Base snapshot metadata, verification summaries, and relation evidence."""

from __future__ import annotations

import json
import sqlite3
from typing import TypeAlias

Row: TypeAlias = dict[str, object]


def is_slim_db(db: sqlite3.Connection) -> bool:
    """True when `db` uses the Rust slim Base store schema (`snapshot_meta`)."""
    return (
        db.execute(
            "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='snapshot_meta'"
        ).fetchone()
        is not None
    )


def slim_relation_evidence_items(db: sqlite3.Connection, rel_id: str) -> list[Row]:
    """Read ordered `relation_evidence` locations joined to `location` and `source_file`."""
    return [
        {
            "path": p,
            "line": line,
            "reference": ref,
            **({"end_line": end_line} if end_line is not None else {}),
            **({"column": col} if col is not None else {}),
            **({"role": role} if role is not None else {}),
            **({"part": part} if part is not None else {}),
        }
        for p, line, end_line, col, ref, role, part in db.execute(
            "SELECT sf.path, l.line, l.end_line, l.col, l.ref_id, re.role, re.part "
            "FROM relation_evidence re "
            "JOIN location l ON l.loc_id=re.loc_id "
            "JOIN source_file sf ON sf.file_id=l.file_id "
            "WHERE re.relation_id=? ORDER BY re.seq",
            (rel_id,),
        )
    ]


def slim_frame_summary(db: sqlite3.Connection) -> tuple[str | None, str | None, int | None]:
    """Read `(contract_revision, git_head, gaps_count)` from `snapshot_meta` and summary."""
    meta = db.execute(
        "SELECT contract_revision, built_at_head FROM snapshot_meta WHERE complete=1"
    ).fetchone()
    has_summary = (
        db.execute(
            "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='verification_summary'"
        ).fetchone()
        is not None
    )
    summary = (
        db.execute("SELECT gaps_count FROM verification_summary LIMIT 1").fetchone()
        if has_summary
        else None
    )
    if meta is None:
        return None, None, None
    head = meta[1]
    if summary is None:
        heads = {
            r[0]
            for r in db.execute("SELECT DISTINCT built_at_head FROM coverage_part")
            if isinstance(r[0], str)
        }
        head = next(iter(heads)) if len(heads) == 1 else head
    return (
        meta[0] if isinstance(meta[0], str) else None,
        head if isinstance(head, str) else None,
        summary[0] if summary is not None else None,
    )


def slim_snapshot_identity(db: sqlite3.Connection, system_fields: Row) -> Row:
    """Read snapshot identity metadata from `snapshot_meta` and `coverage_part`."""
    meta = db.execute(
        "SELECT contract_revision, contract_digest FROM snapshot_meta WHERE complete=1"
    ).fetchone()
    parts = [
        {
            "part": p or None,
            "git_head": gh,
            "dirty": None if dirty is None else bool(dirty),
            "source_digest": sd,
        }
        for p, gh, dirty, sd in db.execute(
            "SELECT part, built_at_head, built_dirty, source_digest "
            "FROM coverage_part ORDER BY part"
        )
    ]
    heads = {part["git_head"] for part in parts}
    dirty_vals = {part["dirty"] for part in parts}
    return {
        "git_head": heads.pop() if len(heads) == 1 else None,
        "dirty": dirty_vals.pop() if len(dirty_vals) == 1 else None,
        "parts": parts,
        "contract_digest": meta[1] if meta else None,
        "contract_revision": meta[0] if meta else None,
        **system_fields,
    }


def slim_story_step(db: sqlite3.Connection, call_id: str) -> Row:
    """Reconstruct one story-step call hop from slim `relation` and `relation_evidence`."""
    row = db.execute(
        "SELECT r.id, r.source, r.target, r.kind, r.part, r.resolution, r.fact_id, "
        "r.edge_id, r.count, r.origin_incomplete, r.source_name, r.target_name, r.body "
        "FROM relation r WHERE r.id=? AND r.kind='call'",
        (call_id,),
    ).fetchone()
    if not row:
        return {"status": "UNKNOWN", "reason": "No call evidence for this step", "items": []}
    hop: Row = json.loads(row[12])
    hop.update(
        id=row[0],
        source=row[1],
        target=row[2],
        kind=row[3],
        resolution=row[5],
        count=row[8],
        evidence=slim_relation_evidence_items(db, str(row[0])),
    )
    for col, key in (
        (row[4], "part"),
        (row[6], "fact_id"),
        (row[7], "edge_id"),
        (row[10], "source_name"),
        (row[11], "target_name"),
    ):
        if col is not None:
            hop[key] = col
    if row[9]:
        hop["origin_evidence_incomplete"] = True
    return {"status": hop["resolution"], "items": [hop]}
