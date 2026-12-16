# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Do not restore an unqualified location for a system origin."""

import json
import sqlite3
from pathlib import Path

from archkeel.explorer.query.dispatch import populate


def test_system_origin_without_part_stays_incomplete() -> None:
    topology = {
        "version": 1,
        "components": [],
        "modules": [],
        "system_parts": [{"id": "one", "title": "One"}, {"id": "two", "title": "Two"}],
        "locations": {"E": {"path": "src/archkeel/__init__.py", "line": 1}},
        "edges": [
            {
                "id": "edge",
                "source": "a",
                "target": "b",
                "resolution": "resolved",
                "evidence": [],
                "evidence_total": 1,
                "origin_facts": [{"id": "I", "evidence_ids": ["E"]}],
                "origin_facts_complete": False,
            }
        ],
    }
    db = sqlite3.connect(":memory:")
    populate(db, topology, Path.cwd())
    row = json.loads(db.execute("SELECT body FROM relation").fetchone()[0])
    assert row["evidence"] == []
    assert row["evidence_total"] == 1
    assert row["origin_evidence_incomplete"] is True


def test_legacy_unqualified_origin_remains_readable() -> None:
    topology = {
        "version": 1,
        "components": [],
        "modules": [],
        "system_parts": [],
        "locations": {"E": {"path": "src/archkeel/__init__.py", "line": 1}},
        "edges": [
            {
                "id": "edge",
                "source": "a",
                "target": "b",
                "resolution": "resolved",
                "evidence": [],
                "evidence_total": 1,
                "origin_facts": [{"id": "I", "evidence_ids": ["E"]}],
                "origin_facts_complete": True,
            }
        ],
    }
    db = sqlite3.connect(":memory:")
    populate(db, topology, Path.cwd())
    row = json.loads(db.execute("SELECT body FROM relation").fetchone()[0])
    assert [item["evidence_id"] for item in row["evidence"]] == ["E"]
    assert not row.get("origin_evidence_incomplete", False)
