# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Explorer does not infer a SQL direction from a call expression."""

import json
import sqlite3

from archkeel.explorer_story_external import _external


def test_unresolved_sqlite_call_has_no_direction(tmp_path) -> None:
    site = {"path": "store.py", "line": 2, "reference": "site"}
    with sqlite3.connect(":memory:") as db:
        db.execute("CREATE TABLE relation(id TEXT, source TEXT, target TEXT, kind TEXT, body TEXT)")
        db.execute("CREATE TABLE element(id TEXT)")
        for id, source, kind, body in (
            ("i", "module", "import", {"target": "sqlite3", "resolution": "external"}),
            (
                "c",
                "function",
                "call",
                {"expression": "sqlite3.connect", "resolution": "unresolved"},
            ),
        ):
            body["evidence"] = [{"reference": "site"}]
            db.execute(
                "INSERT INTO relation VALUES (?,?,?,?,?)",
                (id, source, None, kind, json.dumps(body)),
            )
        rows = _external(db, tmp_path, "module", "function", [], None, lambda _: site)
    assert len(rows) == 1
    assert rows[0]["binding"] == "unknown"
    assert "direction" not in rows[0]
