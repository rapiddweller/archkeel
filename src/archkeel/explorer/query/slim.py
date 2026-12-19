# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Read slim Rust Base snapshot metadata and hydrate typed `element`/`relation` rows."""

from __future__ import annotations

import json
import sqlite3
from collections.abc import Callable
from pathlib import Path

from ..records.locations import Row
from ..records.rows import has_table

_IN_CHUNK = 900


def _relation_evidence_batch(db: sqlite3.Connection, rel_ids: list[str]) -> dict[str, list[Row]]:
    """Fetch ordered `relation_evidence` items with coordinates for many relation IDs."""
    out: dict[str, list[Row]] = {}
    for start in range(0, len(rel_ids), _IN_CHUNK):
        chunk = rel_ids[start : start + _IN_CHUNK]
        marks = ",".join("?" * len(chunk))
        for rid, p, line, end_line, col, ref, role, epart in db.execute(
            "SELECT re.relation_id, sf.path, l.line, l.end_line, l.col, l.ref_id, re.role, re.part "
            "FROM relation_evidence re "
            "JOIN location l ON l.loc_id=re.loc_id "
            "JOIN source_file sf ON sf.file_id=l.file_id "
            f"WHERE re.relation_id IN ({marks}) ORDER BY re.relation_id, re.seq",
            chunk,
        ):
            site: Row = {"path": p, "line": line, "reference": ref}
            if end_line is not None:
                site["end_line"] = end_line
            if col is not None:
                site["column"] = col
            if role is not None:
                site["role"] = role
            if epart is not None:
                site["part"] = epart
            out.setdefault(str(rid), []).append(site)
    return out


def format_relation_display_names(items: list[Row], readable: Callable[[str], str]) -> None:
    """Populate `source_display_name` / `target_display_name` on returned relation items."""
    for item in items:
        for key, display_key in (
            ("source_name", "source_display_name"),
            ("target_name", "target_display_name"),
        ):
            if isinstance(text := item.get(key), str):
                item[display_key] = readable(text)


def attach_store_layers(answer: Row, *, slim: bool) -> Row:
    """Attach explicit Q20 `store_layers` metadata to Rust Base responses."""
    if slim and "store_layers" not in answer:
        return answer | {
            "store_layers": {"present": ["base"], "code": "not_requested", "code_error": None}
        }
    return answer


def open_analysis_context(db: sqlite3.Connection, root: Path) -> tuple[bool, str | None]:
    """Read `(slim, coverage_json)` and verify the snapshot belongs to `root`."""
    slim = has_table(db, "snapshot_meta")
    if slim:
        saved_root, coverage = read_slim_analysis(db)
    else:
        saved_root, coverage = db.execute("SELECT root,coverage FROM analysis").fetchone()
    if Path(saved_root) != root.resolve():
        raise ValueError("snapshot belongs to another repository")
    return slim, coverage


def read_slim_analysis(db: sqlite3.Connection) -> tuple[str, str | None]:
    """Read `(root, coverage_json)` from typed Rust Base tables matching legacy coverage shape."""
    meta = db.execute(
        "SELECT root, artifact_kind, complete FROM snapshot_meta WHERE complete=1"
    ).fetchone()
    if meta is None:
        raise ValueError("incomplete Rust Base snapshot")
    root_path, artifact_kind, _ = meta
    if artifact_kind == "target":
        return str(root_path), None
    parts = db.execute(
        "SELECT part, language, state_source_calls, files_indexed, files_with_symbols, "
        "files_with_calls, symbols_count, calls_count, imports_count, entry_points_json, "
        "source_call_limitations_json FROM coverage_part ORDER BY part"
    ).fetchall()
    summary = db.execute(
        "SELECT status, complete, truncated, total, observed_only FROM verification_summary LIMIT 1"
    ).fetchone()
    observed_only = (
        bool(summary[4]) if summary and summary[4] is not None else artifact_kind == "discovery"
    )
    part_entries: list[Row] = [
        {
            "part": p[0] or None,
            "language": p[1],
            "facts": {"calls": p[7], "imports": p[8], "symbols": p[6]},
            "files_indexed": p[3],
            "files_with_calls": p[5],
            "files_with_symbols": p[4],
            "entry_points": json.loads(p[9]) if p[9] else None,
        }
        for p in parts
    ]
    packages = sorted(
        {
            str(pkg)
            for (pkg,) in db.execute(
                "SELECT DISTINCT json_extract(body,'$.target_module') FROM relation "
                "WHERE kind='import_site' AND resolution='external' "
                "AND json_extract(body,'$.evidence_class')='FACT' "
                "AND json_extract(body,'$.target_module') IS NOT NULL"
            )
            if pkg
        }
    )
    gaps_text: list[str] | None = None
    if not observed_only:
        coll_cnt = db.execute("SELECT count(*) FROM gap WHERE kind='collection_gap'").fetchone()[0]
        if coll_cnt:
            gaps_text = [f"incomplete scope: the collector reports {coll_cnt} coverage gaps"]
    coverage: Row = {
        "complete": bool(summary[1]) if summary and summary[1] is not None else None,
        "truncated": bool(summary[2]) if summary and summary[2] is not None else None,
        "total": summary[3] if summary else None,
        "gaps": gaps_text,
        "verdict": summary[0] if summary else None,
        "observed_only": observed_only,
        "parts": part_entries,
        "external_imports": {"packages": packages[:12], "total": len(packages)},
    }
    if observed_only and any(p[2] != "complete" for p in parts):
        coverage["call_coverage_partial"] = True
    limitations = [str(text) for p in parts if p[10] for text in json.loads(p[10])]
    if limitations:
        coverage["call_coverage_limitations"] = limitations
    return str(root_path), json.dumps(coverage)


def fetch_slim_rows(
    db: sqlite3.Connection,
    table: str,
    where: str,
    params: list[str],
    cursor: str,
    limit: int,
    *,
    search_term: str | None = None,
) -> tuple[list[tuple[str, Row]], list[str]]:
    """Fetch and hydrate slim `element` or `relation` rows for dispatch queries."""
    if table == "relation":
        rows = db.execute(
            "SELECT id, source, target, kind, part, resolution, fact_id, edge_id, "
            "count, evidence_count, origin_incomplete, source_name, target_name, body "
            f"FROM relation WHERE {where} AND id>? ORDER BY id LIMIT ?",
            (*params, cursor, limit + 1),
        ).fetchall()
        page = rows[:limit]
        ev_map = _relation_evidence_batch(db, [str(r[0]) for r in page])
        items: list[tuple[str, Row]] = []
        for row in page:
            (rid, src, tgt, kind, part, res, fid, eid, cnt, ev_cnt, incomp, sname, tname, raw) = row
            item: Row = json.loads(raw)
            item.update(
                id=rid,
                source=src,
                target=tgt,
                kind=kind,
                resolution=res,
                count=cnt,
                evidence_count=ev_cnt,
                evidence=ev_map.get(str(rid), []),
            )
            for col, key in (
                (part, "part"),
                (fid, "fact_id"),
                (eid, "edge_id"),
                (sname, "source_name"),
                (tname, "target_name"),
            ):
                if col is not None:
                    item[key] = col
            if incomp:
                item["origin_evidence_incomplete"] = True
            items.append((str(rid), item))
        return items, [str(r[0]) for r in rows]

    cols = (
        "e.id, e.name, e.kind, e.parent, e.part, e.language, e.path, e.fact_id, "
        "l.ref_id, sf.path, l.line, l.end_line, l.col, "
        "e.body_end_line, e.is_test, e.layer, e.ownership, e.body"
    )
    if search_term is not None:
        raw_rows = db.execute(
            "WITH ranked AS NOT MATERIALIZED ("
            "SELECT id,name,kind,parent,part,language,path,fact_id,source_loc_id,"
            "body_end_line,is_test,layer,ownership,body,"
            "CASE WHEN name=? OR json_extract(body,'$.display_name')=? THEN 0 "
            "WHEN lower(name)=lower(?) OR lower(json_extract(body,'$.display_name'))=lower(?) "
            f"THEN 1 ELSE 2 END AS priority FROM element WHERE {where}) "
            f"SELECT {cols} FROM ranked e "
            "LEFT JOIN location l ON l.loc_id=e.source_loc_id "
            "LEFT JOIN source_file sf ON sf.file_id=l.file_id "
            "WHERE ?='' OR (e.priority,e.id) >= ((SELECT priority FROM ranked WHERE id=?),?) "
            "ORDER BY e.priority,e.id LIMIT ?",
            (
                search_term,
                search_term,
                search_term,
                search_term,
                *params,
                cursor,
                cursor,
                cursor,
                limit + 1 + bool(cursor),
            ),
        ).fetchall()
        if cursor:
            if not raw_rows or raw_rows[0][0] != cursor:
                raise ValueError("stale or invalid search cursor")
            raw_rows = raw_rows[1:]
    else:
        raw_rows = db.execute(
            f"SELECT {cols} FROM element e "
            "LEFT JOIN location l ON l.loc_id=e.source_loc_id "
            "LEFT JOIN source_file sf ON sf.file_id=l.file_id "
            f"WHERE {where} AND e.id>? ORDER BY e.id LIMIT ?",
            (*params, cursor, limit + 1),
        ).fetchall()
    hydrated: list[tuple[str, Row]] = []
    for row in raw_rows[:limit]:
        (
            eid,
            name,
            kind,
            parent,
            part,
            lang,
            path,
            fid,
            source_ref,
            loc_path,
            loc_line,
            loc_end,
            loc_col,
            end_line,
            is_test,
            layer,
            ownership,
            raw,
        ) = row
        item = json.loads(raw)
        item.update(id=eid, name=name, kind=kind, parent=parent)
        for col, key in (
            (part, "part"),
            (lang, "language"),
            (path, "path"),
            (fid, "fact_id"),
            (source_ref, "source"),
            (end_line, "body_end_line"),
            (layer, "layer"),
            (ownership, "ownership"),
        ):
            if col is not None:
                item[key] = col
        if is_test:
            item["is_test"] = True
        if (
            "declaration_evidence" not in item
            and kind != "module"
            and source_ref is not None
            and loc_path is not None
            and loc_line is not None
        ):
            decl: Row = {"path": loc_path, "line": loc_line, "reference": source_ref}
            if loc_end is not None:
                decl["end_line"] = loc_end
            if loc_col is not None:
                decl["column"] = loc_col
            item["declaration_evidence"] = [decl]
        hydrated.append((str(eid), item))
    return hydrated, [str(r[0]) for r in raw_rows]


def apply_target_declarations(db: sqlite3.Connection, scene: Row, *, slim: bool) -> None:
    """Attach optional `declared_uml` and `declared_hold` entries for a Target map scene."""
    if db.execute(
        "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='declared_uml'"
    ).fetchone():
        uml_col = "body_json" if slim else "body"
        uml = json.loads(db.execute(f"SELECT {uml_col} FROM declared_uml").fetchone()[0])
        if uml is not None:
            scene["declared_uml"] = uml
    if db.execute(
        "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='declared_hold'"
    ).fetchone():
        hold_col = "body_json" if slim else "body"
        scene["declared_hold"] = [
            json.loads(body) for (body,) in db.execute(f"SELECT {hold_col} FROM declared_hold")
        ]


def read_cursor_identity(db: sqlite3.Connection, *, slim: bool) -> tuple[object, ...]:
    """Read the 3-tuple identity used to scope search cursors."""
    sql = (
        "SELECT built_at_head, evidence_key, contract_revision FROM snapshot_meta WHERE complete=1"
        if slim
        else "SELECT revision,source,contract FROM snapshot"
    )
    return tuple(db.execute(sql).fetchone())


def fetch_page_rows(
    db: sqlite3.Connection,
    table: str,
    where: str,
    params: list[str],
    cursor: str,
    limit: int,
    *,
    slim: bool,
    search_term: str | None = None,
) -> tuple[list[Row], list[str]]:
    """Fetch bounded element or relation rows across legacy and slim schemas."""
    if slim:
        hydrated, ids = fetch_slim_rows(
            db, table, where, params, cursor, limit, search_term=search_term
        )
        return [item for _, item in hydrated], ids
    if search_term is not None:
        raw_rows = db.execute(
            "WITH ranked AS NOT MATERIALIZED ("
            "SELECT id,body,CASE WHEN name=? OR json_extract(body,'$.display_name')=? "
            "THEN 0 WHEN lower(name)=lower(?) OR "
            "lower(json_extract(body,'$.display_name'))=lower(?) THEN 1 ELSE 2 END "
            f"AS priority FROM element WHERE {where}) SELECT id,body FROM ranked "
            "WHERE ?='' OR (priority,id) >= ((SELECT priority FROM ranked WHERE id=?),?) "
            "ORDER BY priority,id LIMIT ?",
            (
                search_term,
                search_term,
                search_term,
                search_term,
                *params,
                cursor,
                cursor,
                cursor,
                limit + 1 + bool(cursor),
            ),
        ).fetchall()
        if cursor:
            if not raw_rows or raw_rows[0][0] != cursor:
                raise ValueError("stale or invalid search cursor")
            raw_rows = raw_rows[1:]
    else:
        raw_rows = db.execute(
            f"SELECT id,body FROM {table} WHERE {where} AND id>? ORDER BY id LIMIT ?",
            (*params, cursor, limit + 1),
        ).fetchall()
    return [json.loads(r[1]) for r in raw_rows[:limit]], [str(r[0]) for r in raw_rows]
