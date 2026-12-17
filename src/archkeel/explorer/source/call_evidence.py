# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Read the published definition and site evidence for a call path."""

import json
import sqlite3

from ..records.locations import Row
from ..records.rows import record_object, row_iter


def locations(body: Row, field: str) -> list[Row]:
    """Keep ordered locations that have a source reference."""
    return [
        {
            key: item[key]
            for key in ("path", "line", "end_line", "reference", "part", "role")
            if key in item
        }
        for item in row_iter(body.get(field))
        if item.get("path") and item.get("reference") and item.get("line")
    ]


def definition(db: sqlite3.Connection, key: str) -> Row | None:
    """Require a declaration location before a definition can appear in a path."""
    if not (hit := db.execute("SELECT body FROM element WHERE id=?", (key,)).fetchone()):
        return None
    item = record_object(json.loads(hit[0]))
    places = locations(item, "declaration_evidence")
    if not places:
        return None
    return {
        "id": key,
        "name": item["name"],
        "part": item.get("part"),
        "is_test": item.get("is_test"),
        "location": places[0],
    }
