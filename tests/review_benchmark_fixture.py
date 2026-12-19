# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Native workload for the bounded relationship review test."""

import json
import sqlite3
from pathlib import Path

from studio_dataset import _new_studio_store


def benchmark_snapshot(root: Path, schema: str) -> Path:
    path = root / "bench.sqlite3"
    with sqlite3.connect(path) as db:
        _new_studio_store(db, schema, root, verified=True)
        large = {
            "published": {"findings": [{"id": f"F-{i}", "text": "x" * 200} for i in range(5000)]}
        }
        db.execute(
            "UPDATE verification_summary SET status='FAIL',exit_code=1,"
            "findings_count=3001,verdict_view_json=?",
            (json.dumps(large),),
        )
        for suffix in ("a", "b"):
            component = f"comp_{suffix}"
            db.execute(
                "INSERT INTO element(id,name,kind,parent,language,body) VALUES (?,?,"
                "'component','system','python','{}')",
                (f"component:{component}", component),
            )
            db.execute(
                "INSERT INTO element(id,name,kind,parent,language,path,ownership,"
                "body) VALUES (?,?,'module',?,'python',?,'owned',?)",
                (
                    f"module:app.{suffix}",
                    f"app.{suffix}",
                    f"component:{component}",
                    f"src/{suffix}.py",
                    json.dumps(
                        {
                            "path": f"src/{suffix}.py",
                            "component": f"component:{component}",
                            "ownership": "owned",
                            "language": "python",
                        }
                    ),
                ),
            )
        grant = {
            "rationale": "Ok.",
            "through": ["app.b:ok"],
            "granted_operations": ["api.ok"],
            "resolution": "declared",
        }
        db.execute(
            "INSERT INTO relation(id,source,target,kind,resolution,"
            "body) VALUES ('grant','component:comp_a','component:comp_b','requires','declared',?)",
            (json.dumps(grant),),
        )
        for i in range(1501):
            source, target, symbol = (
                ("app.a", "app.b", "ok") if i == 0 else ("app.other", "app.else", "x")
            )
            fact = "IMP-target" if i == 0 else f"IMP-n-{i - 1}"
            body = {
                "source_module": source,
                "target_module": target,
                "symbol": symbol,
                "resolution": "local",
                "fact_id": fact,
            }
            db.execute(
                "INSERT INTO relation(id,source,target,kind,resolution,fact_id,"
                "source_name,target_name,body) VALUES (?,?,?,'import_site','local',?,?,?,?)",
                (
                    f"relation:import_site:{fact}",
                    f"module:{source}",
                    f"module:{target}",
                    fact,
                    source,
                    target,
                    json.dumps(body),
                ),
            )
        for i in range(3001):
            source, target, cause = (
                ("comp_a", "comp_b", "missing port") if i == 0 else ("cx", "cy", "other")
            )
            finding = "VIO-scoped" if i == 0 else f"VIO-{i - 1}"
            body = {
                "id": finding,
                "rule": "REQUIRES",
                "status": "FAIL",
                "source_component": source,
                "target_component": target,
                "cause": cause,
                "subject": f"{source} -> {target}",
                "components": [source, target],
            }
            db.execute(
                "INSERT INTO violation(id,rule,finding_id,status,source_component,"
                "target_component,cause,body_json) VALUES (?,'REQUIRES',?,'FAIL',?,?,?,?)",
                (f"{i:08d}", finding, source, target, cause, json.dumps(body)),
            )
    return path
