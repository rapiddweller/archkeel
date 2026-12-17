# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Summarize and store the coverage of a published Explorer snapshot."""

import json
import sqlite3
from pathlib import Path

from .filters import text_arg
from .locations import Row
from .rows import COMPLETE, row_iter, strings


def _part_coverage(part: Row) -> Row:
    files = [
        (text_arg(row, "module"), text_arg(row, "path")) for row in row_iter(part.get("files"))
    ]
    facts: dict[str, int | None] = {}
    summary: Row = {
        "part": part.get("part"),
        "language": part.get("language"),
        "facts": facts,
        "files_indexed": None if part.get("files") is None else len({path for _, path in files}),
        "entry_points": part.get("entry_points"),
    }
    for kind, module_key in (("symbols", "module"), ("calls", "source_module"), ("imports", "")):
        rows = list(row_iter(part.get(kind)))
        facts[kind] = None if part.get(kind) is None else len(rows)
        if module_key:
            modules = {name for row in rows if isinstance(name := row.get(module_key), str)}
            summary["files_with_" + kind] = (
                None
                if facts[kind] is None or part.get("files") is None
                else len({path for module, path in files if module in modules})
            )
    return summary


def store_coverage(connection: sqlite3.Connection, topology: Row, root: Path) -> None:
    """Store the coverage published by the topology."""
    fields = (COMPLETE, "truncated", "total", "gaps", "verdict", "observed_only")
    coverage = {k: topology.get(k) for k in fields}
    if isinstance(sys_ident := topology.get("system_identity"), dict):
        sid, sname = sys_ident.get("id"), sys_ident.get("name")
        if isinstance(sid, str) and isinstance(sname, str):
            connection.execute("CREATE TABLE system_identity(id TEXT NOT NULL,name TEXT NOT NULL)")
            connection.execute("INSERT INTO system_identity VALUES (?,?)", (sid, sname))
    coverage["parts"] = [_part_coverage(part) for part in row_iter(topology.get("explorer"))]
    if topology.get("code_index"):
        # Impact answers contain two sides. Reserve space for the paths on both.
        shown: list[Row] = []
        total = 0
        remaining = 2048
        for gap in row_iter(topology.get("collection_gaps")):
            total += 1
            if remaining <= 0:
                continue
            item = {key: gap.get(key) for key in ("id", "part", "kind", "reason", "evidence")}
            size = len(json.dumps(item)) + 2
            if size <= remaining:
                shown.append(item)
                remaining -= size
        if total:
            coverage["collection_gaps"] = shown
            coverage["collection_gaps_total"] = total
    if topology.get("observed_only") and any(
        not isinstance(states := row.get("states"), dict) or states.get("source_calls") != COMPLETE
        for row in row_iter(topology.get("coverage"))
    ):
        coverage["call_coverage_partial"] = True
    limitations = [
        text
        for row in row_iter(topology.get("coverage"))
        if "source_call_limitations" in row
        for text in strings(row, "source_call_limitations")
    ]
    if limitations:
        coverage["call_coverage_limitations"] = limitations
    packages = {
        text_arg(row, "target_module")
        for part in row_iter(topology.get("explorer"))
        for row in row_iter(part.get("imports"))
        if (row.get("resolution"), row.get("evidence_class")) == ("external", "FACT")
        and not row.get("inferred_receiver")
        and row.get("target_module")
    }
    coverage["external_imports"] = {"packages": sorted(packages)[:12], "total": len(packages)}
    metadata = (str(root.resolve()), json.dumps(coverage))
    connection.execute("INSERT INTO analysis VALUES (?,?)", metadata)
