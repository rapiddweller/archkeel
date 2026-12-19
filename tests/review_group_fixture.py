# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Native finding rows for grouped review queries."""

import json
import sqlite3
from collections.abc import Sequence
from pathlib import Path

from studio_dataset import _new_studio_store


def grouped_snapshot(root: Path, name: str, schema: str, rows: Sequence[dict]) -> Path:
    path = root / name
    with sqlite3.connect(path) as db:
        _new_studio_store(db, schema, root, verified=True)
        db.execute("UPDATE verification_summary SET status='FAIL', exit_code=1")
        for index, row in enumerate(rows):
            body = {"status": "FAIL", **row}
            db.execute(
                "INSERT INTO violation(id,rule,finding_id,status,source_component,"
                "target_component,cause,observed_binding,body_json) VALUES (?,?,?,"
                "'FAIL',?,?,?,?,?)",
                (
                    f"{index:08d}",
                    row["rule"],
                    row["id"],
                    row.get("source_component"),
                    row.get("target_component"),
                    row.get("cause"),
                    row.get("observed_binding"),
                    json.dumps(body),
                ),
            )
    return path
