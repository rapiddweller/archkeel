# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Page the published verification lists and project bounded topology evidence."""

from __future__ import annotations

import json
import sqlite3
from typing import Any, NamedTuple, cast

from ...exchange.core_evidence import Location
from ...exchange.core_json import as_object
from ...exchange.core_topology import (
    TargetEvidence,
    TargetHold,
    TargetHolds,
    frame_topology,
)
from ..records.locations import Row, indexed_location_reference
from ..records.rows import has_table


class VerificationProjection(NamedTuple):
    """Keep the published result, rule reasons and target holds from one frame together."""

    published: Row | None
    rationales: Row | None
    holds: TargetHolds | None


def read_target_holds(document: Row | sqlite3.Connection) -> TargetHolds | None:
    """Read target holds from a slim DB connection or legacy frame document."""
    if isinstance(document, sqlite3.Connection):
        return read_target_holds_from_db(document)
    raw = document.get("topology")
    if not isinstance(raw, dict) or raw.get("target_holds") is None:
        return None
    topology = frame_topology(document, as_object(document.get("rules", {}), "rules"))
    return topology.target_holds if topology else None


def read_target_holds_from_db(db: sqlite3.Connection) -> TargetHolds | None:
    """Read typed `topology_target_hold` rows directly without decoding a frame blob."""
    if not has_table(db, "topology_target_hold"):
        return None
    rows = db.execute(
        "SELECT fact_id, source, part, evidence_total, evidence_truncated, evidence_json "
        "FROM topology_target_hold ORDER BY seq"
    ).fetchall()
    if not rows:
        return None
    items: list[TargetHold] = []
    for fact_id, source, part, total, truncated, raw_ev in rows:
        ev_items: list[TargetEvidence] = []
        for entry in json.loads(raw_ev):
            if not isinstance(entry, dict):
                continue
            loc_raw = entry.get("location")
            loc = (
                Location(str(loc_raw["path"]), int(loc_raw["line"]))
                if isinstance(loc_raw, dict)
                and isinstance(loc_raw.get("path"), str)
                and type(loc_raw.get("line")) is int
                else None
            )
            ev_items.append(
                TargetEvidence(
                    str(entry.get("id") or ""),
                    entry.get("part") if isinstance(entry.get("part"), str) else None,
                    loc,
                )
            )
        items.append(
            TargetHold(
                str(fact_id),
                str(source),
                part if isinstance(part, str) else None,
                tuple(ev_items),
                int(total),
                bool(truncated),
            )
        )
    return TargetHolds(tuple(items), len(items), False)


def target_row(db: sqlite3.Connection, hold: TargetHold) -> Row:
    """Expose a source link only when that location has a snapshot digest."""
    evidence = []
    has_locations = db.execute("SELECT 1 FROM sqlite_schema WHERE name='location'").fetchone()
    for item in hold.evidence:
        place = item.location
        site = None
        if place is not None:
            site = {
                "path": place.path,
                "line": place.line,
                "reference": indexed_location_reference(db, place.path, place.line)
                if has_locations
                else None,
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
_NESTED = (("missing_packages", "packages"), ("access_conformance", "items"))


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
    return found


def result_rows(published: Row, slot: tuple[str, str | None]) -> list[Any]:
    """Read the rows at a published result slot."""
    name, member = slot
    return cast(
        "list[Any]", published[name] if member is None else cast("Row", published[name])[member]
    )
