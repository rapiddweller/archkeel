# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Bounded, scoped architectural relationship review over pinned Explorer snapshots."""

from __future__ import annotations

import json
import re
import sqlite3
from collections.abc import Mapping
from pathlib import Path

from .explorer.snapshot.store import SnapshotIdentity
from .explorer_finding import _cursor_scope, _is_sha256_text, _parse_cursor, _str_list
from .explorer_map_relations import _collect_grants, _collect_planned, _component_boundary
from .explorer_records import _artifact, _component_catalog, _declared_docs
from .explorer_review_budget import (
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
from .explorer_review_sites import _collect_sites, _interface_evidence
from .explorer_source import Row, _number, _text
from .explorer_verdict import (
    _file_matches,
    _freshness,
    _has_table,
    _is_contract_path,
    _scoped_findings,
)
from .explorer_verification import _scoped_gaps

_MISSING = {
    "target": (
        "Target snapshot holds declared contract intent without a source scan or verification "
        "verdict; no observed accesses or rule verdicts exist."
    ),
    "discovery": (
        "Discovery snapshot holds observed source facts without a contract verdict; "
        "rule verdicts and contract compliance are unavailable."
    ),
}
_INTEGRITY_NOTE = (
    "Snapshot completed schema and identity checks on open; "
    "stored SQLite contents are not cryptographically signed."
)
_CANDIDATE_SITE_KEYS = ("relation_id", "binding", "symbol", "condition", "evidence_id", "locations")


def _live_contract(root: Path) -> tuple[str | None, dict[str, Row]]:
    try:
        from .cli.core_binary import locate_core
        from .cli.core_contract import read_tree
        from .cli.core_frame import CoreError

        tree = read_tree(root, locate_core())
    except (CoreError, OSError, ValueError):
        return None, {}
    rev = tree.get("architecture_revision")
    if tree.get("issues") != [] or not _is_sha256_text(rev):
        return None, {}
    raw_docs = tree.get("documents")
    if not isinstance(raw_docs, dict) or not raw_docs:
        return None, {}
    docs: dict[str, Row] = {}
    for doc in raw_docs.values():
        if not isinstance(doc, dict) or not isinstance(cid := doc.get("id"), str) or not cid:
            return None, {}
        if cid in docs:
            return None, {}
        docs[cid] = doc
    assert isinstance(rev, str)
    return rev, docs


def _review_identity(
    db: sqlite3.Connection,
    root: Path,
    snap: str,
    current: SnapshotIdentity | None,
    digests: Mapping[str, str] | None,
) -> tuple[Row, Row, dict[str, Row] | None]:
    kind = str(_artifact(db).get("kind") or "verification")
    freshness = _freshness(db, root, current, digests)
    snap_row = db.execute(
        "SELECT revision,contract,source FROM snapshot WHERE complete=1"
    ).fetchone()
    frame_rev = frame_head = frame_mode = None
    if _has_table(db, "frame") and (
        row := db.execute(
            "SELECT json_extract(document,'$.verification.revision.contract_revision'),"
            "json_extract(document,'$.verification.revision.git_head'),"
            "json_extract(document,'$.verification.mode') FROM frame"
        ).fetchone()
    ):
        frame_rev, frame_head, frame_mode = (v if isinstance(v, str) else None for v in row[:3])
    verified = kind == "verification"
    evaluated_rev = frame_rev if verified else None
    live_rev: str | None = None
    live_docs: dict[str, Row] | None = None
    if kind == "target" and _has_table(db, "contract_revision"):
        if (
            crow := db.execute("SELECT digest,files FROM contract_revision").fetchone()
        ) is not None:
            files = json.loads(crow[1]) if isinstance(crow[1], str) else {}
            ok = isinstance(files, dict) and all(
                isinstance(p, str) and isinstance(d, str) and _file_matches(root, p, d, digests)
                for p, d in files.items()
            )
            live_rev, live_docs = (str(crow[0]), None) if ok else _live_contract(root)
    elif verified and freshness["freshness"] == "fresh":
        live_rev = evaluated_rev
    elif verified and freshness["freshness"] == "stale":
        sql = (
            "SELECT path,digest FROM source WHERE path='archkeel.toml' "
            "OR path='.archkeel.json' OR path LIKE '%/.archkeel.json'"
        )
        rows = db.execute(sql).fetchall() if _has_table(db, "source") else []
        saved = {str(p) for p, _ in rows}
        disk = {p for p in digests if _is_contract_path(p)} if digests is not None else None
        unchanged = (
            bool(rows)
            and disk == saved
            and all(_file_matches(root, str(p), str(d), digests) for p, d in rows if d)
        )
        live_rev, live_docs = (evaluated_rev, None) if unchanged else _live_contract(root)
    raw_src = snap_row[2] if snap_row else None
    identity: Row = {
        "snapshot": snap,
        "snapshot_id": snap,
        "verification_mode": kind if not verified else (frame_mode or "verification"),
        "verification_evidence_present": verified,
        "missing_verification_evidence": _MISSING.get(kind),
        "live_contract_revision": live_rev,
        "evaluated_contract_revision": evaluated_rev,
        "source_commit": None
        if kind == "target"
        else (frame_head or (snap_row[0] if snap_row else None)),
        "source_digest": raw_src if kind != "target" and _is_sha256_text(raw_src) else None,
        "input_freshness": freshness["freshness"],
        "stored_integrity": "not_verified",
        "stored_integrity_reason": _INTEGRITY_NOTE,
    }
    return identity, freshness, live_docs


def _classify_sites(
    sites: list[Row],
    grants: list[Row],
    findings: list[Row],
    gaps: list[Row],
    is_verified: bool,
    planned_count: int,
    ac_index: AccessConformanceIndex,
) -> tuple[list[Row], list[Row], set[str], dict[str, int]]:
    gap_by_ev: dict[str, list[str]] = {}
    for gap in gaps:
        gid = str(gap.get("fact_id") or gap.get("gap_row_id") or "")
        for eid in _str_list(gap.get("evidence_ids")):
            gap_by_ev.setdefault(eid, []).append(gid)
    grant_by_decl = grant_declaration_index(grants)
    classified, unresolved, known_targets = list[Row](), list[Row](), set[str]()
    finding_index = build_finding_index(findings)
    counts = {"covered": 0, "uncovered": 0, "planned_unobserved": planned_count, "undecided": 0}
    for site in sites:
        res = str(site["resolution"])
        is_unres = res in {"unresolved", "unknown", "candidate"} or site["target_module"] is None
        mgaps = sorted(
            {gid for eid in _str_list(site["evidence_ids"]) for gid in gap_by_ev.get(eid, [])}
        )
        if not is_unres and isinstance(tmod := site.get("target_module"), str) and tmod:
            known_targets.add(tmod)
        if not is_verified or is_unres:
            reason = site.get("reason") or (
                "No contract verdict in discovery snapshot."
                if not is_verified
                else "unresolved reference"
            )
            entry = site | {"condition": "undecided", "gap_ids": mgaps, "reason": reason}
            counts["undecided"] += 1
            classified.append(entry)
            if is_unres:
                unresolved.append(entry)
        elif mf := match_indexed_findings(site, finding_index):
            counts["uncovered"] += 1
            classified.append(
                site
                | dict(
                    condition="uncovered",
                    finding_ids=[f.get("id") for f in mf],
                    rules=sorted({str(f.get("rule")) for f in mf}),
                    causes=sorted({str(f.get("cause") or "") for f in mf}),
                    contract_declarations=[d for f in mf if (d := f.get("contract_declaration"))],
                )
            )
        elif mgaps:
            counts["undecided"] += 1
            reason = "Site has relevant coverage gaps; conformance is not proven by Eval."
            classified.append(site | {"condition": "undecided", "gap_ids": mgaps, "reason": reason})
        else:
            ac = match_access_conformance(site, ac_index)
            cond, entry = project_conformance_site(site, ac, grant_by_decl, mgaps)
            counts[cond] += 1
            classified.append(entry)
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
    statuses = (
        dict(db.execute("SELECT id,json_extract(body,'$.status') FROM rule_verdict"))
        if _has_table(db, "rule_verdict")
        else {}
    )
    selectors: list[Row] = []
    for doc in docs.values():
        rules = doc.get("rules")
        if not isinstance(rules, list):
            continue
        for rule in rules:
            if isinstance(rule, dict) and rule.get("kind") == "forbidden_dependency":
                selectors.append(
                    {
                        **{
                            k: v
                            for k, v in rule.items()
                            if k not in ("rationale", "provenance", "decided_by")
                        },
                        "status": statuses.get(rule.get("id")),
                    }
                )
    return {
        "design_intent": intent,
        "dependency_rules": selectors,
        "enforcement_scope": (
            "Responsibilities express intent. No automatic link connects prose to a rule. "
            "Dependency rules list contract-wide import constraints. They do not prove runtime "
            "effects. Check granted_operation on each access for the exact port."
        ),
    }


def _review_scope_data(
    db: sqlite3.Connection,
    root: Path,
    snap: str,
    current: SnapshotIdentity | None,
    digests: Mapping[str, str] | None,
    scope_args: tuple[str, str, str, str, str, bool, int],
    interface_operation: str = "",
) -> tuple[Row, list[Row], dict[str, list[str]]]:
    """Collect identity, declarations, sites, findings, gaps, and classifications for a scope."""
    consumer, provider, component, direction, dir_label, scope_only, limit = scope_args
    identity, freshness, live_docs = _review_identity(db, root, snap, current, digests)
    has_scan = identity["verification_mode"] != "target"
    is_verified = bool(identity["verification_evidence_present"])
    comp_names, comp_ids_by_name, comp_bodies = _component_catalog(db)
    docs = _declared_docs(db)
    if not docs and is_verified and (eval_rev := identity.get("evaluated_contract_revision")):
        if live_docs is not None and identity.get("live_contract_revision") == eval_rev:
            docs = live_docs
        elif (
            component
            or consumer
            or provider
            or db.execute("SELECT 1 FROM relation WHERE kind='requires' LIMIT 1").fetchone()
        ) and (
            identity.get("live_contract_revision") == eval_rev
            or (
                freshness["freshness"] == "unknown"
                and ((root / "archkeel.toml").is_file() or (root / ".archkeel.json").is_file())
            )
        ):
            live_rev, fetched = _live_contract(root)
            if live_rev == eval_rev:
                docs = fetched
    grants = _collect_grants(db, docs, consumer, provider, component, direction, scope_only)
    planned = _collect_planned(
        db, comp_bodies, docs, grants, consumer, provider, component, direction, has_scan
    )
    scope_tup = (consumer, provider, component, direction, scope_only)
    findings = _scoped_findings(db, *scope_tup) if is_verified else []
    sites, owned_modules = (
        _collect_sites(db, comp_names, comp_ids_by_name, *scope_tup) if has_scan else ([], set())
    )
    ev_ids = {eid for s in sites for eid in _str_list(s["evidence_ids"])}
    gaps = _scoped_gaps(db, ev_ids, owned_modules, component, consumer) if is_verified else []
    ac_rows = (
        load_access_conformance(db, consumer, provider, component, direction) if is_verified else []
    )
    ac_index = build_access_conformance_index(ac_rows)
    classified, unresolved_sites, known_targets, cond_counts = _classify_sites(
        sites, grants, findings, gaps, is_verified, len(planned), ac_index
    )
    base: Row = (
        identity
        | freshness
        | _enforcement_scope(db, docs, (component, consumer, provider))
        | dict(
            consumer=consumer,
            provider=provider,
            component=component,
            direction=dir_label,
            scope_only=scope_only,
            contract_grants=grants,
            planned_declarations=planned,
            interface_implementations=(
                _interface_evidence(
                    db,
                    docs,
                    comp_bodies,
                    consumer,
                    provider,
                    component,
                    direction,
                    grants,
                    has_scan,
                    interface_operation,
                )
                if docs
                and (
                    not provider
                    or (
                        provider.removeprefix("component:") in docs
                        and any(
                            cid.removeprefix("component:") == provider.removeprefix("component:")
                            for cid in comp_bodies
                        )
                    )
                )
                else None
            ),
            migration_candidates=_migration_candidates(planned, classified, limit),
            known_targets=sorted(known_targets),
            unresolved_sites=unresolved_sites,
            findings=findings,
            coverage_gaps=gaps,
            condition_counts=cond_counts,
        )
    )
    return base, classified, comp_ids_by_name


def _bool_arg(args: Row, name: str) -> bool:
    raw = args.get(name, False)
    if isinstance(raw, bool):
        return raw
    if isinstance(raw, str) and raw.strip().lower() in {"true", "1", "yes"}:
        return True
    if isinstance(raw, str) and raw.strip().lower() in {"", "false", "0", "no"}:
        return False
    raise ValueError(f"invalid {name}: expected boolean")


def _relationship_review(
    db: sqlite3.Connection,
    root: Path,
    args: Row,
    snap: str,
    current: SnapshotIdentity | None,
    digests: Mapping[str, str] | None,
) -> Row:
    consumer, provider = _text(args, "consumer", ""), _text(args, "provider", "")
    component, direction = _text(args, "component", ""), _text(args, "direction", "")
    if direction not in {"", "both", "in", "out"}:
        raise ValueError("invalid direction: expected '', 'both', 'in', or 'out'")
    scope_only, cursor = _bool_arg(args, "scope_only"), _text(args, "cursor", "")
    interface_operation = _text(args, "interface_operation", "")
    if interface_operation and (
        not provider
        or not re.fullmatch(r"[a-z0-9][a-z0-9_-]*\.[A-Za-z_][A-Za-z0-9_]*", interface_operation)
    ):
        raise ValueError("interface_operation requires provider and interface.operation")
    limit, dir_label = _number(args, "limit", 50, 200), direction or ("both" if component else "")
    scope = _cursor_scope(snap, consumer, provider, component, dir_label, scope_only)
    base, classified, comp_ids_by_name = _review_scope_data(
        db,
        root,
        snap,
        current,
        digests,
        (consumer, provider, component, direction, dir_label, scope_only, limit),
        interface_operation,
    )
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
    offset = _parse_cursor(cursor, scope, total, "review")
    scope_desc = (
        f"pair:{consumer}->{provider}"
        if consumer and provider
        else f"component:{component}:{dir_label}"
        if component
        else f"consumer:{consumer}"
        if consumer
        else f"provider:{provider}"
        if provider
        else "system"
    )

    initial_limit = min(limit, max(0, total - offset))
    answer: Row = base | {"observed_accesses": classified[offset : offset + initial_limit]}
    return fit_review_answer(
        answer,
        has_scan=has_scan,
        grant_count=grant_count,
        total=total,
        offset=offset,
        scope=scope,
        scope_desc=scope_desc,
        unres_count=unres_count,
        boundary_for=lambda drawn: _component_boundary(
            db, comp_ids_by_name, component, has_scan, drawn
        ),
        scope_params={
            "consumer": consumer,
            "provider": provider,
            "component": component,
            "direction": direction,
            "scope_only": scope_only,
            "interface_operation": interface_operation,
        },
    )
