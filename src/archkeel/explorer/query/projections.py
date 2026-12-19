# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Keep bounded, lazy projections for immutable format-26 Base snapshots within one session."""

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
from ..verification.projection import (
    VerificationProjection,
    read_access_rows,
    read_gaps,
    read_target_holds,
)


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


def read_coverage(db: sqlite3.Connection) -> Row | None:
    """Build the snapshot `coverage` summary directly from format-26 Base tables."""
    meta = db.execute("SELECT artifact_kind FROM snapshot_meta WHERE complete=1").fetchone()
    if meta is not None and meta[0] == "target":
        return None
    is_discovery = meta is not None and meta[0] == "discovery"
    summary = db.execute(
        "SELECT complete, truncated, total, status, observed_only FROM verification_summary LIMIT 1"
    ).fetchone()
    parts = db.execute(
        "SELECT json_object("
        "'part', nullif(part, ''), "
        "'language', language, "
        "'facts', json_object('calls', calls_count, 'imports', imports_count, "
        "'symbols', symbols_count), "
        "'files_indexed', files_indexed, "
        "'files_with_calls', files_with_calls, "
        "'files_with_symbols', files_with_symbols, "
        "'entry_points', CASE WHEN entry_points_json IS NOT NULL "
        "THEN json(entry_points_json) END), "
        "state_source_calls, source_call_limitations_json "
        "FROM coverage_part ORDER BY part"
    ).fetchall()
    gap_rows = db.execute("SELECT kind, reason FROM collection_gap ORDER BY seq").fetchall()
    ext_pkgs = [
        str(r[0])
        for r in db.execute(
            "SELECT DISTINCT target_name FROM relation "
            "WHERE kind='import_site' AND resolution='external' "
            "AND json_extract(body, '$.evidence_class')='FACT' "
            "AND coalesce(json_extract(body, '$.inferred_receiver'), 0)=0 "
            "AND target_name IS NOT NULL "
            "ORDER BY 1"
        )
    ]
    states_list: list[Row] = []
    source_call_lims: list[object] = []
    call_partial = False
    for raw_entry, st_calls, lims_json in parts:
        if st_calls != "complete":
            call_partial = True
        if lims_json:
            parsed_lims = json.loads(lims_json)
            if isinstance(parsed_lims, list):
                source_call_lims.extend(parsed_lims)
        entry: Row = json.loads(raw_entry)
        states_list.append(entry)
    observed_only = is_discovery if summary is None else bool(summary[4])
    gaps: list[str] | None = None
    if gap_rows:
        if is_discovery:
            project_reasons = [str(r)[:300] for k, r in gap_rows if k == "project_gap" and r]
            if project_reasons:
                gaps = project_reasons[:5] + (
                    [f"... and {len(project_reasons) - 5} more"]
                    if len(project_reasons) > 5
                    else []
                )
        else:
            gaps = [f"incomplete scope: the collector reports {len(gap_rows)} coverage gaps"]
    coverage: Row = {
        "complete": (bool(summary[0]) if summary[0] is not None else None) if summary else None,
        "truncated": (bool(summary[1]) if summary[1] is not None else None) if summary else None,
        "total": (int(summary[2]) if summary[2] is not None else None) if summary else None,
        "gaps": gaps,
        "verdict": str(summary[3]) if summary and summary[3] is not None else None,
        "observed_only": observed_only,
        "parts": states_list,
        "external_imports": {"packages": ext_pkgs[:12], "total": len(ext_pkgs)},
    }
    if observed_only and call_partial:
        coverage["call_coverage_partial"] = True
    if source_call_lims:
        coverage["call_coverage_limitations"] = source_call_lims
    return coverage


def _load_verification_projection(db: sqlite3.Connection) -> VerificationProjection:
    """Read authoritative verification sections directly from format-26 Base tables."""
    summary = db.execute(
        "SELECT kind, mode, status, scope, premise, declared_rules_count, builtin_checks_count, "
        "evaluated_rules_count, findings_count, gaps_count, count_pass, count_fail, "
        "count_unknown, count_conditional_pass, missing_packages_json "
        "FROM verification_summary LIMIT 1"
    ).fetchone()
    if summary is None:
        return VerificationProjection(None, None, None)
    (
        kind,
        mode,
        status,
        scope,
        premise,
        declared_rules,
        builtin_checks,
        evaluated_rules,
        findings_count,
        gaps_count,
        c_pass,
        c_fail,
        c_unknown,
        c_cp,
        missing_pkgs_json,
    ) = summary
    meta = db.execute(
        "SELECT contract_revision, built_at_head, contract_digest "
        "FROM snapshot_meta WHERE complete=1"
    ).fetchone()
    revision: Row = {}
    if meta is not None:
        if meta[0] is not None:
            revision["contract_revision"] = str(meta[0])
        if meta[1] is not None:
            revision["git_head"] = str(meta[1])
        if meta[2] is not None:
            revision["contract_digest"] = str(meta[2])
    rules, findings, windows = (
        [json.loads(body_json) for (body_json,) in db.execute(sql)]
        for sql in (
            "SELECT body_json FROM rule_verdict ORDER BY id",
            "SELECT body_json FROM violation ORDER BY id",
            "SELECT body_json FROM verification_window ORDER BY rule, id",
        )
    )
    gaps = read_gaps(db)
    _link_diagnostics(gaps)
    access_items = read_access_rows(db)
    cov_rows = read_coverage(db)
    published: Row = {
        "kind": str(kind),
        "mode": str(mode),
        "status": str(status),
        "scope": scope,
        "assumption": premise,
        "revision": revision,
        "counts": {
            "PASS": int(c_pass or 0),
            "FAIL": int(c_fail or 0),
            "UNKNOWN": int(c_unknown or 0),
            "CONDITIONAL_PASS": int(c_cp or 0),
        },
        "rules": rules,
        "findings": findings,
        "findings_count": int(findings_count or 0),
        "gaps": gaps,
        "gaps_count": int(gaps_count or 0),
        "windows": windows,
        "access_conformance": {"items": access_items} if access_items else {"items": []},
        "coverage": cov_rows.get("parts") if isinstance(cov_rows, dict) else None,
    }
    if declared_rules is not None:
        published["declared_rules_count"] = int(declared_rules)
    if builtin_checks is not None:
        published["builtin_checks_count"] = int(builtin_checks)
    if evaluated_rules is not None:
        published["evaluated_rules_count"] = int(evaluated_rules)
    if missing_pkgs_json:
        published["missing_packages"] = json.loads(missing_pkgs_json)
    stated: Row = {
        str(rule): str(text) for rule, text in db.execute("SELECT rule, text FROM rationale")
    }
    return VerificationProjection(published, stated or None, read_target_holds(db))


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
