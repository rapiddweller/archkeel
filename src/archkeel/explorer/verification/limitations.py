# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Read what the producers could not state, as a bounded page (AD-4421).

A limitation is evidence of reach. It is not a verdict, so this page never states a status.
`total` counts every matching limitation, `shown` counts the delivered ones and `truncated` says
that more remain. `total` 0 proves absence (`absence_proven`) only when `recorded` is true: every
producer of the run records limitations. An older frame or a producer that does not record says
`recorded` false.
"""

import hashlib
import json
import sqlite3
from collections.abc import Mapping
from pathlib import Path

from ..records.filters import number_arg, text_arg
from ..records.locations import Row
from ..records.pages import ANSWER_BYTES, bounded
from ..records.rows import has_table
from ..snapshot.store import SnapshotIdentity
from .verdict import snapshot_freshness, untrusted_text

_MAX_KEY = 2**63  # SQLite binds a signed 64-bit integer
_FROM = "FROM frame, json_each(frame.document,'$.limitations') AS entry"


def read_limitations(
    db: sqlite3.Connection,
    root: Path,
    args: Row,
    snap: str,
    current: SnapshotIdentity | None,
    digests: Mapping[str, str] | None = None,
) -> Row:
    """One bounded page of limitations, in the order of the frame."""
    cause = text_arg(args, "cause", "")
    limit = number_arg(args, "limit", 25, 100)
    cursor = text_arg(args, "cursor", "")
    after = _after(cursor, _scope(snap, cause))
    header = {"snapshot": snap, **snapshot_freshness(db, root, current, digests)}
    if has_table(db, "snapshot_meta"):
        meta = db.execute(
            "SELECT limitations_recorded FROM snapshot_meta WHERE complete=1"
        ).fetchone()
        recorded = meta is not None and meta[0] == 1
        where = "AND cause=?" if cause else ""
        params: tuple[object, ...] = (cause,) if cause else ()
        total = db.execute(f"SELECT count(*) FROM limitation WHERE 1=1 {where}", params).fetchone()[
            0
        ]
        fetched = db.execute(
            "SELECT seq, producer, cause, producer_version, reason, code, file, line, col, "
            f"evidence_ids_json FROM limitation WHERE seq>? {where} ORDER BY seq LIMIT ?",
            (after, *params, limit + 1),
        ).fetchall()
        items: list[Row] = []
        last = -1
        size = len(json.dumps(header))
        for seq, producer, lim_cause, prod_ver, reason, code, file, line, col, raw_ev in fetched[
            :limit
        ]:
            item: Row = {
                "index": seq,
                "producer": producer,
                "cause": lim_cause,
                "producer_version": prod_ver,
                "reason": untrusted_text(str(reason)),
                "code": code,
                "file": file,
                "line": line,
                "column": col,
                "evidence_ids": json.loads(raw_ev) if raw_ev else [],
            }
            size += len(json.dumps(item)) + 2
            if items and size > ANSWER_BYTES - 400:
                break
            items.append(item)
            last = seq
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
    if not has_table(db, "frame"):
        return bounded(
            header
            | {"frame": False, "recorded": False, "absence_proven": False}
            | {"total": 0, "shown": 0, "items": []}
            | _END
        )
    where = "AND json_extract(entry.value,'$.cause')=?" if cause else ""
    params = (cause,) if cause else ()
    stored = db.execute("SELECT json_extract(document,'$.limitations_recorded') FROM frame")
    recorded = stored.fetchone()[0] == 1
    total = db.execute(f"SELECT count(*) {_FROM} WHERE 1=1 {where}", params).fetchone()[0]
    fetched = db.execute(
        f"SELECT entry.key,entry.value {_FROM} WHERE entry.key>? {where} "
        "ORDER BY entry.key LIMIT ?",
        (after, *params, limit + 1),
    ).fetchall()
    page_items: list[Row] = []
    last = -1
    size = len(json.dumps(header))
    for key, body in fetched[:limit]:
        item = _item(key, json.loads(body))
        size += len(json.dumps(item)) + 2
        # One row is always delivered, so a cursor always advances. A row is bounded by design.
        if page_items and size > ANSWER_BYTES - 400:
            break
        page_items.append(item)
        last = key
    more = len(page_items) < len(fetched)
    return bounded(
        header
        | {"frame": True, "recorded": recorded, "total": total, "shown": len(page_items)}
        | {"absence_proven": recorded and total == 0, "items": page_items}
        | {
            "truncated": more,
            "next_cursor": _cursor(last, snap, cause) if more else None,
        }
    )


_END: Row = {"truncated": False, "next_cursor": None}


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


def _item(index: int, body: Row) -> Row:
    """The reason comes from outside the application. Every other field is typed."""
    return {
        "index": index,
        "producer": body["producer"],
        "cause": body["cause"],
        "producer_version": body["producer_version"],
        "reason": untrusted_text(str(body["reason"])),
        "code": body.get("code"),
        "file": body.get("file"),
        "line": body.get("line"),
        "column": body.get("column"),
        "evidence_ids": body.get("evidence_ids", []),
    }
