# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Publish Rust Base snapshots; keep Python code-index publication until PR 6."""

from __future__ import annotations

import json
import os
import sqlite3
import uuid
from collections.abc import Callable, Mapping
from contextlib import ExitStack, closing
from pathlib import Path

from ...exchange.core_binary import confirm, locate_core
from ...exchange.core_binding import ProjectRoot
from ...exchange.core_frame import CoreFrame
from ...exchange.core_json import CoreError, as_object, as_text
from ...exchange.native_scan import SCAN_PROTOCOL, exchange
from ..query.dispatch import populate
from ..query.startup import ScanPhase, SnapshotSession
from ..snapshot.core_explorer_identity import fingerprint
from ..snapshot.store import (
    SnapshotIdentity,
    cache_path,
    publish_snapshot,
    repository_writer,
    snapshot_lease,
)


def _project_gaps(rows: object) -> list[str] | None:
    """Bound the shared coverage summary. The snapshot retains every diagnostic."""
    if not isinstance(rows, list):
        return None
    # Report skipped projects first, then collection failures from any producer.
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


def _rust_cache_root(root: Path) -> Path:
    default = Path.home() / ".cache"
    cache = (Path(os.environ.get("XDG_CACHE_HOME") or default) / "archkeel" / "explorer").resolve()
    if cache.is_relative_to(root):
        raise CoreError("the Explorer cache must be outside the project root")
    return cache


def _publish_rust_base(
    root: Path,
    binary: Path,
    request: dict[str, object],
    lease: ExitStack | None = None,
    startup: SnapshotSession | None = None,
) -> tuple[Path, SnapshotIdentity]:
    """Publish a slim Base SQLite store via `archkeel-core scan --store`."""
    cache = _rust_cache_root(root)
    if startup is not None:
        startup.phase = ScanPhase.SCAN
    confirm(binary)
    stdout, code = exchange(
        str(binary),
        "scan",
        json.dumps(request).encode(),
        arguments=("--store", str(cache)),
    )
    if code != 0:
        raise CoreError(f"archkeel-core scan --store failed ({code})")
    if startup is not None:
        startup.phase = ScanPhase.PUBLISH
    receipt = as_object(json.loads(stdout.decode()), "store publish receipt")
    store_path = Path(as_text(receipt["store_path"], "store_path"))
    if lease is not None:
        lease.enter_context(snapshot_lease(store_path))
    with closing(
        sqlite3.connect(store_path.resolve().as_uri() + "?mode=ro&immutable=1", uri=True)
    ) as db:
        row = db.execute(
            "SELECT built_at_head, contract_revision, decision_key, evidence_key "
            "FROM snapshot_meta WHERE complete=1"
        ).fetchone()
    if row is None:
        raise CoreError("incomplete Rust Base snapshot")
    identity = SnapshotIdentity(str(row[0] or ""), str(row[1] or row[2]), str(row[3]))
    return store_path, identity


def _publish_code_index(
    project: ProjectRoot,
    binary: Path,
    scan: Callable[[ProjectRoot], tuple[bytes, CoreFrame | Mapping[str, object]]],
    *,
    code_cache: Path,
    system: bool = False,
    lease: ExitStack | None = None,
    startup: SnapshotSession | None = None,
) -> tuple[Path, SnapshotIdentity]:
    """Keep Python code-index publication until PR 6 migrates `source/*` and `code/*`."""
    if code_cache.resolve().is_relative_to(project.path):
        raise CoreError("the code index must be outside the project root")
    snapshot, digests = fingerprint(project, binary, discovery=True, system=system)
    base = cache_path(code_cache, project.path, snapshot)
    path = base.with_name(f"{base.stem}-{uuid.uuid4().hex}.sqlite3")
    path.parent.parent.mkdir(parents=True, mode=0o700, exist_ok=True)
    if lease is not None:
        lease.enter_context(snapshot_lease(path))
    with repository_writer(path):
        if startup is not None:
            startup.phase = ScanPhase.SCAN
        frame = scan(project)[1]
        if startup is not None:
            startup.phase = ScanPhase.PUBLISH
        if not isinstance(frame, Mapping):
            raise CoreError("the core did not give a Discovery frame")
        document = dict(frame)
        topology: dict[str, object] = {
            "version": 1,
            "components": [],
            "modules": [],
            "edges": [],
            "explorer": document["explorer"],
            "locations": document["locations"],
            "connectors": document.get("connectors", []),
            "coverage": document.get("coverage"),
            "collection_gaps": document.get("collection_gaps"),
            "gaps": _project_gaps(document.get("collection_gaps")),
            "observed_only": True,
            "code_index": True,
            "verdict": None,
        }
        publish_snapshot(
            path,
            snapshot,
            lambda conn: populate(conn, topology, project.path, file_digests=digests),
            "UNKNOWN",
            system_edges=None,
            config=project.config,
            discovery=True,
            system=system,
        )
    return path, snapshot


def prepare_snapshot(
    project: ProjectRoot,
    binary: Path,
    scan: Callable[[ProjectRoot], tuple[bytes, CoreFrame | Mapping[str, object]]],
    *,
    observed: bool,
    code_cache: Path | None = None,
    system: bool = False,
    lease: ExitStack | None = None,
    startup: SnapshotSession | None = None,
) -> tuple[Path, SnapshotIdentity]:
    """Prepare a snapshot and return its path and identity."""
    if code_cache is not None:
        return _publish_code_index(
            project,
            binary,
            scan,
            code_cache=code_cache,
            system=system,
            lease=lease,
            startup=startup,
        )
    request: dict[str, object] = {
        "protocol": SCAN_PROTOCOL,
        "mode": "discovery" if observed else "verification",
        "root": str(project.path),
        "config": project.config,
        "discover_root": project.discover,
        "explorer": True,
        "topology": True,
        "code_index": False,
    }
    if system:
        request["system"] = True
    if observed and not (project.path / project.config).exists():
        request["config_optional"] = True
    return _publish_rust_base(project.path, binary, request, lease=lease, startup=startup)


def prepare_target(
    root: Path, lease: ExitStack, binary: Path | None = None
) -> tuple[Path, SnapshotIdentity]:
    """Read declared intent and publish a Rust Base Target snapshot without collecting source."""
    binary = binary or locate_core()
    request: dict[str, object] = {
        "protocol": SCAN_PROTOCOL,
        "mode": "contract_v2",
        "root": str(root.resolve()),
        "config": "archkeel.toml",
    }
    return _publish_rust_base(root.resolve(), binary, request, lease=lease)
