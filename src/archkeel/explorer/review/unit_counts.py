# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Compute separate evidence-unit counts for bounded relationship review replies."""

from __future__ import annotations

import json
import sqlite3
from collections.abc import Mapping, Sequence
from dataclasses import dataclass

from ..records.locations import Row
from ..verification.finding import str_list
from .sites import WRITTEN_ACCESS

# Only `import_site` represents a written import; `inferred_receiver` is an operation use.
_FINE_IMPORT_KINDS = frozenset({"import_site"})
_ALL_IMPORT_KINDS = frozenset({"import_site", "import"})


@dataclass(frozen=True, slots=True)
class UnitCounts:
    """Separate counts for import statements, imported names, call sites and grants."""

    import_statements: int | None
    imported_names: int | None
    call_sites: int | None
    declared_grants: int


def _distinct_import_statements(rows: Sequence[Row]) -> int | None:
    """Count distinct import statements; return None when statement identity is missing."""
    keys: set[tuple[object, ...]] = set()
    for row in rows:
        part = row.get("part")
        ev_id = row.get("evidence_id")
        if isinstance(ev_id, str) and ev_id:
            keys.add(("evd", part, ev_id))
            continue
        locs = row.get("locations")
        if isinstance(locs, list) and locs and isinstance(locs[0], dict):
            path = locs[0].get("path")
            line = locs[0].get("line")
            if (
                isinstance(path, str)
                and path
                and isinstance(line, int)
                and not isinstance(line, bool)
                and line > 0
            ):
                keys.add(("loc", part, path, line))
                continue
        return None
    return len(keys)


def _site_evidence_ids(site: Row) -> tuple[str, ...]:
    ids = str_list(site.get("evidence_ids"))
    if ids:
        return tuple(ids)
    ev_id = site.get("evidence_id")
    return (ev_id,) if isinstance(ev_id, str) and ev_id else ()


def _corroborated_open_call_count(
    sites: Sequence[Row],
    direct_calls: Sequence[Row],
    db: sqlite3.Connection | None,
) -> int:
    """Count Eval-corroborated open calls replaced by `written_access` without double-counting."""
    if db is None:
        return 0
    covered_eids = {
        (site.get("source_component"), site.get("fact_id"), site.get("part"), eid)
        for site in direct_calls
        for eid in _site_evidence_ids(site)
    }
    covered_facts = {
        (site.get("source_component"), site.get("fact_id"), site.get("part"))
        for site in direct_calls
        if isinstance(site.get("fact_id"), str) and site.get("fact_id")
    }
    written: list[Row] = []
    for site in sites:
        if site.get("kind") != WRITTEN_ACCESS:
            continue
        fact_id = site.get("fact_id")
        if not isinstance(fact_id, str) or not fact_id:
            continue
        eids = _site_evidence_ids(site)
        src, part = site.get("source_component"), site.get("part")
        if eids and any((src, fact_id, part, eid) in covered_eids for eid in eids):
            continue
        if not eids and (src, fact_id, part) in covered_facts:
            continue
        written.append(site)
    if not written:
        return 0
    candidates = sorted({str(site["fact_id"]) for site in written})
    open_rows = db.execute(
        "SELECT r.part, json_extract(r.body,'$.source_module'), r.fact_id, e.evidence_id "
        "FROM relation r "
        "LEFT JOIN relation_evidence e ON e.relation_id=r.id "
        "WHERE r.kind='call' AND r.target IS NULL "
        "AND r.fact_id IN (SELECT value FROM json_each(?))",
        (json.dumps(candidates),),
    ).fetchall()
    matched: set[tuple[object, str]] = set()
    for site in written:
        fact_id = str(site["fact_id"])
        part = site.get("part")
        src_mod = site.get("source_module")
        site_eids = set(_site_evidence_ids(site))
        for r_part, r_src_mod, r_fact_id, r_eid in open_rows:
            if r_fact_id != fact_id or r_part != part:
                continue
            if src_mod is not None and r_src_mod is not None and r_src_mod != src_mod:
                continue
            if site_eids and r_eid is not None and r_eid not in site_eids:
                continue
            matched.add((part, fact_id))
            break
    return len(matched)


def review_unit_counts(
    sites: Sequence[Row],
    imports: Sequence[Row],
    *,
    has_scan: bool,
    grant_count: int,
    db: sqlite3.Connection | None = None,
) -> UnitCounts:
    """Count statements, imported names, call sites and declared grants separately."""
    if not has_scan:
        return UnitCounts(
            import_statements=None,
            imported_names=None,
            call_sites=None,
            declared_grants=grant_count,
        )
    direct_calls = [site for site in sites if site.get("kind") == "call"]
    call_sites = len(direct_calls) + _corroborated_open_call_count(sites, direct_calls, db)
    import_rows: dict[str, Row] = {}
    for idx, row in enumerate((*sites, *imports)):
        if row.get("kind") in _ALL_IMPORT_KINDS:
            rid = str(row.get("relation_id") or f"row:{idx}")
            import_rows.setdefault(rid, row)
    fine = [row for row in import_rows.values() if row.get("kind") in _FINE_IMPORT_KINDS]
    if import_rows and len(fine) == len(import_rows):
        imported_names: int | None = len(fine)
        import_statements = _distinct_import_statements(fine)
    elif import_rows:
        imported_names = None
        import_statements = None
    else:
        imported_names = 0
        import_statements = 0
    return UnitCounts(
        import_statements=import_statements,
        imported_names=imported_names,
        call_sites=call_sites,
        declared_grants=grant_count,
    )


def build_review_counts(
    *,
    has_scan: bool,
    drawn: int,
    shown: int,
    total: int,
    unres_count: int,
    scope_desc: str,
    units: UnitCounts,
) -> dict[str, object]:
    """Assemble the `counts` payload with separate unit totals and scan-awareness."""
    return {
        "drawn_relationships": drawn,
        "returned_relationships": shown,
        "returned_rows": shown,
        "underlying_sites": total if has_scan else None,
        "omitted_relationships": (total - shown) if has_scan else 0,
        "unresolved_sites": unres_count if has_scan else None,
        "import_statements": units.import_statements,
        "imported_names": units.imported_names,
        "call_sites": units.call_sites,
        "declared_grants": units.declared_grants,
        "unit": "relationships_and_sites",
        "scope": scope_desc,
    }


def review_coverage_summary(coverage: Mapping[str, object] | None) -> dict[str, object] | None:
    """Keep snapshot coverage flags including partial call coverage when published."""
    if coverage is None:
        return None
    summary: dict[str, object] = {key: coverage.get(key) for key in ("complete", "truncated")}
    if "call_coverage_partial" in coverage:
        summary["call_coverage_partial"] = coverage["call_coverage_partial"]
    return summary
