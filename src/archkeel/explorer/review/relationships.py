# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Bounded, scoped architectural relationship review over pinned Explorer snapshots."""

from __future__ import annotations

import json
import re
import sqlite3
from collections.abc import Mapping
from dataclasses import dataclass
from pathlib import Path

from ..map.relations import collect_grants, collect_planned, component_boundary, scope_clauses
from ..records.filters import bool_arg, number_arg, text_arg
from ..records.locations import Direction, Row
from ..records.ownership import component_catalog
from ..records.pages import cursor_scope, parse_cursor
from ..records.rows import ArtifactKind, has_table
from ..snapshot.store import SnapshotIdentity
from ..verification.finding import present_finding, str_list
from ..verification.results import scoped_gaps
from .budget import (
    AccessConformanceIndex,
    build_access_conformance_index,
    build_finding_index,
    fit_review_answer,
    grant_declaration_index,
    load_access_conformance,
    match_access_conformance,
    match_indexed_findings,
    project_conformance_site,
)
from .engineering import EngineeringPages
from .identity import review_identity
from .sites import (
    WRITTEN_ACCESS,
    ReviewSites,
    _collect_sites,
    _interface_evidence,
    _written_accesses,
)
from .unit_counts import UnitCounts, review_coverage_summary, review_unit_counts

_CANDIDATE_SITE_KEYS = ("relation_id", "binding", "symbol", "condition", "evidence_id", "locations")


def _evidence_keys(row: Row) -> set[tuple[str | None, str]]:
    part = row.get("part")
    scope = part if isinstance(part, str) else None
    return {(scope, eid) for eid in str_list(row.get("evidence_ids"))}


def _classify_sites(
    sites: list[Row],
    grants: list[Row],
    findings: list[Row],
    gaps: list[Row],
    is_verified: bool,
    planned_count: int,
    ac_index: AccessConformanceIndex,
    *,
    compact: bool = False,
) -> tuple[list[Row], list[Row], set[str], dict[str, int]]:
    gap_by_ev: dict[tuple[str | None, str], list[str]] = {}
    for gap in gaps:
        gid = str(gap.get("fact_id") or gap.get("gap_row_id") or "")
        for eid in _evidence_keys(gap):
            gap_by_ev.setdefault(eid, []).append(gid)
    grant_by_decl = grant_declaration_index(grants)
    classified: list[Row] = []
    unresolved: list[Row] = []
    known_targets: set[str] = set()
    finding_index = build_finding_index(findings)
    counts = {"covered": 0, "uncovered": 0, "planned_unobserved": planned_count, "undecided": 0}
    for site in sites:
        res = str(site["resolution"])
        is_unres = res in {"unresolved", "unknown", "candidate"} or (
            site["target_module"] is None and site["kind"] != WRITTEN_ACCESS
        )
        mgaps = sorted({gid for eid in _evidence_keys(site) for gid in gap_by_ev.get(eid, [])})
        if not is_unres and isinstance(tmod := site.get("target_module"), str) and tmod:
            known_targets.add(tmod)
        mf = match_indexed_findings(site, finding_index) if is_verified else []
        ac = match_access_conformance(site, ac_index) if is_verified else None
        if is_unres:
            mf = [f for f in mf if site.get("fact_id") in str_list(f.get("fact_ids"))]
        exact_ac = (
            ac is not None
            and site.get("fact_id") is not None
            and (site["fact_id"] == ac.get("fact_id"))
        )
        if not is_verified or (is_unres and not mf and not exact_ac):
            reason = site.get("reason") or (
                "No contract verdict in discovery snapshot."
                if not is_verified
                else "unresolved reference"
            )
            entry = site | {"condition": "undecided", "gap_ids": mgaps, "reason": reason}
            counts["undecided"] += 1
        elif mf:
            counts["uncovered"] += 1
            entry = site | dict(condition="uncovered", finding_ids=[f.get("id") for f in mf])
            if compact:
                entry["findings"] = [
                    {k: f.get(k) for k in ("id", "rule", "cause", "contract_declaration")}
                    for f in mf
                ]
            else:
                entry.update(
                    rules=sorted({str(f.get("rule")) for f in mf}),
                    causes=sorted({str(f.get("cause") or "") for f in mf}),
                    contract_declarations=[d for f in mf if (d := f.get("contract_declaration"))],
                )
        elif mgaps:
            counts["undecided"] += 1
            reason = "Site has relevant coverage gaps; conformance is not proven by Eval."
            entry = site | {"condition": "undecided", "gap_ids": mgaps, "reason": reason}
        else:
            cond, entry = project_conformance_site(site, ac, grant_by_decl, mgaps)
            counts[cond] += 1
        classified.append(entry)
        if is_unres and entry["condition"] == "undecided":
            unresolved.append(entry)
    return classified, unresolved, known_targets, counts


def _migration_candidates(planned: list[Row], classified: list[Row], limit: int) -> list[Row]:
    if not planned or not classified:
        return []
    return [
        {
            "kind": "indirect_migration_candidate",
            "equivalence_inferred": False,
            "planned_declarations": [
                {k: p[k] for k in ("declaration", "binding", "operation", "condition")}
                for p in planned
            ],
            "observed_sites": [{k: s[k] for k in _CANDIDATE_SITE_KEYS} for s in classified[:limit]],
            "note": (
                "Observed access sites coexist with unobserved planned declarations in scope; "
                "surfaced for human review without inferring semantic equivalence."
            ),
        }
    ]


def _enforcement_scope(
    db: sqlite3.Connection, docs: dict[str, Row], selected: tuple[str, ...]
) -> Row:
    """Keep scoped prose separate from the contract-wide dependency selectors and Eval results."""
    focus = [key.removeprefix("component:") for key in selected if key]
    if not docs or not focus:
        return {}
    intent = [
        {
            "component": key,
            **{k: doc[k] for k in ("responsibilities", "forbidden_responsibilities") if k in doc},
        }
        for key in dict.fromkeys(focus)
        if (doc := docs.get(key)) is not None
    ]
    statuses = dict(db.execute("SELECT id,status FROM rule_verdict"))
    selectors: list[Row] = []
    for doc in docs.values():
        rules = doc.get("rules")
        if not isinstance(rules, list):
            continue
        for rule in rules:
            if isinstance(rule, dict) and rule.get("kind") == "forbidden_dependency":
                selectors.append({**rule, "status": statuses.get(rule.get("id"))})
    return {
        "design_intent": intent,
        "dependency_rules": selectors,
        "enforcement_scope": (
            "Responsibilities express intent. No automatic link connects prose to a rule. "
            "Dependency rules list contract-wide import constraints. They do not prove runtime "
            "effects. Check granted_operation on each access for the exact port."
        ),
    }


@dataclass(frozen=True)
class _ReviewScope:
    consumer: str
    provider: str
    component: str
    direction: Direction | None
    scope_only: bool
    interface_operation: str
    definition: str
    compact: bool
    imports_only: bool

    @property
    def direction_label(self) -> str:
        return (
            self.direction.value
            if self.direction is not None
            else (Direction.BOTH.value if self.component else "")
        )


def _scoped_findings(
    db: sqlite3.Connection,
    selection: _ReviewScope,
) -> list[Row]:
    """Query indexed `violation` rows matching the requested review scope."""
    if not has_table(db, "violation"):
        return []
    clauses, params = scope_clauses(
        selection.consumer,
        selection.provider,
        selection.component,
        selection.direction,
        selection.scope_only,
        "source_component",
        "target_component",
        "EXISTS (SELECT 1 FROM json_each(body_json,'$.components') WHERE value=?)",
    )
    where = " AND ".join(clauses) if clauses else "1=1"
    rows = db.execute(
        f"SELECT body_json FROM violation WHERE {where} ORDER BY id", params
    ).fetchall()
    parsed = [json.loads(raw) for (raw,) in rows]
    if selection.compact:
        # Site locations already have the snapshot source references.
        return parsed
    element_cache: dict[tuple[str, str], str | None] = {}
    return [present_finding(db, item, cache=element_cache) for item in parsed]


def _compact_access(site: Row) -> Row:
    """Omit duplicate fields. Keep the exact finding in place of its ID alone."""
    result = {key: value for key, value in site.items() if value is not None}
    result.pop("finding_ids", None)
    result.pop("evidence_id", None)
    return result


def _review_scope_data(
    db: sqlite3.Connection,
    identity: Row,
    docs: dict[str, Row],
    selection: _ReviewScope,
    limit: int,
) -> tuple[Row, list[Row], dict[str, list[str]], UnitCounts]:
    """Collect declarations, sites, findings, gaps and classifications for one scope."""
    consumer, provider, component = selection.consumer, selection.provider, selection.component
    direction, scope_only = selection.direction, selection.scope_only
    has_scan = identity["verification_mode"] != ArtifactKind.TARGET
    is_verified = bool(identity["verification_evidence_present"])
    comp_names, comp_ids_by_name, comp_bodies = component_catalog(db)
    missing = []
    for role, name in (("consumer", consumer), ("provider", provider), ("component", component)):
        if name and name not in comp_ids_by_name:
            if name not in docs:
                raise ValueError(f"unknown {role} in this snapshot: {name}")
            missing.append(name)
    grants = collect_grants(db, docs, consumer, provider, component, direction, scope_only)
    planned = collect_planned(
        db, comp_bodies, docs, grants, consumer, provider, component, direction, has_scan
    )
    scope_tup = (consumer, provider, component, direction, scope_only)
    findings = _scoped_findings(db, selection) if is_verified else []
    scope_sites = (
        _collect_sites(db, comp_names, comp_ids_by_name, *scope_tup, components=comp_bodies)
        if has_scan
        else ReviewSites([], {}, None)
    )
    ac_rows = load_access_conformance(db, *scope_tup) if is_verified else []
    sites = scope_sites.accesses
    imports: list[Row] = []
    if scope_sites.rust or ac_rows or findings:
        sites, imports = _written_accesses(db, scope_sites, ac_rows, findings)
    ev_ids = {eid for site in sites for eid in _evidence_keys(site)}
    selected = {component, consumer, provider} - {""}
    gaps, unattributed = (
        scoped_gaps(db, ev_ids, scope_sites.subject_owners, selected or None)
        if is_verified
        else ([], None)
    )
    index = build_access_conformance_index(ac_rows)
    classified, unresolved_sites, known_targets, cond_counts = _classify_sites(
        sites, grants, findings, gaps, is_verified, len(planned), index, compact=selection.compact
    )
    targets = (
        {provider}
        if provider
        else {component}
        if component and direction is not Direction.OUTBOUND
        else set()
    )
    if not targets:
        targets = {str(g["provider"]) for g in grants if g.get("provider")}
    base: Row = (
        identity
        | (
            {}
            if selection.compact
            else _enforcement_scope(db, docs, (component, consumer, provider))
        )
        | dict(
            consumer=consumer,
            provider=provider,
            component=component,
            direction=selection.direction_label,
            missing_topology_components=missing,
            scope_only=scope_only,
            contract_grants=grants,
            planned_declarations=planned,
            interface_implementations=(
                _interface_evidence(
                    db,
                    docs,
                    comp_bodies,
                    targets=targets if targets or consumer or component else None,
                    has_scan=has_scan,
                    operation=selection.interface_operation,
                    definition_id=selection.definition,
                    sites=classified,
                )
                if (not selection.compact or selection.interface_operation or selection.definition)
                and docs
                and (not provider or (provider in docs and f"component:{provider}" in comp_bodies))
                else None
            ),
            unresolved_sites=unresolved_sites,
            coverage_gap_count=len(gaps) if is_verified else None,
            unattributed_gap_count=unattributed,
            condition_counts=cond_counts,
            import_observations=len(imports),
            imports_only=selection.imports_only,
        )
    )
    if selection.compact:
        matched = {fid for site in classified for fid in str_list(site.get("finding_ids"))}
        base.update(
            compact=True,
            finding_count=len(findings) if is_verified else None,
            matched_finding_count=len(matched) if is_verified else None,
        )
        if provider:
            public = comp_bodies.get(f"component:{provider}", {}).get("public")
            observed = scope_sites.provider_modules
            base["provider_public_modules"] = (
                [
                    {"name": name, "observed": name in observed if observed is not None else None}
                    for name in str_list(public)
                ]
                if isinstance(public, list)
                else None
            )
    else:
        base.update(
            migration_candidates=_migration_candidates(planned, classified, limit),
            known_targets=sorted(known_targets),
            coverage_gaps=gaps,
            findings=findings,
        )
    units = review_unit_counts(sites, imports, has_scan=has_scan, grant_count=len(grants), db=db)
    if selection.imports_only:
        classified = [
            site
            | dict(
                condition="undecided",
                reason="Import observation only. Eval counts written accesses.",
            )
            for site in imports
        ]
    return base, classified, comp_ids_by_name, units


def _selector(args: Row, role: str) -> str:
    value = text_arg(args, role, "")
    prefix = "component:"
    if value == prefix or value.startswith(prefix + prefix):
        raise ValueError(f"unknown {role} in this snapshot")
    return value.removeprefix(prefix)


def relationship_review(
    db: sqlite3.Connection,
    root: Path,
    args: Row,
    snap: str,
    current: SnapshotIdentity | None,
    digests: Mapping[str, str] | None,
    *,
    kind: str,
    coverage: Row | None,
    pages: EngineeringPages,
    budget: int,
) -> Row:
    """Compare the selected declared grants with their observed access sites."""
    consumer, provider = _selector(args, "consumer"), _selector(args, "provider")
    component, raw_direction = _selector(args, "component"), text_arg(args, "direction", "")
    try:
        direction = Direction(raw_direction) if raw_direction else None
    except ValueError:
        raise ValueError("invalid direction: expected '', 'both', 'in', or 'out'") from None
    scope_only, cursor = bool_arg(args, "scope_only"), text_arg(args, "cursor", "")
    interface_operation = text_arg(args, "interface_operation", "")
    if interface_operation and (
        not provider
        or not re.fullmatch(r"[a-z0-9][a-z0-9_-]*\.[A-Za-z_][A-Za-z0-9_]*", interface_operation)
    ):
        raise ValueError("interface_operation requires provider and interface.operation")
    if (definition := text_arg(args, "definition", "")) and not provider:
        raise ValueError("definition requires provider")
    limit = number_arg(args, "limit", 50, 200)
    compact = bool_arg(args, "compact")
    imports_only = bool_arg(args, "imports_only")
    selection = _ReviewScope(
        consumer,
        provider,
        component,
        direction,
        scope_only,
        interface_operation,
        definition,
        compact,
        imports_only,
    )
    dir_label = selection.direction_label
    scope = cursor_scope(
        snap,
        consumer,
        provider,
        component,
        dir_label,
        scope_only,
        interface_operation,
        definition,
        compact,
        imports_only,
    )
    selected = bool(component or consumer or provider)
    identity, docs = review_identity(
        db, root, snap, kind, current, digests, selected=selected, revision=pages.revision(db)
    )
    base, classified, comp_ids_by_name, units = _review_scope_data(
        db, identity, docs, selection, limit
    )
    base["coverage"] = review_coverage_summary(coverage)
    if interface_operation:
        implementations = base["interface_implementations"]
        base["interface_operation_status"] = (
            "unavailable"
            if implementations is None
            else "matched"
            if implementations
            else "not_published"
        )
    has_scan = base["verification_mode"] != "target"
    grant_count = len(base["contract_grants"]) if isinstance(base["contract_grants"], list) else 0
    unres_count = len(base["unresolved_sites"]) if isinstance(base["unresolved_sites"], list) else 0
    total = len(classified)
    offset = parse_cursor(cursor, scope, total, "review")
    if consumer and provider:
        scope_desc = f"pair:{consumer}->{provider}"
    elif component:
        scope_desc = f"component:{component}:{dir_label}"
    elif consumer:
        scope_desc = f"consumer:{consumer}"
    else:
        scope_desc = f"provider:{provider}" if provider else "system"
    initial_limit = min(limit, max(0, total - offset))
    page = classified[offset : offset + initial_limit]
    if compact:
        base.pop("unresolved_sites")
        page = [_compact_access(site) for site in page]
    answer: Row = base | {"observed_accesses": page}
    return fit_review_answer(
        answer,
        budget=budget,
        has_scan=has_scan,
        grant_count=grant_count,
        total=total,
        offset=offset,
        scope=scope,
        scope_desc=scope_desc,
        unres_count=unres_count,
        boundary_for=lambda drawn: component_boundary(
            db, comp_ids_by_name, component, has_scan, drawn
        ),
        scope_params={
            "consumer": consumer,
            "provider": provider,
            "component": component,
            "direction": raw_direction,
            "scope_only": scope_only,
            "interface_operation": interface_operation,
            "definition": definition,
            "compact": compact,
            "imports_only": imports_only,
        },
        units=units,
    )
