# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Compute separate evidence-unit counts for bounded relationship review replies."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from dataclasses import dataclass

from ..records.locations import Row

_FINE_IMPORT_KINDS = frozenset({"import_site", "inferred_receiver"})
_ALL_IMPORT_KINDS = _FINE_IMPORT_KINDS | {"import"}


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
            if isinstance(path, str) and path and isinstance(line, int) and line > 0:
                keys.add(("loc", part, path, line))
                continue
        return None
    return len(keys)


def review_unit_counts(
    sites: Sequence[Row],
    imports: Sequence[Row],
    *,
    has_scan: bool,
    grant_count: int,
) -> UnitCounts:
    """Count statements, imported names, call sites and declared grants separately."""
    if not has_scan:
        return UnitCounts(
            import_statements=None,
            imported_names=None,
            call_sites=None,
            declared_grants=grant_count,
        )
    call_sites = sum(1 for site in sites if site.get("kind") == "call")
    import_rows: dict[str, Row] = {}
    for idx, row in enumerate((*sites, *imports)):
        if row.get("kind") in _ALL_IMPORT_KINDS:
            rid = str(row.get("relation_id") or f"row:{idx}")
            import_rows.setdefault(rid, row)
    fine = [row for row in import_rows.values() if row.get("kind") in _FINE_IMPORT_KINDS]
    if fine:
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
