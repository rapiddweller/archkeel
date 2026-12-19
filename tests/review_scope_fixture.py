# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Native rows for the relationship review scope counterexamples."""

import json
import sqlite3
from pathlib import Path

from studio_dataset import _new_studio_store


def scope_snapshot(
    root: Path, schema: str, name: str, *, call: bool = False, reason: str = ""
) -> Path:
    path = root / name
    components = ("consumer", "provider") if call else ("consumer", "provider", "leaf")
    modules = [("app.c", "consumer"), ("app.provider.api" if call else "app.p", "provider")]
    if not call:
        modules.append(("app.l", "leaf"))
    with sqlite3.connect(path) as db:
        _new_studio_store(db, schema, root, verified=False)
        for component in components:
            body = {"language": "python", "languages": ["python"], "language_unknown": False}
            db.execute(
                "INSERT INTO element(id,name,kind,parent,language,body) VALUES (?,?,"
                "'component','system','python',?)",
                (f"component:{component}", component, json.dumps(body)),
            )
        for module, owner in modules:
            file = module.removeprefix("app.").split(".")[0] + ".py"
            body = {
                "path": file,
                "component": f"component:{owner}",
                "ownership": "owned",
                "language": "python",
            }
            db.execute(
                "INSERT INTO element(id,name,kind,parent,language,path,ownership,"
                "body) VALUES (?,?,'module',?,'python',?,'owned',?)",
                (f"module:{module}", module, f"component:{owner}", file, json.dumps(body)),
            )
        if call:
            for id, title, kind, parent in (
                ("Item", "app.provider.api.Item", "class", "module:app.provider.api"),
                ("secret", "app.provider.api.Item.secret", "attribute", "definition:Item"),
            ):
                db.execute(
                    "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,?,?, '{}')",
                    (f"definition:{id}", title, kind, parent),
                )
            body = {
                "source_module": "app.c",
                "target_owner": "definition:Item",
                "target_name": "app.provider.api.Item.secret",
                "resolution": "resolved",
            }
            if reason:
                body["reason"] = reason
            db.execute(
                "INSERT INTO relation(id,source,target,kind,resolution,target_name,"
                "body) VALUES ('c1','module:app.c','definition:secret','call','resolved',?,?)",
                (body["target_name"], json.dumps(body)),
            )
        else:
            for i, (source, target) in enumerate((("app.c", "app.p"), ("app.p", "app.l")), 1):
                db.execute(
                    "INSERT INTO relation(id,source,target,kind,resolution,edge_id,"
                    "source_name,target_name,body) VALUES (?,?,?,'import','local',?,?,?,?)",
                    (
                        f"relation:module_import:e{i}",
                        f"module:{source}",
                        f"module:{target}",
                        f"e{i}",
                        source,
                        target,
                        json.dumps({"resolution": "local", "edge_id": f"e{i}"}),
                    ),
                )
    return path
