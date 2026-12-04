# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A declared architecture has no verification result."""

import sqlite3
from pathlib import Path

from archkeel.explorer_queries import ContractRevision, populate, query
from archkeel.explorer_store import SnapshotIdentity, open_snapshot, publish_snapshot


def test_target_queries_keep_declarations_without_verification(tmp_path: Path) -> None:
    path = tmp_path / "target.sqlite"
    revision = ContractRevision("digest", {".archkeel.json": "file-digest"})
    topology = {
        "version": 1,
        "components": [{"id": "shop", "name": "Shop", "parent": None, "planned": True}],
        "modules": [],
        "edges": [],
    }

    def build(db: sqlite3.Connection) -> None:
        populate(db, topology, tmp_path, contract_revision=revision)

    publish_snapshot(
        path, SnapshotIdentity("rev", "cache-policy", "source"), build, "not collected"
    )
    overview = query(path, tmp_path, "overview", {})
    assert overview["artifact"] == {"kind": "target", "contract_revision": "digest"}
    assert overview["items"][0]["planned"] is True
    assert overview["coverage"] is None
    with open_snapshot(path) as db:
        tables = {row[0] for row in db.execute("SELECT name FROM sqlite_schema WHERE type='table'")}
        assert not tables.intersection({"verdict", "violation", "gap", "frame"})
        assert db.execute("SELECT digest,files FROM contract_revision").fetchone()[0] == "digest"
    for operation in ("verdict", "verify", "findings", "unknowns", "windows", "rules"):
        assert query(path, tmp_path, operation, {}) == {
            "snapshot": path.stem,
            "status": "not_available",
            "reason": "no verification",
        }
