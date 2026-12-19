# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Exact symbol search and cursor order in Explorer."""

from pathlib import Path

import pytest

from archkeel.explorer.query.dispatch import query
from archkeel.explorer.snapshot.store import SnapshotIdentity
from store_fixture import populate, publish_snapshot


def test_language_search_uses_published_modules_in_scope(tmp_path: Path) -> None:
    topology = {
        "version": 1,
        "system_parts": [{"id": "service", "title": "Service"}],
        "components": [
            {"id": "A", "name": "A", "parent": None, "part": "service"},
            {"id": "B", "name": "B", "parent": None},
        ],
        "modules": [
            {"name": "a", "path": "a.src", "language": "python", "component": "A"},
            {"name": "b", "path": "b.src", "language": "python", "component": "B"},
            {"name": "c", "path": "c.py", "component": "A"},
            {"name": "d", "path": "d.src", "language": "typescript", "component": "A"},
        ],
        "edges": [],
    }
    snapshot = tmp_path / "search.sqlite"
    publish_snapshot(
        snapshot,
        SnapshotIdentity("revision", "contract", "source"),
        lambda db: populate(db, topology, tmp_path),
        "UNKNOWN",
    )
    args = {"text": "Python"}
    page = query(snapshot, tmp_path, "search", args)
    assert [row["name"] for row in page["items"]] == ["a", "b"]
    cursor = query(snapshot, tmp_path, "search", dict(args, limit=1))["next_cursor"]
    for changed in (dict(args, parent="component:A"), {"text": "a"}):
        with pytest.raises(ValueError, match="cursor"):
            query(snapshot, tmp_path, "search", dict(changed, cursor=cursor))
    with pytest.raises(ValueError, match="cursor"):
        query(snapshot, tmp_path, "search", dict(args, cursor=cursor + "-unknown"))
    system = query(snapshot, tmp_path, "search", dict(args, parent="system"))
    assert system["items"] == page["items"]
    scoped = query(snapshot, tmp_path, "search", dict(args, parent="component:A"))
    assert [row["name"] for row in scoped["items"]] == ["a"]
    assert not query(snapshot, tmp_path, "search", {"text": "script"})["items"]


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
