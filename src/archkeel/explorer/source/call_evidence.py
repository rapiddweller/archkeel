# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Read the attached Base + Code delta elements, relations, and locations."""

import json
import sqlite3

from ..records.locations import Row
from ..records.rows import record_object, row_iter

# Code reuses Base locations. Rust allocates new location IDs above the Base range.
ALL_ELEMENTS_CTE = (
    "all_el AS ("
    "SELECT e.id, e.name, e.kind, e.parent, e.part, e.language, e.path, e.fact_id, "
    "e.source_loc_id, e.body_end_line, e.is_test, e.body, "
    "sf.path AS loc_path, l.line AS loc_line, l.end_line AS loc_end_line, "
    "l.col AS loc_col, l.ref_id AS loc_ref "
    "FROM main.element e "
    "LEFT JOIN main.location l ON l.loc_id=e.source_loc_id "
    "LEFT JOIN main.source_file sf ON sf.file_id=l.file_id "
    "UNION ALL "
    "SELECT e.id, e.name, e.kind, e.parent, e.part, e.language, e.path, e.fact_id, "
    "e.source_loc_id, e.body_end_line, e.is_test, e.body, "
    "coalesce(sf.path,bf.path), coalesce(l.line,b.line), coalesce(l.end_line,b.end_line), "
    "coalesce(l.col,b.col), coalesce(l.ref_id,b.ref_id) "
    "FROM code.code_element e "
    "LEFT JOIN code.location l ON l.loc_id=e.source_loc_id "
    "LEFT JOIN code.source_file sf ON sf.file_id=l.file_id "
    "LEFT JOIN main.location b ON b.loc_id=e.source_loc_id "
    "LEFT JOIN main.source_file bf ON bf.file_id=b.file_id)"
)

# A module locates an unowned call. Only a callable can start a path.
_RELATION_COLUMNS = (
    "SELECT r.id, r.source AS source_key, CASE WHEN r.kind='call' AND "
    "(r.source='' OR r.source GLOB 'module[:@]*') THEN NULL ELSE r.source END AS source, "
    "r.target, r.kind, r.part, r.resolution, r.fact_id, "
    "r.edge_id, r.loc_id, r.count, r.evidence_count, r.source_name, r.target_name, r.body "
)
ALL_RELATIONS_CTE = (
    f"all_rel AS ({_RELATION_COLUMNS}"
    "FROM main.relation r "
    "WHERE NOT EXISTS (SELECT 1 FROM code.code_superseded_relation s WHERE s.id=r.id) "
    f"UNION ALL {_RELATION_COLUMNS}"
    "FROM code.code_relation r)"
)

ALL_REL_EVIDENCE_CTE = (
    "all_rel_ev AS ("
    "SELECT re.relation_id, re.seq, re.role, re.part, re.evidence_id, "
    "sf.path, l.line, l.end_line, l.col, l.ref_id "
    "FROM main.relation_evidence re "
    "JOIN main.location l ON l.loc_id=re.loc_id "
    "JOIN main.source_file sf ON sf.file_id=l.file_id "
    "WHERE NOT EXISTS (SELECT 1 FROM code.code_superseded_relation s WHERE s.id=re.relation_id) "
    "UNION ALL "
    "SELECT re.relation_id, re.seq, re.role, re.part, re.evidence_id, "
    "sf.path, l.line, l.end_line, l.col, l.ref_id "
    "FROM code.code_relation_evidence re "
    "JOIN main.location l ON l.loc_id=re.loc_id "
    "JOIN main.source_file sf ON sf.file_id=l.file_id "
    "UNION ALL "
    "SELECT re.relation_id, re.seq, re.role, re.part, re.evidence_id, "
    "sf.path, l.line, l.end_line, l.col, l.ref_id "
    "FROM code.code_relation_evidence re "
    "JOIN code.location l ON l.loc_id=re.loc_id "
    "JOIN code.source_file sf ON sf.file_id=l.file_id)"
)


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


def declaration_locations(
    loc_path: object,
    loc_line: object,
    loc_end_line: object,
    loc_ref: object,
    part: object,
    body: Row,
) -> list[Row]:
    """Return ordered declaration locations from typed columns or multi-site `body`."""
    explicit = locations(body, "declaration_evidence")
    if explicit:
        return explicit
    if isinstance(loc_path, str) and isinstance(loc_line, int) and isinstance(loc_ref, str):
        item: Row = {"path": loc_path, "line": loc_line, "reference": loc_ref}
        if isinstance(loc_end_line, int):
            item["end_line"] = loc_end_line
        if isinstance(part, str):
            item["part"] = part
        return [item]
    return []


def code_relation_evidence(db: sqlite3.Connection, rel_ids: list[str]) -> dict[str, list[Row]]:
    """Batch-load ordered evidence sites for Base + Code relations."""
    if not rel_ids:
        return {}
    found: dict[str, list[Row]] = {}
    for start in range(0, len(rel_ids), 900):
        chunk = rel_ids[start : start + 900]
        marks = ",".join("?" * len(chunk))
        for rel_id, role, part, ev_id, path, line, end_line, col, ref_id in db.execute(
            f"WITH {ALL_REL_EVIDENCE_CTE} "
            "SELECT relation_id, role, part, evidence_id, path, line, end_line, col, ref_id "
            f"FROM all_rel_ev WHERE relation_id IN ({marks}) ORDER BY relation_id, seq",
            chunk,
        ):
            item: Row = {"path": str(path), "line": int(line), "reference": str(ref_id)}
            if end_line is not None:
                item["end_line"] = int(end_line)
            if col is not None:
                item["column"] = int(col)
            if role is not None:
                item["role"] = str(role)
            if part is not None:
                item["part"] = str(part)
            if ev_id is not None:
                item["evidence_id"] = str(ev_id)
            found.setdefault(str(rel_id), []).append(item)
    return found


def definition(db: sqlite3.Connection, key: str) -> Row | None:
    """Require a declaration location before a definition can appear in a path."""
    hit = db.execute(
        f"WITH {ALL_ELEMENTS_CTE} "
        "SELECT name, part, is_test, loc_path, loc_line, loc_end_line, loc_ref, body "
        "FROM all_el WHERE id=?",
        (key,),
    ).fetchone()
    if hit is None:
        return None
    name, part, is_test, loc_path, loc_line, loc_end_line, loc_ref, raw = hit
    body = record_object(json.loads(raw)) if raw else {}
    places = declaration_locations(loc_path, loc_line, loc_end_line, loc_ref, part, body)
    if not places:
        return None
    return {
        "id": key,
        "name": str(name),
        "part": str(part) if part is not None else None,
        "is_test": bool(is_test) if is_test is not None else None,
        "location": places[0],
    }
