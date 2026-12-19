# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Test-only format-26 SQLite DDL and location/key helpers for synthetic snapshots."""

from __future__ import annotations

import hashlib
import json
import sqlite3
from collections.abc import Mapping
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from archkeel.exchange.store_schema import (
    BASE_TABLES,
    CODE_TABLES,
    CURRENT_STORE_FORMAT,
    STRIPPED_BODY_FIELDS,
)

Row = dict[str, Any]

_SNAPSHOT_META_DDL = (
    "format_version INTEGER NOT NULL, layer TEXT NOT NULL, artifact_kind TEXT NOT NULL, "
    "evidence_key TEXT NOT NULL, decision_key TEXT, code_key TEXT, compiler_evidence_key TEXT, "
    "eval_build TEXT, root TEXT NOT NULL, contract_revision TEXT, contract_digest TEXT, "
    "built_at_head TEXT, built_dirty INTEGER, system_id TEXT, system_name TEXT, "
    "limitations_recorded INTEGER NOT NULL DEFAULT 0, "
    "config_path TEXT NOT NULL DEFAULT 'archkeel.toml', "
    "system_mode INTEGER NOT NULL DEFAULT 0, complete INTEGER NOT NULL DEFAULT 0"
)
_SOURCE_FILE_DDL = (
    "file_id INTEGER PRIMARY KEY, path TEXT NOT NULL UNIQUE, "
    "digest TEXT, status TEXT, reason TEXT"
)
_LOCATION_DDL = (
    "loc_id INTEGER PRIMARY KEY, ref_id TEXT NOT NULL, "
    "file_id INTEGER NOT NULL REFERENCES source_file(file_id), line INTEGER NOT NULL, "
    "end_line INTEGER, col INTEGER"
)
_ELEMENT_DDL = (
    "id TEXT PRIMARY KEY, name TEXT NOT NULL, kind TEXT NOT NULL, parent TEXT NOT NULL, "
    "part TEXT, language TEXT, path TEXT, fact_id TEXT, source_loc_id INTEGER, "
    "body_end_line INTEGER, is_test INTEGER NOT NULL DEFAULT 0, layer TEXT, ownership TEXT, "
    "body TEXT NOT NULL"
)
_RELATION_DDL = (
    "id TEXT PRIMARY KEY, source TEXT NOT NULL, target TEXT, kind TEXT NOT NULL, part TEXT, "
    "resolution TEXT, fact_id TEXT, edge_id TEXT, loc_id INTEGER, "
    "count INTEGER NOT NULL DEFAULT 1, evidence_count INTEGER NOT NULL DEFAULT 0, "
    "origin_incomplete INTEGER NOT NULL DEFAULT 0, source_name TEXT, target_name TEXT, "
    "body TEXT NOT NULL"
)
_REL_EVIDENCE_DDL = (
    "relation_id TEXT NOT NULL, seq INTEGER NOT NULL, loc_id INTEGER NOT NULL, "
    "role TEXT, part TEXT, evidence_id TEXT, PRIMARY KEY (relation_id, seq)"
)

BASE_DDL: dict[str, tuple[str, str]] = {
    "snapshot_meta": (_SNAPSHOT_META_DDL, ""),
    "verification_summary": (
        "kind TEXT NOT NULL, mode TEXT NOT NULL, status TEXT NOT NULL, "
        "exit_code INTEGER NOT NULL, scope TEXT, scope_holds INTEGER, premise TEXT, "
        "engineering_unavailable TEXT, declared_rules_count INTEGER, "
        "builtin_checks_count INTEGER, evaluated_rules_count INTEGER, "
        "rules_violated INTEGER NOT NULL, unknown_rules INTEGER NOT NULL, "
        "findings_count INTEGER NOT NULL, gaps_count INTEGER NOT NULL, "
        "count_pass INTEGER NOT NULL, count_fail INTEGER NOT NULL, "
        "count_unknown INTEGER NOT NULL, count_conditional_pass INTEGER NOT NULL, "
        "complete INTEGER, truncated INTEGER, total INTEGER, observed_only INTEGER, "
        "missing_packages_json TEXT, verdict_view_json TEXT",
        "",
    ),
    "rationale": ("rule TEXT PRIMARY KEY, text TEXT NOT NULL", ""),
    "rule_verdict": (
        "id TEXT PRIMARY KEY, kind TEXT NOT NULL, status TEXT NOT NULL, reason TEXT, "
        "why_undecided TEXT, fail_from_declared_reach_json TEXT, body_json TEXT NOT NULL",
        "",
    ),
    "rule_hold": (
        "rule TEXT NOT NULL, seq INTEGER NOT NULL, cause TEXT NOT NULL, detail TEXT, "
        "gap_ids_json TEXT NOT NULL, gap_ids_total INTEGER NOT NULL, PRIMARY KEY (rule, seq)",
        "",
    ),
    "violation": (
        "id TEXT PRIMARY KEY, rule TEXT NOT NULL, finding_id TEXT, kind TEXT, "
        "status TEXT NOT NULL, source_component TEXT, target_component TEXT, source TEXT, "
        "target TEXT, cause TEXT, observed_binding TEXT, contract_declaration TEXT, at TEXT, "
        "body_json TEXT NOT NULL",
        "",
    ),
    "gap": (
        "id TEXT PRIMARY KEY, kind TEXT NOT NULL, rule TEXT, subject TEXT NOT NULL, "
        "reason TEXT NOT NULL, at TEXT, part TEXT, body_json TEXT NOT NULL",
        "",
    ),
    "gap_location": (
        "gap_id TEXT NOT NULL, seq INTEGER NOT NULL, path TEXT NOT NULL, line INTEGER NOT NULL, "
        "end_line INTEGER, col INTEGER, PRIMARY KEY (gap_id, seq)",
        " WITHOUT ROWID",
    ),
    "limitation": (
        "seq INTEGER PRIMARY KEY, producer TEXT NOT NULL, cause TEXT NOT NULL, "
        "producer_version TEXT NOT NULL, reason TEXT NOT NULL, code TEXT, file TEXT, "
        "line INTEGER, col INTEGER, evidence_ids_json TEXT NOT NULL",
        "",
    ),
    "access_conformance": (
        "id INTEGER PRIMARY KEY, rule TEXT NOT NULL, source_component TEXT NOT NULL, "
        "target_component TEXT NOT NULL, verdict TEXT NOT NULL, fact_id TEXT, "
        "observed_binding TEXT, contract_declaration TEXT, granted_operation TEXT, "
        "reason TEXT, evidence_json TEXT NOT NULL",
        "",
    ),
    "verification_window": (
        "rule TEXT NOT NULL, id TEXT NOT NULL, window_kind TEXT NOT NULL, component_kind TEXT, "
        "component_id TEXT, file TEXT, line INTEGER, approved INTEGER NOT NULL DEFAULT 0, "
        "body_json TEXT NOT NULL, PRIMARY KEY (rule, id)",
        "",
    ),
    "rule_window": ("rule TEXT PRIMARY KEY, ids_json TEXT NOT NULL, body_json TEXT", ""),
    "window_pattern": (
        "rule TEXT NOT NULL, seq INTEGER NOT NULL, pattern_id TEXT, body_json TEXT NOT NULL, "
        "PRIMARY KEY (rule, seq)",
        "",
    ),
    "window_inventory": ("rule TEXT PRIMARY KEY, body_json TEXT NOT NULL", ""),
    "rule_premise": (
        "rule TEXT NOT NULL, seq INTEGER NOT NULL, premise_id TEXT, kind TEXT, "
        "body_json TEXT NOT NULL, PRIMARY KEY (rule, seq)",
        "",
    ),
    "engineering_observation": (
        "id TEXT PRIMARY KEY, rule TEXT NOT NULL, effect TEXT, complete INTEGER NOT NULL, "
        "body_json TEXT NOT NULL",
        "",
    ),
    "rust_indirect_call": (
        "seq INTEGER PRIMARY KEY, part TEXT, site_id TEXT, body_json TEXT NOT NULL",
        "",
    ),
    "collection_gap": (
        "seq INTEGER PRIMARY KEY, id TEXT, part TEXT, kind TEXT NOT NULL, reason TEXT NOT NULL, "
        "evidence_json TEXT NOT NULL, body_json TEXT",
        "",
    ),
    "coverage_part": (
        "part TEXT PRIMARY KEY, language TEXT, built_at_head TEXT, built_dirty INTEGER, "
        "source_digest TEXT, state_source TEXT, state_windows TEXT, state_source_calls TEXT, "
        "files_indexed INTEGER, files_with_symbols INTEGER, files_with_calls INTEGER, "
        "symbols_count INTEGER, calls_count INTEGER, imports_count INTEGER, "
        "entry_points_json TEXT, selected_files_json TEXT, source_call_limitations_json TEXT, "
        "inputs_count INTEGER, gap_ids_json TEXT",
        "",
    ),
    "source": ("path TEXT PRIMARY KEY, digest TEXT", ""),
    "excluded": ("path TEXT PRIMARY KEY", ""),
    "topology_target_hold": (
        "seq INTEGER PRIMARY KEY, fact_id TEXT NOT NULL, source TEXT NOT NULL, part TEXT, "
        "evidence_total INTEGER NOT NULL, evidence_truncated INTEGER NOT NULL, "
        "evidence_json TEXT NOT NULL",
        "",
    ),
    "system_map_edge": (
        "seq INTEGER PRIMARY KEY, source TEXT NOT NULL, target TEXT, kind TEXT NOT NULL, "
        "resolution TEXT NOT NULL, count INTEGER NOT NULL, aggregate INTEGER NOT NULL, "
        "relation_id TEXT NOT NULL, aggregate_id TEXT NOT NULL, origin TEXT, "
        "source_name TEXT, target_name TEXT",
        "",
    ),
    "contract_revision": (
        "digest TEXT PRIMARY KEY, files_json TEXT NOT NULL, rules_json TEXT NOT NULL, "
        "declarations_json TEXT",
        "",
    ),
    "declared_layers": (
        "seq INTEGER PRIMARY KEY, part TEXT, layers_json TEXT NOT NULL, body_json TEXT",
        "",
    ),
    "declared_uml": ("seq INTEGER PRIMARY KEY, body_json TEXT", ""),
    "declared_document": ("path TEXT PRIMARY KEY, component_id TEXT, body_json TEXT NOT NULL", ""),
    "declared_hold": ("seq INTEGER PRIMARY KEY, body_json TEXT NOT NULL", ""),
    "source_file": (_SOURCE_FILE_DDL, ""),
    "location": (_LOCATION_DDL, ""),
    "element": (_ELEMENT_DDL, ""),
    "relation": (_RELATION_DDL, ""),
    "relation_evidence": (_REL_EVIDENCE_DDL, " WITHOUT ROWID"),
}

BASE_INDEXES: tuple[str, ...] = (
    "CREATE INDEX IF NOT EXISTS children_order ON element(parent, id)",
    "CREATE INDEX IF NOT EXISTS element_by_name ON element(kind, name)",
    "CREATE INDEX IF NOT EXISTS element_by_path ON element(path)",
    "CREATE INDEX IF NOT EXISTS outbound ON relation(source, id)",
    "CREATE INDEX IF NOT EXISTS inbound ON relation(target, id)",
    "CREATE INDEX IF NOT EXISTS relation_kind_res ON relation(kind, resolution)",
    "CREATE UNIQUE INDEX IF NOT EXISTS location_by_ref ON location(ref_id)",
    "CREATE INDEX IF NOT EXISTS location_by_file ON location(file_id, line, loc_id)",
    "CREATE INDEX IF NOT EXISTS violation_rule ON violation(rule, id)",
    "CREATE INDEX IF NOT EXISTS violation_pair ON violation(source_component, target_component, cause)",
    "CREATE INDEX IF NOT EXISTS gap_kind ON gap(kind, id)",
    "CREATE INDEX IF NOT EXISTS access_conformance_pair ON access_conformance(source_component, target_component, verdict)",
    "CREATE INDEX IF NOT EXISTS window_by_component ON verification_window(component_id, rule, id)",
)

CODE_DDL: dict[str, tuple[str, str]] = {
    "snapshot_meta": (_SNAPSHOT_META_DDL, ""),
    "source_file": (_SOURCE_FILE_DDL, ""),
    "location": (_LOCATION_DDL, ""),
    "code_file": (
        "path TEXT NOT NULL, part TEXT, language TEXT, digest TEXT, status TEXT NOT NULL, "
        "reason TEXT, source_state TEXT, source_calls_state TEXT, definitions INTEGER, "
        "tests INTEGER, imports INTEGER, calls INTEGER, unlinked_calls INTEGER",
        "",
    ),
    "code_file_gap": (
        "seq INTEGER PRIMARY KEY, path TEXT, part TEXT, kind TEXT NOT NULL, reason TEXT NOT NULL, "
        "line INTEGER, end_line INTEGER, col INTEGER, evidence_id TEXT, body TEXT",
        "",
    ),
    "code_body": ("id TEXT PRIMARY KEY, digest TEXT NOT NULL", ""),
    "code_element": (_ELEMENT_DDL, ""),
    "code_relation": (_RELATION_DDL, ""),
    "code_relation_evidence": (_REL_EVIDENCE_DDL, " WITHOUT ROWID"),
    "code_superseded_relation": ("id TEXT PRIMARY KEY", ""),
    "code_navigation": (
        "call_id TEXT PRIMARY KEY, part TEXT, declaration_id TEXT NOT NULL, "
        "binding_kind TEXT NOT NULL, constructor_id TEXT, class_id TEXT, import_id TEXT, "
        "export_id TEXT, evidence_ids_json TEXT NOT NULL, trust TEXT NOT NULL",
        "",
    ),
    "code_coverage": (
        "singleton INTEGER PRIMARY KEY CHECK (singleton = 1), test_definitions INTEGER NOT NULL, "
        "unlinked_calls INTEGER NOT NULL, source_candidates INTEGER NOT NULL, "
        "call_coverage_partial INTEGER NOT NULL DEFAULT 0, call_coverage_limitations_json TEXT",
        "",
    ),
}

CODE_INDEXES: tuple[str, ...] = (
    "CREATE INDEX IF NOT EXISTS code.code_children_order ON code_element(parent, id)",
    "CREATE INDEX IF NOT EXISTS code.code_element_by_name ON code_element(kind, name)",
    "CREATE INDEX IF NOT EXISTS code.code_element_by_path ON code_element(path)",
    "CREATE INDEX IF NOT EXISTS code.code_outbound ON code_relation(source, id)",
    "CREATE INDEX IF NOT EXISTS code.code_inbound ON code_relation(target, id)",
    "CREATE INDEX IF NOT EXISTS code.code_relation_kind_res ON code_relation(kind, resolution)",
    "CREATE UNIQUE INDEX IF NOT EXISTS code.code_location_by_ref ON location(ref_id)",
    "CREATE INDEX IF NOT EXISTS code.code_location_by_file ON location(file_id, line, loc_id)",
    "CREATE INDEX IF NOT EXISTS code.code_files_by_path ON code_file(path, part)",
    "CREATE INDEX IF NOT EXISTS code.code_file_gaps_by_path ON code_file_gap(path, part)",
)


def init_base_schema(db: sqlite3.Connection) -> None:
    """Create all format-26 Base tables and indexes if absent."""
    assert set(BASE_DDL) == set(BASE_TABLES)
    db.execute(f"PRAGMA user_version = {CURRENT_STORE_FORMAT}")
    for table in BASE_TABLES:
        cols, suffix = BASE_DDL[table]
        db.execute(f"CREATE TABLE IF NOT EXISTS {table}({cols}){suffix}")
    for idx_sql in BASE_INDEXES:
        db.execute(idx_sql)


def init_code_schema(db: sqlite3.Connection) -> None:
    """Attach an in-memory `code` schema if absent and create format-26 Code tables."""
    assert set(CODE_DDL) == set(CODE_TABLES)
    attached = {row[1] for row in db.execute("PRAGMA database_list")}
    if "code" not in attached:
        db.execute("ATTACH DATABASE ':memory:' AS code")
    db.execute(f"PRAGMA code.user_version = {CURRENT_STORE_FORMAT}")
    for table in CODE_TABLES:
        cols, suffix = CODE_DDL[table]
        db.execute(f"CREATE TABLE IF NOT EXISTS code.{table}({cols}){suffix}")
    for idx_sql in CODE_INDEXES:
        db.execute(idx_sql)


def compact_json(value: Any) -> str:
    return json.dumps(value, separators=(",", ":"), ensure_ascii=False)


def is_sha256_hex(value: object) -> bool:
    return (
        isinstance(value, str)
        and len(value) == 64
        and all(ch in "0123456789abcdef" for ch in value)
    )


def record_key(domain: str, value: str, part: str | None = None) -> str:
    if part is not None:
        if not part:
            raise ValueError("invalid element or relation part")
        return f"{domain}@{compact_json([part, value])}"
    return f"{domain}:{value}"


def location_reference(path: str, line: int) -> str:
    return hashlib.sha256(json.dumps([path, line], ensure_ascii=True).encode()).hexdigest()


def metric_hint(
    count: int, warning: int, high: int | None, critical: int, lower_bound: bool
) -> Row:
    level = "unknown" if lower_bound else "normal"
    if count >= critical:
        level = "critical"
    elif high is not None and count >= high:
        level = "high"
    elif count >= warning:
        level = "warning"
    return {"count": count, "level": level, "lower_bound": lower_bound}


def extract_site_coords(site: object) -> tuple[str, int, int | None, int | None] | None:
    if not isinstance(site, Mapping):
        return None
    path = site.get("path")
    line = site.get("line")
    if not isinstance(path, str) or not path or type(line) is not int or line < 1:
        return None
    end_raw = site.get("end_line")
    end_line = end_raw if type(end_raw) is int else None
    col_raw = site.get("column") if "column" in site else site.get("col")
    col = col_raw if type(col_raw) is int else None
    return path, line, end_line, col


@dataclass
class LocationIndex:
    """Deduplicated `source_file` and `location` builder matching `location_index.rs`."""

    file_digests: dict[str, str]
    files: dict[str, int] = field(default_factory=dict)
    file_rows: list[tuple[int, str, str | None, str | None, str | None]] = field(
        default_factory=list
    )
    locations: dict[tuple[str, int], tuple[int, str]] = field(default_factory=dict)
    location_rows: list[list[Any]] = field(default_factory=list)

    def record_digest(self, path: str, digest: str) -> None:
        if is_sha256_hex(digest):
            self.file_digests.setdefault(path, digest)

    def register_file(
        self, path: str, status: str | None = None, reason: str | None = None
    ) -> int:
        if path in self.files:
            return self.files[path]
        fid = len(self.file_rows) + 1
        raw_digest = self.file_digests.get(path)
        digest = raw_digest if is_sha256_hex(raw_digest) else None
        self.files[path] = fid
        self.file_rows.append((fid, path, digest, status, reason))
        return fid

    def register_location(
        self, path: str, line: int, end_line: int | None = None, col: int | None = None
    ) -> tuple[int, str]:
        key = (path, line)
        if key in self.locations:
            loc_id, ref_id = self.locations[key]
            row = self.location_rows[loc_id - 1]
            if row[4] is None and end_line is not None:
                row[4] = end_line
            if row[5] is None and col is not None:
                row[5] = col
            return loc_id, ref_id
        file_id = self.register_file(path)
        loc_id = len(self.location_rows) + 1
        ref_id = location_reference(path, line)
        self.locations[key] = (loc_id, ref_id)
        self.location_rows.append([loc_id, ref_id, file_id, line, end_line, col])
        return loc_id, ref_id


def collect_auto_digests(
    topology: Mapping[str, Any], root: Path, explicit: Mapping[str, str] | None
) -> dict[str, str]:
    """Use explicit digests when supplied; otherwise hash regular files present under `root`."""
    if explicit is not None:
        return dict(explicit)
    candidates: set[str] = set()
    for mod in topology.get("modules") or ():
        if isinstance(mod, Mapping) and isinstance(p := mod.get("path"), str) and p:
            candidates.add(p)
    for part in topology.get("explorer") or ():
        if not isinstance(part, Mapping):
            continue
        for fobj in part.get("files") or ():
            if isinstance(fobj, Mapping) and isinstance(p := fobj.get("path"), str) and p:
                candidates.add(p)
    locs = topology.get("locations")
    if isinstance(locs, Mapping):
        for loc in locs.values():
            if isinstance(loc, Mapping) and isinstance(p := loc.get("path"), str) and p:
                candidates.add(p)
    for edge_key in ("edges", "component_edges", "requires"):
        for edge in topology.get(edge_key) or ():
            if not isinstance(edge, Mapping):
                continue
            for ev in edge.get("evidence") or ():
                if isinstance(ev, Mapping) and isinstance(p := ev.get("path"), str) and p:
                    candidates.add(p)
    digests: dict[str, str] = {}
    resolved_root = root.resolve()
    for rel in candidates:
        try:
            target = (root / rel).resolve()
            if (
                target.is_relative_to(resolved_root)
                and not (root / rel).is_symlink()
                and target.is_file()
            ):
                digests[rel] = hashlib.sha256(target.read_bytes()).hexdigest()
        except OSError:
            continue
    return digests


__all__ = [
    "BASE_DDL",
    "BASE_INDEXES",
    "CODE_DDL",
    "CODE_INDEXES",
    "CURRENT_STORE_FORMAT",
    "LocationIndex",
    "Row",
    "STRIPPED_BODY_FIELDS",
    "collect_auto_digests",
    "compact_json",
    "extract_site_coords",
    "init_base_schema",
    "init_code_schema",
    "is_sha256_hex",
    "location_reference",
    "metric_hint",
    "record_key",
]
