# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Keep bounded, lazy projections for immutable Explorer snapshots within one session."""

from __future__ import annotations

import json
import sqlite3
from collections import OrderedDict, defaultdict
from collections.abc import Callable
from copy import deepcopy
from dataclasses import dataclass, field
from pathlib import Path
from threading import Lock

from .cli.core_topology import TargetHolds
from .explorer_engineering import EngineeringPages
from .explorer_source import Row
from .explorer_verification_projection import read_target_holds

_Projection = tuple[Row | None, Row | None, TargetHolds | None]


def _link_diagnostics(gaps: object) -> None:
    """Link matching collector messages across pages without interpreting the text."""
    if not isinstance(gaps, list):
        return
    groups: dict[tuple[str, str, str], list[Row]] = defaultdict(list)
    for gap in gaps:
        if not isinstance(gap, dict) or not isinstance(gap.get("id"), str):
            continue
        detail = gap.get("detail")
        if not isinstance(detail, str) or not detail:
            continue
        source, kind = gap.get("source"), gap.get("kind")
        if isinstance(source, str) and isinstance(kind, str):
            groups[source, kind, detail].append(gap)
    for members in groups.values():
        if len(members) > 1:
            for gap in members:
                gap["diagnostic_group"] = members[0]["id"]
                gap["diagnostic_total"] = len(members)


def _load_verification_projection(db: sqlite3.Connection) -> _Projection:
    """Read the authoritative `verification` and `rule_rationales` sections of the stored frame."""
    row = db.execute("SELECT document FROM frame").fetchone()
    document = json.loads(row[0]) if row is not None else {}
    if not isinstance(document, dict):
        return None, None, None
    published = document.get("verification")
    if isinstance(published, dict):
        _link_diagnostics(published.get("gaps"))
    stated = document.get("rule_rationales")
    return (
        published if isinstance(published, dict) else None,
        stated if isinstance(stated, dict) else None,
        read_target_holds(document),
    )


@dataclass(slots=True)
class SnapshotProjections:
    """Keep the large verification document cold until a consumer asks for it."""

    engineering: EngineeringPages = field(default_factory=EngineeringPages)
    _identity: Row | None = None
    _verification: _Projection | None = None
    _lock: Lock = field(default_factory=Lock)

    def identity(self, load: Callable[[], Row]) -> Row:
        """Keep only the small identity projection, never the source frame."""
        with self._lock:
            if self._identity is None:
                self._identity = load()
            return deepcopy(self._identity)

    def verification(self, db: sqlite3.Connection) -> _Projection:
        """Read the stored verification once for this generation."""
        with self._lock:
            if self._verification is None:
                self._verification = _load_verification_projection(db)
            return self._verification


@dataclass(frozen=True, slots=True)
class ProjectionCache:
    """Reuse work across requests for one repository. A replaced file gets a new entry."""

    max_entries: int = 4
    _entries: OrderedDict[tuple[Path, int, int, int, int], SnapshotProjections] = field(
        default_factory=OrderedDict
    )
    _lock: Lock = field(default_factory=Lock)

    def for_snapshot(self, path: Path) -> SnapshotProjections:
        """Select the immutable file generation and evict the least recently used entry."""
        resolved = path.resolve()
        stat = resolved.stat()
        key = (resolved, stat.st_dev, stat.st_ino, stat.st_mtime_ns, stat.st_size)
        with self._lock:
            entry = self._entries.get(key)
            if entry is None:
                entry = self._entries[key] = SnapshotProjections()
                if len(self._entries) > self.max_entries:
                    self._entries.popitem(last=False)
            else:
                self._entries.move_to_end(key)
            return entry
