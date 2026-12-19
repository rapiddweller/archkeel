# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Read slim Rust Base tables for relationship, atlas, sites, and contract-basis reviews."""

from __future__ import annotations

import json
import sqlite3

from ..records.locations import Row
from ..records.rows import has_table


def is_slim(db: sqlite3.Connection) -> bool:
    """True when `db` uses the Rust slim Base store schema (`snapshot_meta`)."""
    return has_table(db, "snapshot_meta")


def load_slim_contract_frame(db: sqlite3.Connection, *, all_links: bool) -> Row:
    """Reconstruct the `contract_basis` frame slice from typed Rust Base tables."""
    summary = db.execute(
        "SELECT engineering_unavailable FROM verification_summary LIMIT 1"
    ).fetchone()
    eng_unavail = json.loads(summary[0]) if summary and summary[0] else None
    engineering: dict[str, Row] = {}
    for rule, raw in db.execute("SELECT rule, body_json FROM engineering_observation ORDER BY id"):
        engineering[rule] = json.loads(raw)
    rationales = {
        rule: text for rule, text in db.execute("SELECT rule, text FROM rationale ORDER BY rule")
    }
    premises: dict[str, list[Row]] = {}
    for rule, raw in db.execute("SELECT rule, body_json FROM rule_premise ORDER BY rule, seq"):
        premises.setdefault(rule, []).append(json.loads(raw))
    locations: dict[str, Row] = {}
    if engineering:
        for ref_id, path, line, end_line, col in db.execute(
            "SELECT l.ref_id, sf.path, l.line, l.end_line, l.col "
            "FROM location l JOIN source_file sf ON sf.file_id=l.file_id"
        ):
            locations[ref_id] = {
                "path": path,
                "line": line,
                **({"end_line": end_line} if end_line is not None else {}),
                **({"column": col} if col is not None else {}),
            }
    frame: Row = {
        "premises": premises or None,
        "engineering": engineering or None,
        "engineering_unavailable": eng_unavail,
        "rule_rationales": rationales or None,
        "locations": locations if engineering else None,
    }
    if not all_links:
        return frame
    patterns: dict[str, dict[str, object]] = {}
    for rule, pat_id, raw in db.execute(
        "SELECT rule, pattern_id, body_json FROM window_pattern ORDER BY rule, seq"
    ):
        patterns.setdefault(rule, {})[str(pat_id or "")] = json.loads(raw)
    holds: dict[str, list[Row]] = {}
    for rule, cause, detail, raw_ids in db.execute(
        "SELECT rule, cause, detail, gap_ids_json FROM rule_hold ORDER BY rule, seq"
    ):
        holds.setdefault(rule, []).append(
            {
                "kind": cause,
                **({"reason": detail} if detail is not None else {}),
                "gap_ids": json.loads(raw_ids) if raw_ids else [],
            }
        )
    declared_reach = {
        rule: json.loads(raw)
        for rule, raw in db.execute(
            "SELECT id, fail_from_declared_reach_json FROM rule_verdict "
            "WHERE fail_from_declared_reach_json IS NOT NULL"
        )
    }
    rule_windows = {
        rule: json.loads(raw_body) if raw_body else {"ids": json.loads(raw_ids)}
        for rule, raw_ids, raw_body in db.execute(
            "SELECT rule, ids_json, body_json FROM rule_window"
        )
    }
    frame.update(
        window_patterns=patterns or None,
        rule_holds=holds or None,
        fail_from_declared_reach=declared_reach or None,
        rule_windows=rule_windows or None,
        verification={
            "rules": [
                {"id": rid, **json.loads(raw)}
                for rid, raw in db.execute("SELECT id, body_json FROM rule_verdict ORDER BY id")
            ],
            "windows": [
                {"open": not approved, **json.loads(raw), "rule": rule, "id": wid}
                for rule, wid, approved, raw in db.execute(
                    "SELECT rule, id, approved, body_json "
                    "FROM verification_window ORDER BY rule, id"
                )
            ],
            "gaps": [
                {"id": gid, **json.loads(raw)}
                for gid, raw in db.execute(
                    "SELECT id, body_json FROM gap WHERE kind!='rule_unknown' ORDER BY id"
                )
            ],
        },
    )
    return frame


def rule_statuses(db: sqlite3.Connection) -> dict[str, str]:
    """Read `{rule_id: status}` from `rule_verdict` across legacy and slim schemas."""
    if not has_table(db, "rule_verdict"):
        return {}
    sql = (
        "SELECT id,status FROM rule_verdict"
        if is_slim(db)
        else "SELECT id,json_extract(body,'$.status') FROM rule_verdict"
    )
    return dict(db.execute(sql))


def load_scoped_violations(
    db: sqlite3.Connection, clauses: list[str], params: list[str]
) -> list[str]:
    """Read scoped violation JSON bodies across legacy and slim schemas."""
    col = "body_json" if is_slim(db) else "body"
    where = " AND ".join(clauses) if clauses else "1=1"
    return [
        raw
        for (raw,) in db.execute(f"SELECT {col} FROM violation WHERE {where} ORDER BY id", params)
    ]


def load_access_conformance_rows(
    db: sqlite3.Connection, where: str, params: list[str]
) -> list[Row]:
    """Load `access_conformance` JSON records across legacy and slim schemas."""
    col = "evidence_json" if is_slim(db) else "body"
    sql = f"SELECT {col} FROM access_conformance WHERE {where}"
    return [json.loads(raw) for (raw,) in db.execute(sql, params)]


def hydrate_slim_site_relation(
    db: sqlite3.Connection, row: tuple[object, ...]
) -> tuple[str, str | None, str | None, str, str]:
    """Hydrate one slim `relation` row into `(id, source, target, kind, body_json)`."""
    (rid, src, tgt, kind, part, res, fid, eid, cnt, ev_cnt, incomp, sname, tname, raw) = row
    obj: Row = json.loads(str(raw))
    ev = [
        {
            "path": p,
            "line": line,
            "reference": ref,
            **({"role": role} if role is not None else {}),
            **({"part": epart} if epart is not None else {}),
        }
        for p, line, ref, role, epart in db.execute(
            "SELECT sf.path, l.line, l.ref_id, re.role, re.part "
            "FROM relation_evidence re "
            "JOIN location l ON l.loc_id=re.loc_id "
            "JOIN source_file sf ON sf.file_id=l.file_id "
            "WHERE re.relation_id=? ORDER BY re.seq",
            (rid,),
        )
    ]
    obj.update(
        id=rid,
        source=src,
        target=tgt,
        kind=kind,
        resolution=res,
        count=cnt,
        evidence_count=ev_cnt,
        evidence=ev,
    )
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
    return (
        str(rid),
        None if src is None else str(src),
        None if tgt is None else str(tgt),
        str(kind),
        json.dumps(obj),
    )
