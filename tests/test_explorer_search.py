# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Exact symbol search and cursor order in Explorer."""

from pathlib import Path

import pytest

from archkeel.explorer.snapshot.store import SnapshotIdentity, publish_snapshot
from archkeel.explorer_queries import populate, query


@pytest.mark.parametrize("text", ["Store", "store"])
def test_exact_symbol_precedes_substrings_across_search_pages(tmp_path: Path, text: str) -> None:
    topology = {
        "version": 1,
        "components": [],
        "modules": [{"name": "pkg", "path": "pkg.py", "component": None}],
        "edges": [],
        "explorer": [
            {
                "language": "python",
                "symbols": [
                    {
                        "id": key,
                        "kind": "function",
                        "module": "pkg",
                        "qualified_name": f"pkg.{name}",
                        "evidence_ids": [],
                    }
                    for key, name in (("a", "makeStore"), ("b", "Store"), ("c", "StoreTest"))
                ],
            }
        ],
    }
    (tmp_path / "pkg.py").write_text("def Store(): pass\n")
    snapshot = tmp_path / "search.sqlite"
    publish_snapshot(
        snapshot,
        SnapshotIdentity("revision", "contract", "source"),
        lambda db: populate(db, topology, tmp_path),
        "UNKNOWN",
    )
    cursor = ""
    for expected in ("Store", "makeStore", "StoreTest"):
        page = query(snapshot, tmp_path, "search", {"text": text, "limit": 1, "cursor": cursor})
        [row] = page["items"]
        assert row["display_name"] == expected
        cursor = page["next_cursor"]
    assert cursor is None
