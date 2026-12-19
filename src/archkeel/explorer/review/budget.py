# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Deterministic 16 KiB payload fitting for bounded relationship review replies."""

from __future__ import annotations

import json
import sqlite3
from collections.abc import Callable, Mapping
from dataclasses import dataclass
from enum import Enum

from ..map.relations import scope_clauses
from ..records.locations import Direction, Row
from ..records.pages import ANSWER_BYTES, bounded
from ..records.rows import has_table
from ..verification.finding import COVERED, UNDECIDED, str_list
from .sites import WRITTEN_ACCESS


class _Bucket(Enum):
    OBSERVED_ACCESSES = "observed_accesses"
    FINDINGS = "findings"
    COVERAGE_GAPS = "coverage_gaps"
    MIGRATION_CANDIDATES_SITES = "migration_candidates_sites"
    UNRESOLVED_SITES = "unresolved_sites"
    KNOWN_TARGETS = "known_targets"
    DEPENDENCY_RULES = "dependency_rules"
    DESIGN_INTENT = "design_intent"
    PLANNED_DECLARATIONS = "planned_declarations"
    CONTRACT_GRANTS = "contract_grants"
    INTERFACE_IMPLEMENTATIONS = "interface_implementations"
    PROVIDER_PUBLIC_MODULES = "provider_public_modules"


_PRIMARY_BUCKETS = (
    _Bucket.OBSERVED_ACCESSES,
    _Bucket.FINDINGS,
    _Bucket.COVERAGE_GAPS,
    _Bucket.MIGRATION_CANDIDATES_SITES,
    _Bucket.UNRESOLVED_SITES,
    _Bucket.KNOWN_TARGETS,
    _Bucket.DEPENDENCY_RULES,
    _Bucket.DESIGN_INTENT,
)
_FALLBACK_BUCKETS = (
    _Bucket.PLANNED_DECLARATIONS,
    _Bucket.CONTRACT_GRANTS,
    _Bucket.INTERFACE_IMPLEMENTATIONS,
    _Bucket.PROVIDER_PUBLIC_MODULES,
)


def _bucket_items(answer: Row, key: _Bucket) -> list[object]:
    if key is _Bucket.MIGRATION_CANDIDATES_SITES:
        cands = answer.get("migration_candidates")
        if isinstance(cands, list) and cands and isinstance(cands[0], dict):
            sites = cands[0].get("observed_sites")
            return sites if isinstance(sites, list) else []
        return []
    val = answer.get(key.value)
    return val if isinstance(val, list) else []


def _can_shrink(answer: Row, key: _Bucket) -> bool:
    if key is _Bucket.MIGRATION_CANDIDATES_SITES:
        cands = answer.get("migration_candidates")
        return isinstance(cands, list) and bool(cands)
    minimum = 1 if key is _Bucket.OBSERVED_ACCESSES else 0
    return len(_bucket_items(answer, key)) > minimum


def _shrink_priority(answer: Row, key: _Bucket) -> tuple[bool, int]:
    # Only the first page carries the grant. Keep it with the first site when both fit.
    items = _bucket_items(answer, key)
    if key is _Bucket.MIGRATION_CANDIDATES_SITES:
        return True, len(json.dumps(answer.get("migration_candidates", [])).encode())
    return key is not _Bucket.CONTRACT_GRANTS or len(items) > 1, len(json.dumps(items).encode())


def _shrink_bucket(answer: Row, key: _Bucket) -> bool:
    if key is _Bucket.MIGRATION_CANDIDATES_SITES:
        cands = answer.get("migration_candidates")
        if not isinstance(cands, list) or not cands:
            return False
        first = cands[0]
        sites = first.get("observed_sites") if isinstance(first, dict) else None
        if isinstance(sites, list) and sites:
            nxt = sites[: len(sites) // 2] if len(sites) > 1 else []
            answer["migration_candidates"] = [dict(first, observed_sites=nxt), *cands[1:]]
        else:
            answer["migration_candidates"] = []
        return True
    items = _bucket_items(answer, key)
    if key is _Bucket.OBSERVED_ACCESSES:
        if len(items) <= 1:
            return False
        answer[key.value] = items[: max(1, len(items) // 2)]
        return True
    if not items:
        return False
    answer[key.value] = items[: len(items) // 2] if len(items) > 1 else []
    return True


def _boundary_for_drawn(base_boundary: Row | None, drawn: int) -> Row | None:
    if base_boundary is None:
        return None
    outside = base_boundary.get("outside_view_relationships")
    if isinstance(outside, int) and not isinstance(outside, bool):
        return dict(base_boundary, outside_view_relationships=max(0, outside - drawn))
    return base_boundary


def _build_drilldown(
    answer: Row,
    *,
    initial_totals: dict[_Bucket, int],
    total_accesses: int,
    shown_accesses: int,
    next_cursor: str | None,
    scope_params: Row,
    continuation: bool,
) -> Row:
    review_args: Row = {k: v for k, v in scope_params.items() if v not in ("", False, None)}
    pair_args: Row = {
        k: v
        for k in ("consumer", "provider", "component")
        if isinstance(v := scope_params.get(k), str) and v
    }
    drilldown: Row = {}
    if next_cursor is not None or shown_accesses < initial_totals[_Bucket.OBSERVED_ACCESSES]:
        drilldown["observed_accesses"] = {
            "returned": shown_accesses,
            "total": total_accesses,
            "operation": "relationship_review",
            "args": review_args | ({"cursor": next_cursor} if next_cursor else {}),
        }
    for key, op, args in (
        (_Bucket.FINDINGS, "findings", pair_args),
        (_Bucket.COVERAGE_GAPS, "unknowns", {}),
        (_Bucket.CONTRACT_GRANTS, "contract_read", {}),
        (
            _Bucket.PROVIDER_PUBLIC_MODULES,
            "contract_read",
            {"component": scope_params.get("provider")},
        ),
        (_Bucket.DESIGN_INTENT, "contract_read", {}),
        (_Bucket.DEPENDENCY_RULES, "contract_read", {}),
        (_Bucket.PLANNED_DECLARATIONS, "contract_read", {}),
        (_Bucket.INTERFACE_IMPLEMENTATIONS, "contract_read", {}),
    ):
        init_n = initial_totals[key]
        cur_n = len(_bucket_items(answer, key))
        if cur_n < init_n:
            entry: Row = {"returned": cur_n, "total": init_n, "operation": op, "args": args}
            if key is _Bucket.DEPENDENCY_RULES:
                entry["note"] = "Read rules for the stored verdict of each declaration."
            if key is _Bucket.INTERFACE_IMPLEMENTATIONS:
                entry["note"] = (
                    "Read the contract for operation names; query relationship_review with "
                    "provider and interface_operation for each exact definition evidence."
                )
            if key is _Bucket.PROVIDER_PUBLIC_MODULES:
                entry["note"] = (
                    "Observed module status is on the first page. Repeat the query without cursor."
                    if continuation
                    else "The contract does not include observed module status."
                )
                if continuation:
                    entry["limitation"] = (
                        "The first page can also omit module status under the response size limit."
                    )
            drilldown[key.value] = entry
    unres_init = initial_totals[_Bucket.UNRESOLVED_SITES]
    unres_cur = len(_bucket_items(answer, _Bucket.UNRESOLVED_SITES))
    if unres_cur < unres_init:
        drilldown["unresolved_sites"] = {
            "returned": unres_cur,
            "total": unres_init,
            "operation": "relationship_review" if next_cursor else "relations",
            "args": (review_args | {"cursor": next_cursor}) if next_cursor else {"kind": "call"},
        }
    known_init = initial_totals[_Bucket.KNOWN_TARGETS]
    known_cur = len(_bucket_items(answer, _Bucket.KNOWN_TARGETS))
    if known_cur < known_init:
        drilldown["known_targets"] = {
            "returned": known_cur,
            "total": known_init,
            "operation": "relations",
            "args": {"kind": "import"},
        }
    cand_init = initial_totals[_Bucket.MIGRATION_CANDIDATES_SITES]
    if cand_init > 0:
        cand_cur = len(_bucket_items(answer, _Bucket.MIGRATION_CANDIDATES_SITES))
        if cand_cur < cand_init:
            drilldown["migration_candidates"] = {
                "returned": cand_cur,
                "total": cand_init,
                "operation": "relationship_review" if next_cursor else "contract_read",
                "args": (review_args | {"cursor": next_cursor}) if next_cursor else {},
            }
    return drilldown


def _refresh_metadata(
    answer: Row,
    *,
    has_scan: bool,
    grant_count: int,
    total: int,
    offset: int,
    scope: str,
    scope_desc: str,
    unres_count: int,
    trimmed: bool,
    base_boundary: Row | None,
    initial_totals: dict[_Bucket, int],
    scope_params: Row,
) -> None:
    shown = len(_bucket_items(answer, _Bucket.OBSERVED_ACCESSES))
    drawn = shown if has_scan else grant_count
    cut = offset + shown < total
    next_cursor = f"{scope}:{offset + shown}" if cut and shown > 0 else None
    answer["component_boundary"] = _boundary_for_drawn(base_boundary, drawn)
    answer["counts"] = {
        "drawn_relationships": drawn,
        "returned_relationships": shown,
        "returned_rows": shown,
        "underlying_sites": total if has_scan else None,
        "omitted_relationships": (total - shown) if has_scan else 0,
        "unresolved_sites": unres_count if has_scan else None,
        "unit": "relationships_and_sites",
        "scope": scope_desc,
    }
    answer["interface_implementations_total"] = (
        initial_totals[_Bucket.INTERFACE_IMPLEMENTATIONS]
        if answer.get("interface_implementations") is not None
        else None
    )
    answer["truncated"] = cut or trimmed
    answer["next_cursor"] = next_cursor
    drilldown = _build_drilldown(
        answer,
        initial_totals=initial_totals,
        total_accesses=total,
        shown_accesses=shown,
        next_cursor=next_cursor,
        scope_params=scope_params,
        continuation=offset > 0,
    )
    if drilldown:
        answer["drilldown"] = drilldown
    else:
        answer.pop("drilldown", None)


def grant_declaration_index(grants: list[Row]) -> dict[tuple[str, str, str], str]:
    """Index grant IDs by `(consumer, provider, declaration)` without evaluating selectors."""
    return {
        (
            str(g.get("consumer") or ""),
            str(g.get("provider") or ""),
            str(g.get("declaration") or ""),
        ): str(g["id"])
        for g in grants
        if g.get("lifecycle") != "planned" and g.get("declaration")
    }


def project_conformance_site(
    site: Row,
    ac: Row | None,
    grant_by_decl: Mapping[tuple[str, str, str], str],
    mgaps: list[str],
) -> tuple[str, Row]:
    """Project Core's authoritative access conformance row onto an observed site."""
    if ac is not None:
        if ac.get("verdict") == COVERED:
            src = str(site.get("source_component") or "")
            dst = str(site.get("target_component") or "")
            decl = ac.get("contract_declaration")
            gid = grant_by_decl.get((src, dst, str(decl or "")))
            return COVERED, site | dict(
                condition=COVERED,
                grant_id=gid,
                contract_declaration=decl,
                granted_operation=ac.get("granted_operation"),
            )
        msg = str(ac.get("reason") or "Conformance is not proven by Eval.")
        return UNDECIDED, site | {"condition": UNDECIDED, "gap_ids": mgaps, "reason": msg}
    msg = (
        "This access stays inside one component. Eval supplied no cross-component grant proof."
        if site["source_component"] and site["source_component"] == site["target_component"]
        else "No authoritative Eval access conformance proof covers this binding."
    )
    return UNDECIDED, site | {"condition": UNDECIDED, "gap_ids": mgaps, "reason": msg}


@dataclass(frozen=True)
class AccessConformanceIndex:
    """Keep scoped fact matches separate from evidence matches."""

    by_fact: dict[tuple[str, str, str], list[Row]]
    by_evidence: dict[tuple[str, str], list[Row]]


def load_access_conformance(
    db: sqlite3.Connection,
    consumer: str,
    provider: str,
    component: str,
    direction: Direction | None,
    scope_only: bool,
) -> list[Row]:
    """Load Core-published `access_conformance` rows relevant to the review scope."""
    if not has_table(db, "access_conformance"):
        return []
    clauses, params = scope_clauses(
        consumer,
        provider,
        component,
        direction,
        scope_only,
        "source_component",
        "target_component",
        "(source_component=? OR target_component=?)",
    )
    where = " AND ".join(clauses) if clauses else "1=1"
    if provider or (component and direction is Direction.INBOUND and not scope_only):
        # Retain unbound evidence for conservative matching without assigning it to the provider.
        unresolved = "target_component=''"
        if consumer:
            unresolved += " AND source_component=?"
            params.append(consumer)
        where = f"({where}) OR ({unresolved})"
    rows = db.execute(
        "SELECT rule, source_component, target_component, verdict, fact_id, "
        "observed_binding, contract_declaration, granted_operation, reason, evidence_json "
        f"FROM access_conformance WHERE {where}",
        params,
    )
    return [
        {
            "rule": rule,
            "source_component": src,
            "target_component": dst,
            "verdict": verdict,
            "fact_id": fact_id,
            "observed_binding": binding,
            "contract_declaration": declaration,
            "granted_operation": granted_op,
            "reason": reason,
            "evidence": json.loads(ev_json or "[]"),
        }
        for rule, src, dst, verdict, fact_id, binding, declaration, granted_op, reason, ev_json in rows
    ]


def build_access_conformance_index(rows: list[Row]) -> AccessConformanceIndex:
    """Index Core-published `access_conformance` rows by scoped fact and evidence IDs."""
    index = AccessConformanceIndex({}, {})
    for row in rows:
        src = str(row.get("source_component") or "")
        dst = str(row.get("target_component") or "")
        if isinstance(fid := row.get("fact_id"), str) and fid:
            index.by_fact.setdefault((src, dst, fid), []).append(row)
            continue
        for eid in str_list(row.get("evidence")):
            index.by_evidence.setdefault((eid, src), []).append(row)
    return index


def match_access_conformance(site: Row, index: AccessConformanceIndex) -> Row | None:
    """Return Core's authoritative conformance row for `site` (`undecided` beats `covered`)."""
    src = str(site.get("source_component") or "")
    dst = str(site.get("target_component") or "")
    matches: list[Row] = []
    if isinstance(fid := site.get("fact_id"), str) and fid:
        matches.extend(index.by_fact.get((src, dst, fid), ()))
    for eid in () if site.get("kind") == WRITTEN_ACCESS else str_list(site.get("evidence_ids")):
        for row in index.by_evidence.get((eid, src), ()):
            r_dst = str(row.get("target_component") or "")
            if row.get("verdict") == UNDECIDED:
                if not r_dst or r_dst == dst:
                    matches.append(row)
            elif r_dst == dst and (binding := site.get("binding")):
                if row.get("observed_binding") == binding:
                    matches.append(row)
    if not matches:
        return None
    for row in matches:
        if row.get("verdict") == UNDECIDED:
            return row
    for row in matches:
        if row.get("verdict") == COVERED:
            return row
    return matches[0]


@dataclass(frozen=True)
class FindingIndex:
    """Findings indexed by component pair and site identity."""

    entries: tuple[Row, ...]
    by_fact: dict[tuple[str, str, str], list[int]]
    by_evidence: dict[tuple[str, str, str], list[int]]


def build_finding_index(findings: list[Row]) -> FindingIndex:
    """Index Eval findings once per scoped review call."""
    by_fact: dict[tuple[str, str, str], list[int]] = {}
    by_evidence: dict[tuple[str, str, str], list[int]] = {}
    for idx, finding in enumerate(findings):
        src, dst = finding.get("source_component"), finding.get("target_component")
        if not isinstance(src, str) or not src or not isinstance(dst, str) or not dst:
            continue
        fact_ids = str_list(finding.get("fact_ids"))
        for fact_id in fact_ids:
            by_fact.setdefault((src, dst, fact_id), []).append(idx)
        if finding.get("fact_ids") is None:
            for evidence in str_list(finding.get("evidence")):
                by_evidence.setdefault((src, dst, evidence), []).append(idx)
    return FindingIndex(tuple(findings), by_fact, by_evidence)


def match_indexed_findings(site: Row, index: FindingIndex) -> list[Row]:
    """Match only findings that identify this access site."""
    src, dst = site.get("source_component"), site.get("target_component")
    if not isinstance(src, str) or not src or not isinstance(dst, str) or not dst:
        return []
    hits: set[int] = set()
    fact_id = site.get("fact_id")
    if isinstance(fact_id, str) and fact_id:
        hits.update(index.by_fact.get((src, dst, fact_id), ()))
    binding = site.get("binding")
    if site.get("kind") != WRITTEN_ACCESS and isinstance(binding, str) and binding:
        for evidence in str_list(site.get("evidence_ids")):
            for idx in index.by_evidence.get((src, dst, evidence), ()):
                if index.entries[idx].get("observed_binding") == binding:
                    hits.add(idx)
    return [index.entries[idx] for idx in sorted(hits)]


def fit_review_answer(
    answer: Row,
    *,
    has_scan: bool,
    grant_count: int,
    total: int,
    offset: int,
    scope: str,
    scope_desc: str,
    unres_count: int,
    boundary_for: Callable[[int], Row | None],
    scope_params: Row | None = None,
) -> Row:
    """Fit all variable-length collections in a review reply within `ANSWER_BYTES`."""
    # Component boundary depends on `drawn` only via `outside_view_relationships`; fetch once.
    base_boundary = boundary_for(0)
    params = scope_params or {}
    initial_totals: dict[_Bucket, int] = {
        key: len(_bucket_items(answer, key)) for key in (*_PRIMARY_BUCKETS, *_FALLBACK_BUCKETS)
    }
    if answer.get("compact"):
        # Compact pages attach matched findings to sites. Keep a route to the rest.
        count = answer.get("finding_count")
        if isinstance(count, int) and count != answer.get("matched_finding_count"):
            initial_totals[_Bucket.FINDINGS] = count
        if isinstance(gaps := answer.get("coverage_gap_count"), int):
            initial_totals[_Bucket.COVERAGE_GAPS] = gaps
    trimmed = False
    if offset:
        for key in _FALLBACK_BUCKETS:
            if _bucket_items(answer, key):
                answer[key.value] = []
                if (
                    key is _Bucket.INTERFACE_IMPLEMENTATIONS
                    and "interface_operation_status" in answer
                ):
                    answer["interface_operation_status"] = "omitted"
                trimmed = True
    _refresh_metadata(
        answer,
        has_scan=has_scan,
        grant_count=grant_count,
        total=total,
        offset=offset,
        scope=scope,
        scope_desc=scope_desc,
        unres_count=unres_count,
        trimmed=trimmed,
        base_boundary=base_boundary,
        initial_totals=initial_totals,
        scope_params=params,
    )
    while len(json.dumps(answer).encode()) > ANSWER_BYTES:
        candidates = [k for k in (*_PRIMARY_BUCKETS, *_FALLBACK_BUCKETS) if _can_shrink(answer, k)]
        if not candidates:
            break
        if not _shrink_bucket(answer, max(candidates, key=lambda k: _shrink_priority(answer, k))):
            break
        trimmed = True
        _refresh_metadata(
            answer,
            has_scan=has_scan,
            grant_count=grant_count,
            total=total,
            offset=offset,
            scope=scope,
            scope_desc=scope_desc,
            unres_count=unres_count,
            trimmed=trimmed,
            base_boundary=base_boundary,
            initial_totals=initial_totals,
            scope_params=params,
        )
    return bounded(answer)
