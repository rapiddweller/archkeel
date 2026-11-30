# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Expose source-backed external calls without claiming runtime binding."""

import sqlite3
from collections.abc import Callable
from pathlib import Path
from typing import NotRequired

from .explorer_story_evidence import _Location, _relation
from .explorer_story_spec import _ExternalClaim
from .explorer_story_sql import _DirectionEvidence, _sqlite_direction


class _ExternalRow(_DirectionEvidence):
    system: str
    label: str
    status: str
    evidence: list[_Location]
    reason: str
    binding: NotRequired[str]


def _imports(
    db: sqlite3.Connection,
    module: str,
    systems: dict[str, tuple[str, str]],
    location: Callable[[object], _Location | None],
) -> set[str]:
    imported: set[str] = set()
    for record in db.execute(
        "SELECT body FROM relation WHERE kind='import' AND source=? ORDER BY id LIMIT 200",
        (module,),
    ):
        data = _relation(record[0])
        target = data.get("target_name", data.get("target"))
        if data.get("resolution") != "external" or not isinstance(target, str):
            continue
        package = target.split(".", 1)[0]
        if package not in systems:
            continue
        evidence = [location(site.get("reference")) for site in data.get("evidence", [])]
        if evidence and all(evidence):
            imported.add(package)
    return imported


_SYSTEMS = {
    "sqlite3": ("relational_database", "SQLite"),
    "redis": ("redis", "Redis"),
    "psycopg": ("relational_database", "PostgreSQL"),
    "psycopg2": ("relational_database", "PostgreSQL"),
    "asyncpg": ("relational_database", "PostgreSQL"),
}
_ENTRIES = {
    "sqlite3": {"sqlite3.connect"},
    "redis": {"redis.Redis", "redis.StrictRedis", "redis.from_url"},
    "psycopg": {"psycopg.connect"},
    "psycopg2": {"psycopg2.connect"},
    "asyncpg": {"asyncpg.connect", "asyncpg.create_pool"},
}


def _external(
    db: sqlite3.Connection,
    root: Path,
    module: str | None,
    function: str | None,
    claimed: list[_ExternalClaim],
    definition: _Location | None,
    location: Callable[[object], _Location | None],
) -> list[_ExternalRow]:
    rows = [
        _ExternalRow(
            system=item["system"],
            direction=item["direction"],
            label=item["system"],
            status="claim",
            evidence=[],
            reason="Author claim; service use is not verified.",
        )
        for item in claimed
    ]
    if module is None or function is None:
        return rows
    imported = _imports(db, module, _SYSTEMS, location)
    calls = [
        _relation(record[0])
        for record in db.execute(
            "SELECT body FROM relation WHERE kind='call' AND source=? ORDER BY id LIMIT 200",
            (function,),
        )
    ]
    for call in calls:
        target = call.get("target")
        if (
            isinstance(target, str)
            and db.execute("SELECT 1 FROM element WHERE id=?", (target,)).fetchone()
        ):
            continue
        expression = call.get("expression")
        if not isinstance(expression, str) or "." not in expression:
            continue
        package = expression.split(".", 1)[0]
        if package not in imported or expression not in _ENTRIES[package]:
            continue
        evidence = [location(site.get("reference")) for site in call.get("evidence", [])]
        if evidence and all(evidence):
            system, label = _SYSTEMS[package]
            resolved = call.get("resolution") == "external"
            direction: _DirectionEvidence = (
                _sqlite_direction(root, definition, calls, location)
                if label == "SQLite" and definition is not None
                else {}
            )
            row: _ExternalRow = {
                "system": system,
                "label": label,
                "status": "observed_call",
                "binding": "external" if resolved else "unknown",
                "reason": (
                    "Static call and import; runtime target is not verified."
                    if resolved
                    else "The call and import are visible, but the binding is unresolved."
                ),
                "evidence": [site for site in evidence if site is not None],
                **direction,
            }
            rows.append(row)
    return rows
