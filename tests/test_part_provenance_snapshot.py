# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Published module parts bind definitions to their own snapshot file."""

from pathlib import Path

from store_fixture import populate, publish_snapshot

from archkeel.explorer.query.dispatch import query
from archkeel.explorer.snapshot.store import SnapshotIdentity


def test_qualified_modules_keep_definition_identity_across_pages(tmp_path: Path) -> None:
    parts = [("one", "a", "a.py"), ("two", "b", "b.py")]
    for _, _, path in parts:
        (tmp_path / path).write_text("def f(): pass\n", encoding="utf-8")
    modules = [
        {
            "name": name,
            "path": path,
            "part": part,
            "fact_id": "FILE-SAME",
            "component": None,
            "language": "python",
        }
        for part, name, path in parts
    ]
    explorer = [
        {
            "part": part,
            "language": "python",
            "files": [{"id": "FILE-SAME", "module": name, "path": path}],
            "symbols": [
                {
                    "id": f"SYM-{i}",
                    "kind": "function",
                    "module": name,
                    "module_file": {"kind": "observed", "id": "FILE-SAME"},
                    "qualified_name": f"{name}.f{i}",
                    "evidence_ids": [],
                }
                for i in range(6)
            ],
        }
        for part, name, path in parts
    ]
    topology = {
        "version": 1,
        "components": [],
        "modules": modules,
        "edges": [],
        "system_parts": [{"id": part, "title": part} for part, _, _ in parts],
        "explorer": explorer,
    }
    snapshot = tmp_path / "snapshot.sqlite"
    publish_snapshot(
        snapshot,
        SnapshotIdentity("r", "c", "s"),
        lambda db: populate(db, topology, tmp_path),
        "partial",
    )
    for part, name, _ in parts:
        found = []
        cursor = ""
        while True:
            page = query(
                snapshot,
                tmp_path,
                "map",
                {
                    "parent": f'module@["{part}","{name}"]',
                    "view": "hierarchy",
                    "limit": 2,
                    "cursor": cursor,
                },
            )
            found.extend(item["id"] for item in page["items"])
            cursor = page["next_cursor"]
            if cursor is None:
                break
        assert found == [f'definition@["{part}","SYM-{i}"]' for i in range(6)]
