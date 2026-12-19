# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Test-local legacy Python SQLite publisher for temporary PR 3/4 parity tests."""

from __future__ import annotations

import json
import sqlite3
from pathlib import Path
from typing import Any

from archkeel.exchange.core_binding import ProjectRoot
from archkeel.exchange.core_frame import CoreFrame
from archkeel.exchange.core_json import as_object
from archkeel.explorer.publish.target import enrich_topology_from_contract
from archkeel.explorer.publish.verdict import _verdict_rows
from archkeel.explorer.query.dispatch import populate, system_map_edges
from archkeel.explorer.snapshot.store import SnapshotIdentity, publish_snapshot

Row = dict[str, Any]


def project_gaps(rows: object) -> list[str] | None:
    """Bound the shared coverage summary for test-local legacy Discovery stores."""
    if not isinstance(rows, list):
        return None
    reasons = [
        gap["reason"]
        for kind in ("project_gap", "collection_gap")
        for gap in rows
        if isinstance(gap, dict) and gap.get("kind") == kind and isinstance(gap.get("reason"), str)
    ]
    shown = [reason[:300] for reason in reasons[:5]]
    if len(reasons) > 5:
        shown.append(f"{len(reasons) - 5} more project or collection gaps")
    return shown or None


def publish_legacy(
    path: Path,
    project: ProjectRoot,
    binary: Path,
    snapshot: SnapshotIdentity,
    digests: dict[str, str],
    frame_obj: CoreFrame | dict[str, object],
    *,
    observed: bool,
    code_index: bool,
    system: bool,
) -> None:
    """Build a legacy Python SQLite store inside temporary parity tests."""
    if observed:
        document = dict(as_object(frame_obj, "discovery frame"))
        topology: Row = {
            "version": 1,
            "components": [],
            "modules": [],
            "edges": [],
            "explorer": document["explorer"],
            "locations": document["locations"],
            "connectors": document.get("connectors", []),
            "coverage": document.get("coverage"),
            "collection_gaps": document.get("collection_gaps"),
            "gaps": project_gaps(document.get("collection_gaps")),
            "observed_only": True,
            "code_index": code_index,
            "verdict": None,
        }

        def build_disc(conn: sqlite3.Connection) -> None:
            populate(conn, topology, project.path, file_digests=digests)
            if not code_index:
                conn.execute("CREATE TABLE frame(document TEXT NOT NULL)")
                conn.execute("INSERT INTO frame VALUES (?)", (json.dumps(document),))

        publish_snapshot(
            path,
            snapshot,
            build_disc,
            "UNKNOWN",
            system_edges=None if code_index else system_map_edges,
            config=project.config,
            discovery=True,
            system=system,
        )
        return

    assert isinstance(frame_obj, CoreFrame) and frame_obj.topology is not None
    document = dict(frame_obj.document)
    topology = dict(as_object(document["topology"], "frame.topology"))
    topology["explorer"] = document.get("explorer", [])
    topology["locations"] = document.get("locations", {})
    topology["connectors"] = document.get("connectors", [])
    topology["file_sizes"] = document.get("file_sizes")
    topology["coverage"] = document.get("coverage")
    topology["contract_revision"] = document.get("contract_revision")
    if "system" in document:
        sys_info = as_object(document["system"], "frame.system")
        parts = sys_info["parts"]
        part_ids = {p["id"] for p in parts} if isinstance(parts, list) else set()
        topology["system_parts"] = parts
        topology["interfaces"] = [
            row
            for row in (sys_info.get("interfaces") or [])
            if isinstance(row, dict)
            and row.get("source") in part_ids
            and row.get("target") in part_ids
        ]
    enrich_topology_from_contract(topology, project.path, binary)
    collect = as_object(as_object(document["self_test"], "self_test")["collect"], "collect")
    contract_files = as_object(collect["contract_files"], "contract_files")
    assessed = (
        {m.path for m in frame_obj.topology.modules}
        | set(contract_files)
        | {Path(project.config).as_posix()}
    )
    rows = _verdict_rows(frame_obj, document, digests, assessed)

    def build_verif(conn: sqlite3.Connection) -> None:
        display = topology | {"verdict": frame_obj.status.value, "observed_only": False}
        populate(conn, display, project.path, rows, file_digests=digests)
        conn.execute("CREATE TABLE frame(document TEXT NOT NULL)")
        conn.execute("INSERT INTO frame VALUES (?)", (json.dumps(document),))

    coverage = (
        "complete"
        if frame_obj.topology.complete and not frame_obj.topology.truncated
        else "UNKNOWN"
    )
    publish_snapshot(
        path,
        snapshot,
        build_verif,
        coverage,
        system_edges=system_map_edges,
        config=project.config,
        discovery=False,
        system=system,
    )
