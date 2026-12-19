# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Resolve component ownership in a snapshot."""

import json
import sqlite3
from collections.abc import Mapping

from .locations import Row


def component_catalog(
    db: sqlite3.Connection,
) -> tuple[dict[str, str], dict[str, list[str]], dict[str, Row]]:
    """Index snapshot component elements by element ID and component name."""
    by_id: dict[str, str] = {}
    by_name: dict[str, list[str]] = {}
    bodies: dict[str, Row] = {}
    for cid, name, part, path, layer, ownership, raw in db.execute(
        "SELECT id, name, part, path, layer, ownership, body FROM element WHERE kind='component'"
    ):
        body: Row = json.loads(raw)
        body["id"] = cid
        body["name"] = name
        if part is not None:
            body["part"] = part
        if path is not None:
            body["path"] = path
        if layer is not None:
            body["layer"] = layer
        if ownership is not None:
            body["ownership"] = ownership
        cid_s, name_s = str(cid), str(name)
        by_id[cid_s], bodies[cid_s] = name_s, body
        by_name.setdefault(name_s, []).append(cid_s)
        by_name.setdefault(cid_s, []).append(cid_s)
    return by_id, by_name, bodies


def owned_elements(db: sqlite3.Connection, seeds: list[str]) -> set[str]:
    """Return `seeds` and all descendant element IDs owned under them."""
    if not seeds:
        return set()
    rows = db.execute(
        "WITH RECURSIVE owned(id) AS (SELECT value FROM json_each(?) UNION "
        "SELECT element.id FROM element JOIN owned ON element.parent=owned.id) "
        "SELECT id FROM owned",
        (json.dumps(seeds),),
    ).fetchall()
    return {str(r[0]) for r in rows}


def element_owners(
    db: sqlite3.Connection, elem_ids: set[str], comp_names: Mapping[str, str]
) -> dict[str, str]:
    """Resolve owning component names for element IDs via parent chain."""
    if not elem_ids:
        return {}
    rows = db.execute(
        "WITH RECURSIVE climb(origin,id,parent,kind) AS ("
        "SELECT id,id,parent,kind FROM element WHERE id IN (SELECT value FROM json_each(?)) UNION "
        "SELECT climb.origin,element.id,element.parent,element.kind "
        "FROM climb JOIN element ON element.id=climb.parent WHERE climb.kind!='component'"
        ") SELECT origin,id FROM climb WHERE kind='component'",
        (json.dumps(sorted(elem_ids)),),
    ).fetchall()
    return {str(origin): comp_names[str(cid)] for origin, cid in rows if str(cid) in comp_names}
