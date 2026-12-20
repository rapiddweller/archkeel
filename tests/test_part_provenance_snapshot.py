# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Published module parts bind definitions to their own snapshot file."""

import json
import sqlite3
from pathlib import Path

from archkeel.exchange.store_schema import CURRENT_STORE_FORMAT
from archkeel.explorer.query.dispatch import query


def test_qualified_modules_keep_definition_identity_across_pages(
    tmp_path: Path, native_schema: str
) -> None:
    parts = [("one", "a", "a.py"), ("two", "b", "b.py")]
    for _, _, path in parts:
        (tmp_path / path).write_text("def f(): pass\n", encoding="utf-8")
    snapshot = tmp_path / "snapshot.sqlite"
    with sqlite3.connect(snapshot) as db:
        db.executescript(native_schema)
        db.execute(f"PRAGMA user_version={CURRENT_STORE_FORMAT}")
        db.execute(
            "INSERT INTO snapshot_meta(format_version,layer,artifact_kind,evidence_key,"
            "decision_key,root,complete) "
            "VALUES (?,'base','discovery','source','policy',?,1)",
            (CURRENT_STORE_FORMAT, str(tmp_path)),
        )
        for part, name, path in parts:
            module = f'module@["{part}","{name}"]'
            db.execute(
                "INSERT INTO element(id,name,kind,parent,part,language,path,fact_id,body) "
                "VALUES (?,?,'module','system',?,'python',?,'FILE-SAME',?)",
                (
                    module,
                    name,
                    part,
                    path,
                    json.dumps({"part": part, "path": path, "fact_id": "FILE-SAME"}),
                ),
            )
            for i in range(6):
                body = {
                    "part": part,
                    "module": name,
                    "fact_id": f"SYM-{i}",
                    "module_file": {"kind": "observed", "id": "FILE-SAME"},
                }
                db.execute(
                    "INSERT INTO element(id,name,kind,parent,part,language,fact_id,body) "
                    "VALUES (?,?,'function',?,?,'python',?,?)",
                    (
                        f'definition@["{part}","SYM-{i}"]',
                        f"{name}.f{i}",
                        module,
                        part,
                        f"SYM-{i}",
                        json.dumps(body),
                    ),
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
