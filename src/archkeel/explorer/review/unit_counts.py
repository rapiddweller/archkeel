# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Compute separate evidence-unit counts for bounded relationship review replies."""

from __future__ import annotations

import json
import sqlite3
from collections import Counter
from collections.abc import Mapping, Sequence
from dataclasses import dataclass

from ..records.locations import Row
from ..verification.finding import str_list
from .sites import MODULE_SOURCE_SQL, WRITTEN_ACCESS, _CoarseScope

# Only `import_site` represents a written import; `inferred_receiver` is an operation use.
_FINE_IMPORT_KINDS = frozenset({"import_site"})
_ALL_IMPORT_KINDS = frozenset({"import_site", "import"})
_ROLLUP_COVERING_KINDS = ("import_site", "inferred_receiver")


@dataclass(frozen=True, slots=True)
class UnitCounts:
    """Separate counts for import statements, imported names, call sites and grants."""

    import_statements: int | None
    imported_names: int | None
    call_sites: int | None
    declared_grants: int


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
    # Call relations have unique `(part, fact_id)` keys, so `(source_component, fact_id, part)`
    # identifies one call fact even when navigation drops `evidence_ids` on the direct call row.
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
        if (site.get("source_component"), fact_id, site.get("part")) in covered_facts:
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
    by_fact: dict[tuple[object, str], list[tuple[object, object]]] = {}
    for r_part, r_src_mod, r_fact_id, r_eid in open_rows:
        by_fact.setdefault((r_part, str(r_fact_id)), []).append((r_src_mod, r_eid))
    matched: set[tuple[object, str]] = set()
    for site in written:
        fact_id = str(site["fact_id"])
        part = site.get("part")
        src_mod = site.get("source_module")
        site_eids = set(_site_evidence_ids(site))
        for r_src_mod, r_eid in by_fact.get((part, fact_id), ()):
            if src_mod is not None and r_src_mod is not None and r_src_mod != src_mod:
                continue
            if site_eids and r_eid is not None and r_eid not in site_eids:
                continue
            matched.add((part, fact_id))
            break
    return len(matched)


def _has_uncovered_coarse_imports(
    db: sqlite3.Connection | None,
    coarse_scope: _CoarseScope | None,
) -> bool:
    """Return True when any scoped coarse `import` row is not proven covered by fine rows."""
    if db is None or coarse_scope is None:
        return False
    imp_where = " AND ".join(["kind='import'", MODULE_SOURCE_SQL, *coarse_scope.clauses])
    coarse_rows = [
        (src, dst, row_part, col_count, raw_body)
        for src, dst, row_part, col_count, raw_body in db.execute(
            f"SELECT source,target,part,count,body FROM relation WHERE {imp_where} ORDER BY id",
            coarse_scope.params,
        ).fetchall()
        if coarse_scope.in_scope(
            coarse_scope.owners.get(src) if isinstance(src, str) else None,
            coarse_scope.owners.get(dst) if isinstance(dst, str) else None,
        )
    ]
    if not coarse_rows:
        return False
    # Real snapshots emit `module_import` rollups alongside `import_site` / `inferred_receiver`
    # rows on the same `(source, target)`. External submodule rollups target `open_module:<submod>`
    # while fine `import_site` rows target `open_module:<pkg>`; match those by `(source, part, id)`.
    fine_where = " AND ".join(
        [f"kind IN ({','.join('?' * len(_ROLLUP_COVERING_KINDS))})", *coarse_scope.clauses]
    )
    fine_rows = db.execute(
        f"SELECT source,target,part,fact_id FROM relation WHERE {fine_where}",
        [*_ROLLUP_COVERING_KINDS, *coarse_scope.params],
    ).fetchall()
    fine_counts: Counter[tuple[object, object, object]] = Counter()
    fine_facts: dict[tuple[object, object], set[tuple[object, str]]] = {}
    fine_open_facts: set[tuple[object, object, str]] = set()
    for src, dst, part, fact_id in fine_rows:
        if not coarse_scope.in_scope(
            coarse_scope.owners.get(src) if isinstance(src, str) else None,
            coarse_scope.owners.get(dst) if isinstance(dst, str) else None,
        ):
            continue
        fine_counts[(src, dst, part)] += 1
        if isinstance(fact_id, str) and fact_id:
            fine_facts.setdefault((src, dst), set()).add((part, fact_id))
            if isinstance(dst, str) and dst.startswith("open_module:"):
                fine_open_facts.add((src, part, fact_id))

    coarse_by_part: Counter[tuple[object, object, object]] = Counter()
    used_open_facts: set[tuple[object, object, str]] = set()
    for src, dst, row_part, col_count, raw_body in coarse_rows:
        body = json.loads(str(raw_body)) if raw_body else {}
        if not isinstance(body, dict):
            return True
        facts = body.get("facts")
        if not isinstance(facts, list) or not facts:
            return True
        raw_count = body.get("count", col_count)
        if isinstance(raw_count, bool) or not isinstance(raw_count, int) or raw_count < 1:
            return True
        truncated = body.get("facts_truncated")
        if not isinstance(truncated, bool):
            return True
        is_open = isinstance(dst, str) and dst.startswith("open_module:")
        if truncated and is_open:
            return True
        edge_facts = fine_facts.get((src, dst), set())
        seen_facts: set[tuple[object, str]] = set()
        fact_parts: set[object] = set()
        for entry in facts:
            if not isinstance(entry, dict):
                return True
            fid = entry.get("id")
            if not isinstance(fid, str) or not fid:
                return True
            fpart = entry.get("part") if entry.get("part") is not None else row_part
            if fpart is not None and not isinstance(fpart, str):
                return True
            if is_open:
                key = (src, fpart, fid)
                if key not in fine_open_facts or key in used_open_facts:
                    return True
                used_open_facts.add(key)
            elif (fpart, fid) not in edge_facts:
                return True
            seen_facts.add((fpart, fid))
            fact_parts.add(fpart)
        if len(seen_facts) != len(facts):
            return True
        if truncated:
            if raw_count < len(seen_facts):
                return True
            if row_part is not None:
                if fact_parts != {row_part}:
                    return True
                target_part = row_part
            else:
                if len(fact_parts) != 1:
                    return True
                target_part = next(iter(fact_parts))
            coarse_by_part[(src, dst, target_part)] += raw_count
        else:
            if len(seen_facts) != raw_count:
                return True
            if not is_open:
                for fpart, _ in seen_facts:
                    coarse_by_part[(src, dst, fpart)] += 1

    return any(needed > fine_counts[key] for key, needed in coarse_by_part.items())


def review_unit_counts(
    sites: Sequence[Row],
    imports: Sequence[Row],
    *,
    has_scan: bool,
    grant_count: int,
    db: sqlite3.Connection | None = None,
    coarse_scope: _CoarseScope | None = None,
) -> UnitCounts:
    """Count imported names, call sites and grants; keep import statements None until published."""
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
    if import_rows and len(fine) != len(import_rows):
        imported_names: int | None = None
    elif _has_uncovered_coarse_imports(db, coarse_scope):
        imported_names = None
    elif import_rows:
        imported_names = len(fine)
    else:
        imported_names = 0
    # Upstream Facts/Report does not publish distinct import-statement identity yet;
    # `import_site` rows are not 1:1 with written import statements across languages or lines.
    return UnitCounts(
        import_statements=None,
        imported_names=imported_names,
        call_sites=call_sites,
        declared_grants=grant_count,
    )


def review_scope_label(consumer: str, provider: str, component: str, direction_label: str) -> str:
    """Format the scope label published inside relationship-review `counts`."""
    if consumer and provider:
        return f"pair:{consumer}->{provider}"
    if component:
        return f"component:{component}:{direction_label}"
    if consumer:
        return f"consumer:{consumer}"
    return f"provider:{provider}" if provider else "system"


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
