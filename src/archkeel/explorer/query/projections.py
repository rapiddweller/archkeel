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

from ..records.locations import Row
from ..review.engineering import EngineeringPages
from ..verification.projection import VerificationProjection, read_target_holds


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


def _load_slim_verification_projection(db: sqlite3.Connection) -> VerificationProjection:
    """Reconstruct `VerificationProjection` from typed Rust Base tables."""
    summary_row = db.execute(
        "SELECT kind, mode, status, scope, scope_holds, declared_rules_count, "
        "builtin_checks_count, evaluated_rules_count, findings_count, gaps_count, "
        "count_pass, count_fail, count_unknown, count_conditional_pass, "
        "observed_only, missing_packages_json "
        "FROM verification_summary LIMIT 1"
    ).fetchone()
    meta_row = db.execute(
        "SELECT contract_revision, built_at_head FROM snapshot_meta WHERE complete=1"
    ).fetchone()
    stated = {
        rule: text for rule, text in db.execute("SELECT rule, text FROM rationale ORDER BY rule")
    } or None
    holds = read_target_holds(db)
    if summary_row is None:
        return VerificationProjection(None, stated, holds)
    (
        kind,
        mode,
        status,
        scope,
        scope_holds,
        decl_cnt,
        builtin_cnt,
        eval_cnt,
        findings_cnt,
        gaps_cnt,
        c_pass,
        c_fail,
        c_unk,
        c_cp,
        _obs_only,
        missing_pkgs_json,
    ) = summary_row
    rules = [
        {"id": rid, **json.loads(raw)}
        for rid, raw in db.execute("SELECT id, body_json FROM rule_verdict ORDER BY id")
    ]
    findings = [
        json.loads(raw) for (raw,) in db.execute("SELECT body_json FROM violation ORDER BY id")
    ]
    gaps = []
    for gid, raw in db.execute(
        "SELECT id, body_json FROM gap WHERE kind!='rule_unknown' ORDER BY id"
    ):
        body: Row = json.loads(raw)
        # Rust stores Core's gap id under fact_id while gap.id is the row sequence.
        fact_id = body.get("fact_id")
        gap_id = fact_id if isinstance(fact_id, str) and fact_id else gid
        gaps.append({"id": gap_id, **body})
    _link_diagnostics(gaps)
    access_items = [
        json.loads(raw)
        for (raw,) in db.execute("SELECT evidence_json FROM access_conformance ORDER BY id")
    ]
    windows = [
        {"open": not approved, **json.loads(raw), "rule": rule, "id": wid}
        for rule, wid, approved, raw in db.execute(
            "SELECT rule, id, approved, body_json FROM verification_window ORDER BY rule, id"
        )
    ]
    premises = [
        json.loads(raw)
        for (raw,) in db.execute("SELECT body_json FROM rule_premise ORDER BY rule, seq")
    ]
    published: Row = {
        "kind": kind,
        "mode": mode,
        "status": status,
        "scope": scope,
        "scope_holds": None if scope_holds is None else bool(scope_holds),
        "declared_rules_count": decl_cnt,
        "builtin_checks_count": builtin_cnt,
        "evaluated_rules_count": eval_cnt,
        "findings_count": findings_cnt,
        "gaps_count": gaps_cnt,
        "counts": {
            "PASS": c_pass,
            "FAIL": c_fail,
            "UNKNOWN": c_unk,
            "CONDITIONAL_PASS": c_cp,
        },
        "revision": {
            "contract_revision": meta_row[0] if meta_row else None,
            "git_head": meta_row[1] if meta_row else None,
        },
        "rules": rules,
        "findings": findings,
        "gaps": gaps,
        "windows": windows,
        "premises": premises,
        "access_conformance": {"items": access_items} if access_items else None,
    }
    if missing_pkgs_json:
        published["missing_packages"] = json.loads(missing_pkgs_json)
    return VerificationProjection(published, stated, holds)


def _load_verification_projection(db: sqlite3.Connection) -> VerificationProjection:
    """Read the authoritative `verification` and `rule_rationales` sections of the stored frame."""
    if db.execute(
        "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='snapshot_meta'"
    ).fetchone():
        return _load_slim_verification_projection(db)
    row = db.execute("SELECT document FROM frame").fetchone()
    document = json.loads(row[0]) if row is not None else {}
    if not isinstance(document, dict):
        return VerificationProjection(None, None, None)
    published = document.get("verification")
    if isinstance(published, dict):
        _link_diagnostics(published.get("gaps"))
    stated = document.get("rule_rationales")
    return VerificationProjection(
        published if isinstance(published, dict) else None,
        stated if isinstance(stated, dict) else None,
        read_target_holds(document),
    )


@dataclass(slots=True)
class SnapshotProjections:
    """Keep the large verification document cold until a consumer asks for it."""

    engineering: EngineeringPages = field(default_factory=EngineeringPages)
    _identity: Row | None = None
    _verification: VerificationProjection | None = None
    _lock: Lock = field(default_factory=Lock)

    def identity(self, load: Callable[[], Row]) -> Row:
        """Keep only the small identity projection, never the source frame."""
        with self._lock:
            if self._identity is None:
                self._identity = load()
            return deepcopy(self._identity)

    def verification(self, db: sqlite3.Connection) -> VerificationProjection:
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
