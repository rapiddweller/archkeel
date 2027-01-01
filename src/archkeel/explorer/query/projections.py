# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Keep bounded, lazy projections for immutable Base snapshots within one session."""

from __future__ import annotations

import json
import sqlite3
from collections import OrderedDict, defaultdict
from collections.abc import Callable, Mapping
from copy import deepcopy
from dataclasses import dataclass, field
from pathlib import Path
from threading import Lock

from ..records.locations import Row
from ..review.engineering import EngineeringPages
from ..verification.projection import (
    VerificationProjection,
    read_gaps,
)


def attach_target_scene(db: sqlite3.Connection, scene: dict[str, object]) -> None:
    """Attach declared UML and holds to a Target map response."""
    uml_row = db.execute("SELECT body_json FROM declared_uml LIMIT 1").fetchone()
    if uml_row is not None and uml_row[0]:
        uml = json.loads(uml_row[0])
        if uml is not None:
            scene["declared_uml"] = uml
    holds = [
        json.loads(body)
        for (body,) in db.execute("SELECT body_json FROM declared_hold ORDER BY seq")
        if body
    ]
    if holds:
        scene["declared_hold"] = holds


# Reserve 32 of `state.py`'s 64 map query-param slots for cursor, parent, view, focus, limit, etc.
MAX_EXPANDED_IDS = 32
# Keep URL-encoded `/api/v1/relations?aggregate=<token>` strictly below the 4096-char HTTP cap
# even under worst-case 3x percent-encoding alongside refined endpoints.
MAX_EXPANDED_JSON_CHARS = 600


def expanded_arg(args: Mapping[str, object]) -> tuple[str, ...]:
    """Read deduplicated expanded scope IDs within the HTTP and aggregate-URL transport budget."""
    raw = args.get("expanded")
    if raw is None:
        return ()
    items = [raw] if isinstance(raw, str) else raw
    if not isinstance(items, (list, tuple)):
        raise ValueError("invalid expanded")
    if len(items) > MAX_EXPANDED_IDS:
        raise ValueError(f"too many expanded scopes (maximum {MAX_EXPANDED_IDS})")
    seen: list[str] = []
    for item in items:
        if not isinstance(item, str) or not item:
            raise ValueError("invalid expanded")
        if len(item) > MAX_EXPANDED_JSON_CHARS:
            raise ValueError(
                f"expanded payload exceeds transport budget ({MAX_EXPANDED_JSON_CHARS} chars)"
            )
        if item not in seen:
            seen.append(item)
    if len(json.dumps(seen, separators=(",", ":"))) > MAX_EXPANDED_JSON_CHARS:
        raise ValueError(
            f"expanded payload exceeds transport budget ({MAX_EXPANDED_JSON_CHARS} chars)"
        )
    return tuple(seen)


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
    """Build the snapshot `coverage` summary directly from typed Base tables."""
    meta = db.execute("SELECT artifact_kind FROM snapshot_meta WHERE complete=1").fetchone()
    if meta is not None and meta[0] == "target":
        return None
    is_discovery = meta is not None and meta[0] == "discovery"
    summary = db.execute(
        "SELECT complete, truncated, total, status, observed_only, "
        "json_extract(verdict_view_json, '$.topology_total') FROM verification_summary LIMIT 1"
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
        "FROM coverage_part ORDER BY rowid"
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
        parsed_pair = json.loads(f"[{raw_entry},{lims_json or 'null'}]")
        if isinstance(parsed_pair[1], list):
            source_call_lims.extend(parsed_pair[1])
        states_list.append(parsed_pair[0])
    observed_only = is_discovery if summary is None else bool(summary[4])
    gaps: list[str] | None = None
    if gap_rows:
        if is_discovery:
            reasons = [
                reason
                for kind in ("project_gap", "collection_gap")
                for category, reason in gap_rows
                if category == kind and isinstance(reason, str)
            ]
            if reasons:
                gaps = [reason[:300] for reason in reasons[:5]]
                if len(reasons) > 5:
                    gaps.append(f"{len(reasons) - 5} more project or collection gaps")
        else:
            cov_gaps = sum(1 for k, _ in gap_rows if k != "source_resolution_gap")
            if cov_gaps:
                gaps = [f"incomplete scope: the collector reports {cov_gaps} coverage gaps"]
    topo_total: object = int(summary[2]) if summary and summary[2] is not None else None
    if topo_total is None and summary and summary[5] is not None:
        topo_total = json.loads(str(summary[5])) if isinstance(summary[5], str) else summary[5]
    coverage: Row = {
        "complete": (bool(summary[0]) if summary[0] is not None else None) if summary else None,
        "truncated": (bool(summary[1]) if summary[1] is not None else None) if summary else None,
        "total": topo_total,
        "gaps": gaps,
        "verdict": (
            str(summary[3]) if summary and not is_discovery and summary[3] is not None else None
        ),
        "observed_only": observed_only,
        "parts": states_list,
        "external_imports": {"packages": ext_pkgs[:12], "total": len(ext_pkgs)},
    }
    # Publish authoritative call_coverage_partial whenever coverage_part rows exist
    # (for both Discovery and Verification); omit when no parts exist so consumers fail closed.
    if parts:
        coverage["call_coverage_partial"] = call_partial
    if source_call_lims:
        coverage["call_coverage_limitations"] = source_call_lims
    return coverage


def _load_verification_projection(db: sqlite3.Connection) -> VerificationProjection:
    """Read authoritative verification sections directly from typed Base tables."""
    summary = db.execute(
        "SELECT v.kind, v.mode, v.status, v.scope, v.premise, v.declared_rules_count, "
        "v.builtin_checks_count, v.evaluated_rules_count, v.findings_count, v.gaps_count, "
        "v.count_pass, v.count_fail, v.count_unknown, v.count_conditional_pass, "
        "v.missing_packages_json, v.verdict_view_json "
        "FROM verification_summary v JOIN snapshot_meta m "
        "ON m.complete=1 AND m.artifact_kind='verification' LIMIT 1"
    ).fetchone()
    if summary is None:
        return VerificationProjection(None, None)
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
        verdict_view_json,
    ) = summary
    meta = db.execute(
        "SELECT contract_revision, built_at_head, built_dirty FROM snapshot_meta WHERE complete=1"
    ).fetchone()
    revision: Row = {
        "contract_revision": str(meta[0]) if meta and meta[0] is not None else None,
        "dirty": (bool(meta[2]) if meta[2] is not None else None) if meta else None,
        "git_head": str(meta[1]) if meta and meta[1] is not None else None,
    }
    raw_findings = (
        json.loads(body)
        for (body,) in db.execute("SELECT body_json FROM violation ORDER BY id")
        if body
    )
    findings = [
        {k: v for k, v in f.items() if k not in ("basis", "subject", "components", "at")}
        for f in raw_findings
        if isinstance(f, dict)
    ]
    view_obj = json.loads(verdict_view_json) if verdict_view_json else {}
    saved_pub = view_obj.get("published") if isinstance(view_obj, dict) else None
    extra_pub: Row = dict(saved_pub) if isinstance(saved_pub, dict) else {}
    gaps = extra_pub.pop("gaps", None)
    if not isinstance(gaps, list):
        gaps = read_gaps(db)
    _link_diagnostics(gaps)

    def section(key: str, statement: str) -> list[Row]:
        rows = extra_pub.pop(key, None)
        if isinstance(rows, list):
            return rows
        return [json.loads(body) for (body,) in db.execute(statement) if body]

    excluded = [str(r[0]) for r in db.execute("SELECT path FROM excluded ORDER BY path")]
    cov_parts = [
        {"part": p or None, "states": {"source": s, "source_calls": c, "windows": w}}
        for p, s, w, c in db.execute(
            "SELECT part, state_source, state_windows, state_source_calls "
            "FROM coverage_part ORDER BY rowid"
        )
    ]
    published: Row = {
        **extra_pub,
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
        "rules": section("rules", "SELECT body_json FROM rule_verdict ORDER BY id"),
        "findings": findings,
        "findings_count": int(findings_count or 0),
        "gaps": gaps,
        "gaps_count": int(gaps_count or 0),
        "unknown": section(
            "unknown", "SELECT body_json FROM gap WHERE kind='rule_unknown' ORDER BY id"
        ),
        "windows": section(
            "windows", "SELECT body_json FROM verification_window ORDER BY rule, id"
        ),
        "excluded_sources": excluded,
        "coverage": extra_pub.get("coverage", cov_parts),
        "missing_packages": json.loads(missing_pkgs_json) if missing_pkgs_json else None,
    }
    if declared_rules is not None:
        published["declared_rules_count"] = int(declared_rules)
    if builtin_checks is not None:
        published["builtin_checks_count"] = int(builtin_checks)
    if evaluated_rules is not None:
        published["evaluated_rules_count"] = int(evaluated_rules)
    stated: Row = {
        str(rule): str(text) for rule, text in db.execute("SELECT rule, text FROM rationale")
    }
    return VerificationProjection(published, stated or None)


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


_OPEN_CALL_RESOLUTIONS = frozenset({"unresolved", "unknown", "candidate", "source_candidate"})


def attach_declarations(db: sqlite3.Connection, items: list[Row]) -> None:
    """Project a unique published scan hint without resolving an open call."""
    # Group by (part, fact_id) so duplicate rows never overwrite each other.
    sites: dict[tuple[object, str], list[Row]] = {}
    for item in items:
        fact_id = item.get("fact_id")
        if (
            item.get("kind") == "call"
            and item.get("target") is None
            and isinstance(fact_id, str)
            and fact_id
            and item.get("resolution") in _OPEN_CALL_RESOLUTIONS
        ):
            sites.setdefault((item.get("part"), fact_id), []).append(item)
    if not sites:
        return
    call_ids = sorted({fact_id for _, fact_id in sites})
    # Match navigation.rs: any duplicate or non-linked row leaves the site open.
    rows = db.execute(
        "WITH links AS MATERIALIZED ("
        "SELECT part, json_extract(body,'$.call_id') AS site, "
        "json_extract(body,'$.declaration_id') AS symbol, "
        "json_extract(body,'$.trust') AS trust "
        "FROM relation WHERE kind='source_call' "
        "AND json_extract(body,'$.call_id') IN (SELECT value FROM json_each(?))) "
        "SELECT h.part, h.site, min(e.id), min(e.name) FROM links h "
        "LEFT JOIN element e ON e.part IS h.part AND e.fact_id=h.symbol "
        "GROUP BY h.part, h.site "
        "HAVING count(*)=1 AND count(e.id)=1 AND min(coalesce(h.trust,''))='linked'",
        (json.dumps(call_ids),),
    )
    for part, site, key, name in rows:
        if isinstance(key, str) and key and isinstance(name, str) and name:
            for item in sites.get((part, site), ()):
                item["declaration_target"] = {"id": key, "name": name}
