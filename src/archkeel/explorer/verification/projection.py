# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Page the published verification lists and project bounded topology evidence."""

from __future__ import annotations

import sqlite3
from typing import Any, NamedTuple, cast

from ...exchange.core_json import as_object
from ...exchange.core_topology import TargetHold, TargetHolds, frame_topology
from ..records.locations import Row, indexed_location_reference


class VerificationProjection(NamedTuple):
    """Keep the published result, rule reasons and target holds from one frame together."""

    published: Row | None
    rationales: Row | None
    holds: TargetHolds | None


def read_target_holds(document: Row) -> TargetHolds | None:
    """Use the frame reader to qualify each native hold and its evidence."""
    raw = document.get("topology")
    if not isinstance(raw, dict) or raw.get("target_holds") is None:
        return None
    topology = frame_topology(document, as_object(document.get("rules", {}), "rules"))
    return topology.target_holds if topology else None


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
