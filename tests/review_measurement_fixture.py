# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Native measured rows for discovery review tests."""

import json
import sqlite3
from pathlib import Path

from studio_dataset import _new_studio_store


def measured_snapshot(
    root: Path,
    schema: str,
    *,
    measured: bool,
    path: str = "reader.py",
    owned: bool = True,
    name: str = "snapshot.sqlite",
) -> Path:
    snapshot = root / name
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, schema, root, verified=False)
        parent = "component:io" if owned else "system"
        if owned:
            body = (
                {"declared_interfaces": {"count": 0, "level": "normal", "lower_bound": False}}
                if measured
                else {}
            )
            db.execute(
                "INSERT INTO element(id,name,kind,parent,body) VALUES ('component:io',"
                "'io','component','system',?)",
                (json.dumps(body),),
            )
        metrics = (
            {"import_targets": {"count": 30, "level": "critical", "lower_bound": True}}
            if measured
            else {}
        )
        db.execute(
            "INSERT INTO element(id,name,kind,parent,path,body) VALUES ('module:reader',"
            "'reader','module',?,?,?)",
            (parent, path, json.dumps(metrics)),
        )
    return snapshot
