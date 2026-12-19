# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Read what the producers could not state, as a bounded page (AD-4421).

A limitation is evidence of reach. It is not a verdict, so this page never states a status.
`total` counts every matching limitation, `shown` counts the delivered ones and `truncated` says
that more remain. `total` 0 proves absence (`absence_proven`) only when `recorded` is true: every
producer of the run records limitations.
"""

import hashlib
import json
import sqlite3
from collections.abc import Mapping
from pathlib import Path

from ..records.filters import number_arg, text_arg
from ..records.locations import Row
from ..records.pages import ANSWER_BYTES, bounded
from ..snapshot.store import SnapshotIdentity
from .verdict import snapshot_freshness, untrusted_text

_MAX_KEY = 2**63  # SQLite binds a signed 64-bit integer
_END: Row = {"truncated": False, "next_cursor": None}


def read_limitations(
    db: sqlite3.Connection,
    root: Path,
    args: Row,
    snap: str,
    current: SnapshotIdentity | None,
    digests: Mapping[str, str] | None = None,
) -> Row:
    """One bounded page of limitations, in the order recorded in the Base store."""
    cause = text_arg(args, "cause", "")
    limit = number_arg(args, "limit", 25, 100)
    cursor = text_arg(args, "cursor", "")
    after = _after(cursor, _scope(snap, cause))
    header = {"snapshot": snap, **snapshot_freshness(db, root, current, digests)}
    meta = db.execute("SELECT limitations_recorded FROM snapshot_meta WHERE complete=1").fetchone()
    if meta is None or meta[0] is None:
        return bounded(
            header
            | {"frame": False, "recorded": False, "absence_proven": False}
            | {"total": 0, "shown": 0, "items": []}
            | _END
        )
    recorded = meta[0] == 1
    where = "AND cause=?" if cause else ""
    params = (cause,) if cause else ()
    total = int(
        db.execute(f"SELECT count(*) FROM limitation WHERE 1=1 {where}", params).fetchone()[0]
    )
    fetched = db.execute(
        "SELECT seq,producer,cause,producer_version,reason,code,file,line,col,evidence_ids_json "
        f"FROM limitation WHERE seq>? {where} ORDER BY seq LIMIT ?",
        (after, *params, limit + 1),
    ).fetchall()
    items: list[Row] = []
    last = -1
    size = len(json.dumps(header))
    for row in fetched[:limit]:
        item = _item(row)
        size += len(json.dumps(item)) + 2
        # One row is always delivered, so a cursor always advances. A row is bounded by design.
        if items and size > ANSWER_BYTES - 400:
            break
        items.append(item)
        last = int(row[0])
    more = len(items) < len(fetched)
    return bounded(
        header
        | {"frame": True, "recorded": recorded, "total": total, "shown": len(items)}
        | {"absence_proven": recorded and total == 0, "items": items}
        | {
            "truncated": more,
            "next_cursor": _cursor(last, snap, cause) if more else None,
        }
    )


def _scope(snap: str, cause: str) -> str:
    """A cursor holds only an index, so it is bound to the snapshot and the filter that made it."""
    return hashlib.sha256(f"{snap}\0{cause}".encode()).hexdigest()[:16]


def _cursor(index: int, snap: str, cause: str) -> str:
    return f"{index}.{_scope(snap, cause)}"


def _after(cursor: str, scope: str) -> int:
    """The index that a cursor continues after, or -1 for the first page."""
    if not cursor:
        return -1
    index, _, tag = cursor.partition(".")
    if not (index.isascii() and index.isdecimal() and int(index) < _MAX_KEY and tag == scope):
        raise ValueError("invalid cursor")
    return int(index)


def _item(row: tuple[object, ...]) -> Row:
    """The reason comes from outside the application. Every other field is typed."""
    seq, producer, cause, version, reason, code, file, line, col, ev_json = row
    return {
        "index": seq,
        "producer": producer,
        "cause": cause,
        "producer_version": version,
        "reason": untrusted_text(str(reason)),
        "code": code,
        "file": file,
        "line": line,
        "column": col,
        "evidence_ids": json.loads(str(ev_json or "[]")),
    }
