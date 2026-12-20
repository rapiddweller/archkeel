# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Page the published verification lists and project bounded topology evidence."""

from __future__ import annotations

import json
import sqlite3
from typing import Any, NamedTuple

from ...exchange.core_evidence import Location
from ...exchange.core_topology import TargetEvidence, TargetHold, TargetHolds
from ..records.locations import Row, indexed_location_reference


class VerificationProjection(NamedTuple):
    """Keep the published result and rule reasons from one snapshot together."""

    published: Row | None
    rationales: Row | None


def read_target_holds(db: sqlite3.Connection, page: range) -> TargetHolds | None:
    """Read a page of holds with the total and coverage reported by the producer."""
    summary = db.execute(
        "SELECT json_extract(verdict_view_json, '$.target_holds.total'),"
        "json_extract(verdict_view_json, '$.target_holds.truncated') "
        "FROM verification_summary LIMIT 1"
    ).fetchone()
    if summary is None or summary[0] is None:
        return None
    total, truncated = summary
    rows = db.execute(
        "SELECT fact_id, source, part, evidence_total, evidence_truncated, evidence_json "
        "FROM topology_target_hold ORDER BY seq LIMIT ? OFFSET ?",
        (len(page), page.start),
    ).fetchall()
    items: list[TargetHold] = []
    for fact_id, source, part, ev_total, ev_truncated, ev_json in rows:
        evidence: list[TargetEvidence] = []
        for entry in json.loads(ev_json or "[]"):
            if not isinstance(entry, dict):
                continue
            raw_loc = entry.get("location")
            loc = (
                Location(
                    path=str(raw_loc["path"]),
                    line=int(raw_loc["line"]),
                )
                if isinstance(raw_loc, dict)
                and isinstance(raw_loc.get("path"), str)
                and isinstance(raw_loc.get("line"), int)
                else None
            )
            evidence.append(
                TargetEvidence(
                    id=str(entry.get("id") or ""),
                    part=(str(entry["part"]) if isinstance(entry.get("part"), str) else None),
                    location=loc,
                )
            )
        items.append(
            TargetHold(
                fact_id=str(fact_id),
                source=str(source),
                part=str(part) if isinstance(part, str) else None,
                evidence=tuple(evidence),
                evidence_total=int(ev_total),
                evidence_truncated=bool(ev_truncated),
            )
        )
    return TargetHolds(items=tuple(items), total=int(total), truncated=bool(truncated))


def target_row(db: sqlite3.Connection, hold: TargetHold) -> Row:
    """Expose a source link only when that location has a snapshot digest."""
    evidence = []
    for item in hold.evidence:
        place = item.location
        site = None
        if place is not None:
            site = {
                "path": place.path,
                "line": place.line,
                "reference": indexed_location_reference(db, place.path, place.line),
            }
        evidence.append({"id": item.id, "part": item.part, "location": site})
    return {
        "fact_id": hold.fact_id,
        "source": hold.source,
        "part": hold.part,
        "evidence": evidence,
        "evidence_total": hold.evidence_total,
        "evidence_truncated": hold.evidence_truncated,
    }


# A list of the published result is paged. The names are read from the result, so a list that the
# core adds is paged at once. Nested objects whose list member grows with the run are listed here.
_NESTED = (("missing_packages", "packages"),)


def result_slots(published: Row) -> list[tuple[str, str | None]]:
    """Every list of the result: `(name, None)`, or `(object, member)` for a nested list."""
    found: list[tuple[str, str | None]] = [
        (name, None) for name, value in published.items() if isinstance(value, list)
    ]
    found += [
        (name, member)
        for name, member in _NESTED
        if isinstance(nested := published.get(name), dict) and isinstance(nested.get(member), list)
    ]
    if isinstance(inventories := published.get("scope_holds"), dict):
        for rule, inventory in inventories.items():
            if isinstance(inventory, dict) and isinstance(inventory.get("holds"), list):
                found.append(("scope_holds", rule))
    return found


def _json_rows(db: sqlite3.Connection, sql: str, params: tuple[object, ...] = ()) -> list[Row]:
    return [json.loads(raw) for (raw,) in db.execute(sql, params)]


def read_rule_holds(db: sqlite3.Connection) -> dict[str, list[Row]]:
    """Read `rule_hold` rows grouped by rule id."""
    grouped: dict[str, list[Row]] = {}
    for rule, cause, detail, gap_ids_json, gap_ids_total in db.execute(
        "SELECT rule, cause, detail, gap_ids_json, gap_ids_total FROM rule_hold ORDER BY rule, seq"
    ):
        ids = json.loads(gap_ids_json or "[]")
        hold: Row = {"kind": str(cause), "gap_ids": ids}
        if detail is not None:
            hold["reason"] = str(detail)
        if isinstance(gap_ids_total, int) and gap_ids_total > len(ids):
            hold["gap_ids_total"] = gap_ids_total
        grouped.setdefault(str(rule), []).append(hold)
    return grouped


def read_rule_windows(db: sqlite3.Connection) -> dict[str, Row]:
    """Read `rule_window` rows keyed by rule id."""
    found: dict[str, Row] = {}
    for rule, ids_json, body_json in db.execute(
        "SELECT rule, ids_json, body_json FROM rule_window ORDER BY rule"
    ):
        raw = body_json if body_json else f'{{"ids":{ids_json or "[]"}}}'
        body = json.loads(raw)
        if isinstance(body, dict):
            found[str(rule)] = body
    return found


def read_rule_premises(db: sqlite3.Connection) -> dict[str, list[Row]]:
    """Read `rule_premise` rows grouped by rule id."""
    grouped: dict[str, list[Row]] = {}
    for rule, body_json in db.execute(
        "SELECT rule, body_json FROM rule_premise ORDER BY rule, seq"
    ):
        grouped.setdefault(str(rule), []).append(json.loads(body_json))
    return grouped


def read_access_rows(
    db: sqlite3.Connection,
    where: str = "1=1",
    params: list[str] | tuple[str, ...] = (),
    *,
    page: range | None = None,
) -> list[Row]:
    """Read access decisions in publication order, optionally for a single page."""
    keys = (
        "rule",
        "source_component",
        "target_component",
        "verdict",
        "fact_id",
        "observed_binding",
        "contract_declaration",
        "granted_operation",
        "reason",
    )
    out: list[Row] = []
    query = (
        "SELECT rule, source_component, target_component, verdict, fact_id, "
        "observed_binding, contract_declaration, granted_operation, reason, evidence_json "
        f"FROM access_conformance WHERE {where} ORDER BY id"
    )
    bindings: tuple[str | int, ...] = tuple(params)
    if page is not None:
        query += " LIMIT ? OFFSET ?"
        bindings += (len(page), page.start)
    for r in db.execute(query, bindings):
        parsed = json.loads(r[-1] or "[]")
        base = dict(zip(keys, r[:-1], strict=True))
        if isinstance(parsed, dict):
            out.append(base | parsed)
        else:
            out.append(base | {"evidence": parsed if isinstance(parsed, list) else []})
    return out


def read_windows_map(db: sqlite3.Connection) -> dict[str, list[Row]]:
    """Read `verification_window` rows grouped by rule id with typed open status and location."""
    grouped: dict[str, list[Row]] = {}
    for rule, file, line, approved, body_json in db.execute(
        "SELECT rule, file, line, approved, body_json FROM verification_window ORDER BY rule, id"
    ):
        row: Row = json.loads(body_json)
        row.setdefault("rule", str(rule))
        row.setdefault("open", not bool(approved))
        if isinstance(file, str) and file and "locations" not in row:
            row["locations"] = [{"path": file, "line": line}]
        grouped.setdefault(str(rule), []).append(row)
    return grouped


def read_collection_gaps(db: sqlite3.Connection) -> list[Row]:
    """Read `collection_gap` rows in sequence order."""
    return _json_rows(db, "SELECT body_json FROM collection_gap ORDER BY seq")


def read_rust_indirect_calls(db: sqlite3.Connection) -> list[Row]:
    """Read `rust_indirect_call` rows in sequence order."""
    return _json_rows(db, "SELECT body_json FROM rust_indirect_call ORDER BY seq")


def read_gap_locations(db: sqlite3.Connection) -> dict[str, list[Row]]:
    """Read resolved locations from `gap_location` keyed by gap row id."""
    found: dict[str, list[Row]] = {}
    for gid, path, line, end_line, col in db.execute(
        "SELECT gap_id, path, line, end_line, col FROM gap_location ORDER BY gap_id, seq"
    ):
        loc: Row = {"path": str(path), "line": int(line)}
        if end_line is not None:
            loc["end_line"] = int(end_line)
        if col is not None:
            loc["column"] = int(col)
        found.setdefault(str(gid), []).append(loc)
    return found


def read_gaps(db: sqlite3.Connection) -> list[Row]:
    """Read non-rule `gap` rows with their Core `fact_id` and `gap_location` coordinates."""
    gap_locs = read_gap_locations(db)
    gaps: list[Row] = []
    for gid, kind, rule, subject, reason, at, part, body_json in db.execute(
        "SELECT id, kind, rule, subject, reason, at, part, body_json "
        "FROM gap WHERE kind!='rule_unknown' ORDER BY id"
    ):
        body = json.loads(body_json) if body_json else {}
        entry: Row = body if isinstance(body, dict) else {}
        entry["id"] = entry.get("fact_id") or str(gid)
        entry.setdefault("kind", str(kind))
        entry.setdefault("subject", str(subject))
        entry.setdefault("reason", str(reason))
        if rule is not None:
            entry.setdefault("rule", str(rule))
        if at is not None:
            entry.setdefault("at", str(at))
        if part is not None:
            entry.setdefault("part", str(part))
        if locs := gap_locs.get(str(gid)):
            entry["locations"] = locs
        gaps.append(entry)
    return gaps


def result_rows(published: Row, slot: tuple[str, str | None]) -> list[Any]:
    """Read the rows at a published result slot."""
    name, member = slot
    rows = published[name]
    if member is not None and isinstance(rows, dict):
        rows = rows[member]
        if name == "scope_holds" and isinstance(rows, dict):
            rows = rows["holds"]
    if not isinstance(rows, list):
        raise ValueError(f"invalid verification list {name}")
    return rows
