# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Read slim Rust Base `element` and `relation` rows for map projections."""

from __future__ import annotations

import json
import sqlite3
from typing import NamedTuple

from .nodes import MapNode, map_node


class ProjectedEdgeRow(NamedTuple):
    """Typed row for projected map edges across legacy and slim schemas."""

    source: str
    target: str | None
    kind: str
    resolution: str
    agg: bool
    site_count: int
    evidence: str
    body: str | None
    target_name: str | None


def is_slim(db: sqlite3.Connection) -> bool:
    """True when `db` uses the Rust slim Base schema (`snapshot_meta`)."""
    return (
        db.execute(
            "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='snapshot_meta'"
        ).fetchone()
        is not None
    )


def _loc_ref_map(db: sqlite3.Connection, loc_ids: list[int]) -> dict[int, str]:
    out: dict[int, str] = {}
    unique = sorted(set(loc_ids))
    for start in range(0, len(unique), 900):
        chunk = unique[start : start + 900]
        marks = ",".join("?" * len(chunk))
        for lid, ref in db.execute(
            f"SELECT loc_id, ref_id FROM location WHERE loc_id IN ({marks})", chunk
        ):
            out[int(lid)] = str(ref)
    return out


def _relation_evidence_batch(
    db: sqlite3.Connection, rel_ids: list[str]
) -> dict[str, list[dict[str, object]]]:
    out: dict[str, list[dict[str, object]]] = {}
    for start in range(0, len(rel_ids), 900):
        chunk = rel_ids[start : start + 900]
        marks = ",".join("?" * len(chunk))
        for rid, p, line, end_line, col, ref, role, epart in db.execute(
            "SELECT re.relation_id, sf.path, l.line, l.end_line, l.col, l.ref_id, re.role, re.part "
            "FROM relation_evidence re "
            "JOIN location l ON l.loc_id=re.loc_id "
            "JOIN source_file sf ON sf.file_id=l.file_id "
            f"WHERE re.relation_id IN ({marks}) ORDER BY re.relation_id, re.seq",
            chunk,
        ):
            site: dict[str, object] = {"path": p, "line": line, "reference": ref}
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


def _format_element_body(row: tuple[object, ...], ref_map: dict[int, str]) -> str:
    (
        eid,
        name,
        kind,
        parent,
        part,
        lang,
        path,
        fid,
        loc_id,
        end_line,
        is_test,
        layer,
        ownership,
        raw,
    ) = row
    obj = json.loads(str(raw))
    obj.update(id=eid, name=name, kind=kind, parent=parent)
    src_ref = ref_map.get(loc_id) if isinstance(loc_id, int) else None
    for col, key in (
        (part, "part"),
        (lang, "language"),
        (path, "path"),
        (fid, "fact_id"),
        (src_ref, "source"),
        (end_line, "body_end_line"),
        (layer, "layer"),
        (ownership, "ownership"),
    ):
        if col is not None:
            obj[key] = col
    if is_test:
        obj["is_test"] = True
    return json.dumps(obj)


def element_bodies_json(db: sqlite3.Connection, rows: list[tuple[object, ...]]) -> list[str]:
    """Hydrate slim `element` tuples with batched `source_loc_id -> location.ref_id`."""
    loc_ids = [r[8] for r in rows if isinstance(r[8], int)]
    ref_map = _loc_ref_map(db, loc_ids) if loc_ids else {}
    return [_format_element_body(row, ref_map) for row in rows]


def element_body_json(db: sqlite3.Connection, row: tuple[object, ...]) -> str:
    """Hydrate one slim `element` SELECT tuple into a full JSON string for `map_node`."""
    return element_bodies_json(db, [row])[0]


def _format_relation_body(
    row: tuple[object, ...], ev_map: dict[str, list[dict[str, object]]] | None
) -> str:
    (rid, src, tgt, kind, part, res, fid, eid, cnt, ev_cnt, incomp, sname, tname, raw) = row
    obj = json.loads(str(raw))
    obj.update(
        id=rid,
        source=src,
        target=tgt,
        kind=kind,
        resolution=res,
        count=cnt,
        evidence_count=ev_cnt,
    )
    if ev_map is not None and ev_cnt:
        obj["evidence"] = ev_map.get(str(rid), [])
    for col, key in (
        (part, "part"),
        (fid, "fact_id"),
        (eid, "edge_id"),
        (sname, "source_name"),
        (tname, "target_name"),
    ):
        if col is not None:
            obj[key] = col
    if incomp:
        obj["origin_evidence_incomplete"] = True
    return json.dumps(obj)


def projected_edge_rows(
    db: sqlite3.Connection,
    sql: str,
    site_weight: str,
    where: str,
    focus: str,
    *,
    slim: bool,
) -> list[ProjectedEdgeRow]:
    """Query projected map edges and hydrate non-aggregate slim relation bodies."""
    tname_expr = "relation.target_name" if slim else "json_extract(relation.body,'$.target_name')"
    rel_cols = ", ".join(f"relation.{c}" for c in SLIM_RELATION_COLS.split(",")) if slim else ""
    select_tail = (
        f"SELECT pairs.source,pairs.target,pairs.kind,pairs.resolution,pairs.aggregate,"
        f"pairs.count,pairs.evidence,{tname_expr},{rel_cols} "
        if slim
        else f"SELECT pairs.*,CASE WHEN NOT aggregate THEN relation.body END,{tname_expr} "
    )
    rows = db.execute(
        sql + ",pairs AS (SELECT source,target,kind,resolution,"
        "count(*)>1 OR max(projected OR origin_kind IN ('source_call','import_site')) "
        "AS aggregate," + site_weight + " AS count,"
        "coalesce(min(id) FILTER (WHERE priority=0),min(id) FILTER (WHERE priority=1)) "
        "AS evidence FROM contributors"
        + where
        + " GROUP BY source,target,kind,resolution) "
        + select_tail
        + "FROM pairs JOIN relation ON relation.id=pairs.evidence ORDER BY pairs.evidence",
        (focus, focus) if focus else (),
    ).fetchall()
    if not slim:
        return [
            ProjectedEdgeRow(
                str(r[0]),
                None if r[1] is None else str(r[1]),
                str(r[2]),
                str(r[3]),
                bool(r[4]),
                int(r[5]),
                str(r[6]),
                None if r[7] is None else str(r[7]),
                None if r[8] is None else str(r[8]),
            )
            for r in rows
        ]
    hydrated = iter(relation_bodies_json(db, [row[8:] for row in rows if not row[4]]))
    return [
        ProjectedEdgeRow(
            str(r[0]),
            None if r[1] is None else str(r[1]),
            str(r[2]),
            str(r[3]),
            bool(r[4]),
            int(r[5]),
            str(r[6]),
            None if r[4] else next(hydrated),
            None if r[7] is None else str(r[7]),
        )
        for r in rows
    ]


def relation_bodies_json(db: sqlite3.Connection, rows: list[tuple[object, ...]]) -> list[str]:
    """Hydrate slim `relation` tuples with batched `relation_evidence` coordinates."""
    ev_ids = [str(r[0]) for r in rows if r[9]]
    ev_map = _relation_evidence_batch(db, ev_ids) if ev_ids else {}
    return [_format_relation_body(row, ev_map) for row in rows]


def relation_body_json(row: tuple[object, ...], db: sqlite3.Connection | None = None) -> str:
    """Hydrate one slim `relation` SELECT tuple into a full JSON string for `_map_edge`."""
    if db is None:
        return _format_relation_body(row, None)
    return relation_bodies_json(db, [row])[0]


SLIM_ELEMENT_COLS = (
    "id,name,kind,parent,part,language,path,fact_id,source_loc_id,"
    "body_end_line,is_test,layer,ownership,body"
)
SLIM_RELATION_COLS = (
    "id,source,target,kind,part,resolution,fact_id,edge_id,count,evidence_count,"
    "origin_incomplete,source_name,target_name,body"
)


def read_map_node(db: sqlite3.Connection, elem_id: str) -> MapNode | None:
    """Read and hydrate one `MapNode` by element ID across legacy and slim schemas."""
    if is_slim(db):
        row = db.execute(
            f"SELECT {SLIM_ELEMENT_COLS} FROM element WHERE id=?", (elem_id,)
        ).fetchone()
        return map_node(element_body_json(db, row)) if row is not None else None
    row = db.execute("SELECT body FROM element WHERE id=?", (elem_id,)).fetchone()
    return map_node(row[0]) if row is not None else None


def load_context_nodes(db: sqlite3.Connection, candidates: set[str]) -> dict[str, MapNode]:
    """Read outside boundary endpoints and their ancestor context nodes."""
    if is_slim(db):
        ecols = ", ".join(f"element.{c}" for c in SLIM_ELEMENT_COLS.split(","))
        rows = db.execute(
            "WITH RECURSIVE context(id) AS (SELECT value FROM json_each(?) UNION "
            "SELECT element.parent FROM context JOIN element USING(id)) "
            f"SELECT {ecols} FROM context JOIN element USING(id)",
            (json.dumps(sorted(candidates)),),
        ).fetchall()
        return {node["id"]: node for node in (map_node(b) for b in element_bodies_json(db, rows))}
    legacy_rows = db.execute(
        "WITH RECURSIVE context(id) AS (SELECT value FROM json_each(?) UNION "
        "SELECT element.parent FROM context JOIN element USING(id)) "
        "SELECT body FROM context JOIN element USING(id)",
        (json.dumps(sorted(candidates)),),
    ).fetchall()
    return {node["id"]: node for node in (map_node(body) for (body,) in legacy_rows)}


def load_scanned_parts(db: sqlite3.Connection) -> set[str]:
    """Read distinct scanned part identifiers from `coverage_part` (slim) or `frame` (legacy)."""
    parts: set[str] = set()
    if is_slim(db):
        parts.update(
            r[0]
            for r in db.execute("SELECT DISTINCT part FROM coverage_part WHERE part IS NOT NULL")
            if isinstance(r[0], str)
        )
    elif db.execute("SELECT 1 FROM sqlite_schema WHERE name='frame'").fetchone():
        parts.update(
            r[0]
            for r in db.execute(
                "SELECT DISTINCT json_extract(value,'$.part') FROM frame, "
                "json_each(document,'$.coverage') WHERE json_extract(value,'$.part') IS NOT NULL"
            )
            if isinstance(r[0], str)
        )
    epart = "part" if is_slim(db) else "json_extract(body,'$.part')"
    parts.update(
        r[0]
        for r in db.execute(
            f"SELECT DISTINCT {epart} FROM element WHERE kind='module' AND {epart} IS NOT NULL"
        )
        if isinstance(r[0], str)
    )
    return parts


def fetch_component_grants_raw(
    db: sqlite3.Connection, where: str, params: list[str]
) -> list[dict[str, object]]:
    """Read `requires` grant JSON records across legacy and slim schemas."""
    slim = is_slim(db)
    sel_cols = SLIM_RELATION_COLS if slim else "body"
    out: list[dict[str, object]] = []
    for row in db.execute(f"SELECT {sel_cols} FROM relation WHERE {where} ORDER BY id", params):
        raw = relation_body_json(row) if slim else row[0]
        out.append(json.loads(raw))
    return out


def relation_exprs(db: sqlite3.Connection) -> tuple[bool, str, str, str]:
    """Return `(slim, part_expr, res_expr, count_expr)` for `relation` projections."""
    slim = is_slim(db)
    if slim:
        return True, "relation.part", "relation.resolution", "coalesce(relation.count,1)"
    return (
        False,
        "json_extract(relation.body,'$.part')",
        "json_extract(relation.body,'$.resolution')",
        "coalesce(json_extract(relation.body,'$.count'),1)",
    )


def boundary_grant_counts(db: sqlite3.Connection, component: str) -> tuple[int, int]:
    """Return `(inbound_grants, outbound_grants)` for `component`."""
    slim = is_slim(db)
    src_col = "source_name" if slim else "json_extract(body,'$.source_name')"
    dst_col = "target_name" if slim else "json_extract(body,'$.target_name')"
    in_g = db.execute(
        f"SELECT count(*) FROM relation WHERE kind='requires' AND {dst_col}=?", (component,)
    ).fetchone()[0]
    out_g = db.execute(
        f"SELECT count(*) FROM relation WHERE kind='requires' AND {src_col}=?", (component,)
    ).fetchone()[0]
    return int(in_g), int(out_g)


def aggregate_relation_rows(
    db: sqlite3.Connection,
    sql: str,
    site_weight: str,
    source: str,
    target: str | None,
    kind: str,
    resolution: str,
    cursor: str,
    limit: int,
) -> tuple[list[str], int, int, str]:
    """Run the aggregate-relations query across legacy and slim schemas."""
    slim = is_slim(db)
    rel_cols = (
        ", ".join(f"relation.{c}" for c in SLIM_RELATION_COLS.split(","))
        if slim
        else "relation.body"
    )
    rows = db.execute(
        sql + ",chosen AS MATERIALIZED (SELECT * FROM contributors "
        "WHERE source=? AND target IS ? AND kind=? AND resolution=?), "
        "origins AS (SELECT part,origin_kind,source_kind,priority,"
        "count(*) AS total,sum(weight) AS weight "
        "FROM chosen GROUP BY part,origin_kind,source_kind,priority), "
        f"stats AS (SELECT sum(total) AS total,{site_weight} AS count,"
        "json_group_array(json_object('part',part,'kind',origin_kind,"
        "'source_kind',source_kind,'total',total,'count',weight)) AS origins FROM origins), "
        "page AS (SELECT id FROM chosen WHERE id>? ORDER BY id LIMIT ?) "
        f"SELECT stats.total,stats.count,stats.origins,relation.id IS NOT NULL,{rel_cols} "
        "FROM stats LEFT JOIN page ON true LEFT JOIN relation ON relation.id=page.id "
        "ORDER BY page.id",
        (source, target, kind, resolution, cursor, limit + 1),
    ).fetchall()
    if slim:
        bodies = relation_bodies_json(db, [r[4:] for r in rows if r[3]])
    else:
        bodies = [str(r[4]) for r in rows if r[3]]
    return bodies, int(rows[0][0] or 0), int(rows[0][1] or 0), str(rows[0][2])
