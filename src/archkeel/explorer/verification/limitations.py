# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Read what the producers could not state, as a bounded page (AD-4412).

A limitation is evidence of reach. It is not a verdict, so this page never states a status.
`total` counts every matching limitation, `shown` counts the delivered ones and `truncated` says
that more remain. An empty page with `truncated` false and `total` 0 is a proven absence.
"""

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
    if cursor and not (cursor.isascii() and cursor.isdecimal()):
        raise ValueError("invalid cursor")
    header = {"snapshot": snap, **snapshot_freshness(db, root, current, digests)}
    if not has_table(db, "frame"):
        return bounded(header | {"frame": False, "total": 0, "shown": 0, "items": []} | _END)
    where = "AND json_extract(entry.value,'$.cause')=?" if cause else ""
    params = (cause,) if cause else ()
    total = db.execute(f"SELECT count(*) {_FROM} WHERE 1=1 {where}", params).fetchone()[0]
    fetched = db.execute(
        f"SELECT entry.key,entry.value {_FROM} WHERE entry.key>? {where} "
        "ORDER BY entry.key LIMIT ?",
        (int(cursor) if cursor else -1, *params, limit + 1),
    ).fetchall()
    items: list[Row] = []
    size = len(json.dumps(header))
    for key, body in fetched[:limit]:
        item = _item(key, json.loads(body))
        size += len(json.dumps(item)) + 2
        if size > ANSWER_BYTES - 400:
            break
        items.append(item)
    more = len(items) < len(fetched)
    return bounded(
        header
        | {"frame": True, "total": total, "shown": len(items), "items": items}
        | {"truncated": more, "next_cursor": str(items[-1]["index"]) if more and items else None}
    )


_END: Row = {"truncated": False, "next_cursor": None}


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
