# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Bounded, scoped architectural relationship review over pinned Explorer snapshots."""

from __future__ import annotations

import hashlib
import json
import sqlite3
from collections.abc import Mapping
from pathlib import Path

from .explorer_finding import (
    _cursor_scope,
    _dict_list,
    _is_sha256_text,
    _matching_findings,
    _matching_grant,
    _parse_cursor,
    _str_list,
)
from .explorer_map_relations import (
    _collect_grants,
    _collect_planned,
    _component_boundary,
)
from .explorer_records import (
    _artifact,
    _component_catalog,
    _declared_docs,
    _element_owners,
    _owned_elements,
    _site_locations,
)
from .explorer_source import Row, _number, _source_path, _text
from .explorer_store import SnapshotIdentity
from .explorer_verdict import _freshness, _has_table, _scoped_findings
from .explorer_verification import _scoped_gaps, _shrink_to_budget

_SITE_KINDS = ("import_site", "inferred_receiver", "call", "source_call")
_MISSING_TARGET = (
    "Target snapshot holds declared contract intent without a source scan or verification verdict; "
    "no observed accesses or rule verdicts exist."
)
_MISSING_DISCOVERY = (
    "Discovery snapshot holds observed source facts without a contract verdict; "
    "rule verdicts and contract compliance are unavailable."
)
_INTEGRITY_NOTE = (
    "Snapshot completed schema and identity checks on open; "
    "stored SQLite contents are not cryptographically signed."
)


def _bool_arg(args: Row, name: str) -> bool:
    raw = args.get(name, False)
    if isinstance(raw, bool):
        return raw
    if isinstance(raw, str) and (low := raw.strip().lower()) in {
        "true",
        "1",
        "yes",
        "",
        "false",
        "0",
        "no",
    }:
        return low in {"true", "1", "yes"}
    raise ValueError(f"invalid {name}: expected boolean")


def _file_matches(root: Path, rel: str, digest: str, digests: Mapping[str, str] | None) -> bool:
    if digests is not None:
        return digests.get(rel) == digest
    try:
        with _source_path(root, rel).open("rb") as stream:
            return hashlib.file_digest(stream, "sha256").hexdigest() == digest
    except (OSError, ValueError):
        return False


def _live_contract_rev(root: Path) -> str | None:
    try:
        from .cli.core_binary import locate_core
        from .cli.core_contract import read_tree
        from .cli.core_frame import CoreError

        rev = read_tree(root, locate_core()).get("architecture_revision")
        return rev if isinstance(rev, str) else None
    except (CoreError, OSError, ValueError):
        return None


def _review_identity(
    db: sqlite3.Connection,
    root: Path,
    snap: str,
    current: SnapshotIdentity | None,
    digests: Mapping[str, str] | None,
) -> tuple[Row, Row]:
    artifact = _artifact(db)
    kind = str(artifact.get("kind") or "verification")
    freshness = _freshness(db, root, current, digests)
    snap_row = db.execute(
        "SELECT revision,contract,source FROM snapshot WHERE complete=1"
    ).fetchone()
    frame_rev = frame_head = frame_mode = None
    if _has_table(db, "frame"):
        row = db.execute(
            "SELECT json_extract(document,'$.verification.revision.contract_revision'),"
            "json_extract(document,'$.verification.revision.git_head'),"
            "json_extract(document,'$.verification.mode') FROM frame"
        ).fetchone()
        if row is not None:
            frame_rev = row[0] if isinstance(row[0], str) else None
            frame_head = row[1] if isinstance(row[1], str) else None
            frame_mode = row[2] if isinstance(row[2], str) else None
    verified = kind == "verification"
    missing = (
        _MISSING_TARGET if kind == "target" else _MISSING_DISCOVERY if kind == "discovery" else None
    )
    evaluated_rev = frame_rev if verified else None
    live_rev: str | None = None
    if kind == "target" and _has_table(db, "contract_revision"):
        crow = db.execute("SELECT digest,files FROM contract_revision").fetchone()
        if crow is not None:
            files = json.loads(crow[1]) if isinstance(crow[1], str) else {}
            ok = isinstance(files, dict) and all(
                isinstance(p, str) and isinstance(d, str) and _file_matches(root, p, d, digests)
                for p, d in files.items()
            )
            live_rev = str(crow[0]) if ok else _live_contract_rev(root)
    elif verified:
        if freshness["freshness"] == "fresh":
            live_rev = evaluated_rev
        elif freshness["freshness"] == "stale":
            rows = (
                db.execute(
                    "SELECT path,digest FROM source WHERE path='archkeel.toml' "
                    "OR path='.archkeel.json' OR path LIKE '%/.archkeel.json'"
                ).fetchall()
                if _has_table(db, "source")
                else []
            )
            unchanged = bool(rows) and all(
                _file_matches(root, str(p), str(d), digests) for p, d in rows if d
            )
            live_rev = evaluated_rev if unchanged else _live_contract_rev(root)
    src_commit = None if kind == "target" else (frame_head or (snap_row[0] if snap_row else None))
    raw_src = snap_row[2] if snap_row else None
    src_digest = raw_src if kind != "target" and _is_sha256_text(raw_src) else None
    identity: Row = {
        "snapshot": snap,
        "snapshot_id": snap,
        "verification_mode": kind if not verified else (frame_mode or "verification"),
        "verification_evidence_present": verified,
        "missing_verification_evidence": missing,
        "live_contract_revision": live_rev,
        "evaluated_contract_revision": evaluated_rev,
        "source_commit": src_commit,
        "source_digest": src_digest,
        "input_freshness": freshness["freshness"],
        "stored_integrity": "not_verified",
        "stored_integrity_reason": _INTEGRITY_NOTE,
    }
    return identity, freshness


def _site_rows(
    db: sqlite3.Connection,
    c_owned: set[str],
    p_owned: set[str],
    k_owned: set[str],
    direction: str,
    scope_only: bool,
) -> list[tuple[str, str | None, str | None, str, str]]:
    kinds_sql = ",".join("?" * len(_SITE_KINDS))
    in_json = "IN (SELECT value FROM json_each(?))"
    clauses, qp = [f"kind IN ({kinds_sql})"], list[object](_SITE_KINDS)
    if c_owned and p_owned:
        clauses.extend((f"source {in_json}", f"target {in_json}"))
        qp.extend((json.dumps(sorted(c_owned)), json.dumps(sorted(p_owned))))
    elif c_owned or p_owned or k_owned:
        seed_json = json.dumps(sorted(c_owned or p_owned or k_owned))
        if c_owned or (k_owned and direction == "out"):
            clauses.append(f"source {in_json}")
            qp.append(seed_json)
        elif p_owned or (k_owned and direction == "in"):
            clauses.append(f"target {in_json}")
            qp.append(seed_json)
        elif scope_only:
            clauses.extend((f"source {in_json}", f"target {in_json}"))
            qp.extend((seed_json, seed_json))
        else:
            clauses.append(f"(source {in_json} OR target {in_json})")
            qp.extend((seed_json, seed_json))
    where = " AND ".join(clauses)
    rows = db.execute(
        f"SELECT id,source,target,kind,body FROM relation WHERE {where} ORDER BY id", qp
    ).fetchall()
    if rows:
        return rows
    seed = c_owned or k_owned
    imp_where = "kind='import' AND source LIKE 'module:%'" + (
        f" AND source {in_json}" if seed else ""
    )
    return db.execute(
        f"SELECT id,source,target,kind,body FROM relation WHERE {imp_where} ORDER BY id",
        (json.dumps(sorted(seed)),) if seed else (),
    ).fetchall()


def _collect_sites(
    db: sqlite3.Connection,
    comp_names: Mapping[str, str],
    comp_ids_by_name: Mapping[str, list[str]],
    consumer: str,
    provider: str,
    component: str,
    direction: str,
    scope_only: bool,
) -> tuple[list[Row], set[str]]:
    c_owned = _owned_elements(db, comp_ids_by_name.get(consumer, []) if consumer else [])
    p_owned = _owned_elements(db, comp_ids_by_name.get(provider, []) if provider else [])
    k_owned = _owned_elements(db, comp_ids_by_name.get(component, []) if component else [])
    if (consumer and not c_owned) or (provider and not p_owned) or (component and not k_owned):
        return [], set()
    rows = _site_rows(db, c_owned, p_owned, k_owned, direction, scope_only)
    owners = _element_owners(
        db, {ep for _, s, t, _, _ in rows for ep in (s, t) if isinstance(ep, str)}, comp_names
    )
    sites, owned_modules = list[Row](), set[str]()
    for rid, src, dst, rkind, raw in rows:
        body: Row = json.loads(raw)
        src_comp, dst_comp = owners.get(src) if src else None, owners.get(dst) if dst else None
        if (consumer and src_comp != consumer) or (provider and dst_comp != provider):
            continue
        if scope_only and component and (src_comp != component or dst_comp != component):
            continue
        src_mod = body.get("source_module") or body.get("source_name")
        if isinstance(src_mod, str):
            owned_modules.add(src_mod)
        dst_mod = body.get("target_module") or body.get("target_owner") or body.get("target_name")
        if isinstance(dst_mod, str):
            dst_mod = dst_mod.removeprefix("module:")
        symbol = body.get("symbol") or body.get("expression")
        if not symbol and isinstance(tname := body.get("target_name"), str) and "." in tname:
            symbol = tname.rsplit(".", 1)[-1]
        binding = (
            f"{dst_mod}:{symbol}"
            if isinstance(dst_mod, str) and dst_mod and isinstance(symbol, str) and symbol
            else body.get("target_name") or dst_mod or body.get("expression") or ""
        )
        ev_ids = _str_list(body.get("evidence_ids")) or [
            str(loc["evidence_id"])
            for loc in _dict_list(body.get("evidence"))
            if isinstance(loc.get("evidence_id"), str)
        ]
        locs = _site_locations(body.get("evidence"))
        sites.append(
            dict(
                relation_id=str(rid),
                fact_id=body.get("fact_id"),
                kind=str(rkind),
                source_component=src_comp,
                target_component=dst_comp,
                source_module=src_mod,
                target_module=dst_mod,
                symbol=symbol,
                binding=binding,
                origin=body.get("provenance") or "observed",
                resolution=body.get("resolution") or "unknown",
                reason=body.get("reason"),
                evidence_id=ev_ids[0] if ev_ids else None,
                evidence_ids=ev_ids,
                locations=locs,
            )
        )
    sites.sort(key=_site_sort_key)
    return sites, owned_modules


def _site_sort_key(site: Row) -> tuple[str, int, int, str, str]:
    locs = site["locations"]
    first = locs[0] if isinstance(locs, list) and locs and isinstance(locs[0], dict) else {}
    return (
        str(first.get("path") or ""),
        int(first.get("line") or 0),
        int(first.get("column") or 0),
        str(site["binding"]),
        str(site["relation_id"]),
    )


def _classify_sites(
    sites: list[Row],
    grants: list[Row],
    findings: list[Row],
    gaps: list[Row],
    is_verified: bool,
    planned_count: int,
) -> tuple[list[Row], list[Row], set[str], dict[str, int]]:
    gap_by_ev: dict[str, list[str]] = {}
    for gap in gaps:
        gid = str(gap.get("fact_id") or gap.get("gap_row_id") or "")
        for eid in _str_list(gap.get("evidence_ids")):
            gap_by_ev.setdefault(eid, []).append(gid)
    classified, unresolved, known_targets = list[Row](), list[Row](), set[str]()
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
        elif mf := _matching_findings(site, findings):
            counts["uncovered"] += 1
            classified.append(
                site
                | {
                    "condition": "uncovered",
                    "finding_ids": [f.get("id") for f in mf],
                    "rules": sorted({str(f.get("rule")) for f in mf}),
                    "causes": sorted({str(f.get("cause") or "") for f in mf}),
                    "contract_declarations": [
                        d for f in mf if (d := f.get("contract_declaration"))
                    ],
                }
            )
        elif (mg := _matching_grant(site, grants)) is not None:
            counts["covered"] += 1
            classified.append(
                site
                | {
                    "condition": "covered",
                    "grant_id": mg[0]["id"],
                    "contract_declaration": mg[0]["declaration"],
                    "granted_operation": mg[1],
                }
            )
        elif site["source_component"] and site["source_component"] == site["target_component"]:
            counts["covered"] += 1
            classified.append(
                site | {"condition": "covered", "grant_id": None, "contract_declaration": None}
            )
        else:
            counts["undecided"] += 1
            classified.append(
                site
                | {
                    "condition": "undecided",
                    "gap_ids": mgaps,
                    "reason": (
                        "No contract grant covers this binding and no rule finding was published."
                    ),
                }
            )
    return classified, unresolved, known_targets, counts


_CANDIDATE_SITE_KEYS = ("relation_id", "binding", "symbol", "condition", "evidence_id", "locations")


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


def relationship_review(
    db: sqlite3.Connection,
    root: Path,
    args: Row,
    snap: str,
    current: SnapshotIdentity | None,
    digests: Mapping[str, str] | None = None,
) -> Row:
    """Serve a bounded, scoped architectural relationship review over a pinned snapshot."""
    consumer, provider = _text(args, "consumer", ""), _text(args, "provider", "")
    component, direction = _text(args, "component", ""), _text(args, "direction", "")
    if direction not in {"", "both", "in", "out"}:
        raise ValueError("invalid direction: expected '', 'both', 'in', or 'out'")
    scope_only, cursor = _bool_arg(args, "scope_only"), _text(args, "cursor", "")
    limit = _number(args, "limit", 50, 200)
    dir_label = direction or ("both" if component else "")
    scope = _cursor_scope(snap, consumer, provider, component, dir_label, scope_only)
    identity, freshness = _review_identity(db, root, snap, current, digests)
    has_scan = identity["verification_mode"] != "target"
    is_verified = bool(identity["verification_evidence_present"])
    comp_names, comp_ids_by_name, comp_bodies = _component_catalog(db)
    docs = _declared_docs(db)
    grants = _collect_grants(db, docs, consumer, provider, component, direction, scope_only)
    planned = _collect_planned(
        db, comp_bodies, docs, grants, consumer, provider, component, direction, has_scan
    )
    findings = (
        _scoped_findings(db, consumer, provider, component, direction, scope_only)
        if is_verified
        else []
    )
    sites, owned_modules = (
        _collect_sites(
            db, comp_names, comp_ids_by_name, consumer, provider, component, direction, scope_only
        )
        if has_scan
        else ([], set())
    )
    ev_ids = {eid for s in sites for eid in _str_list(s["evidence_ids"])}
    gaps = _scoped_gaps(db, ev_ids, owned_modules, component, consumer) if is_verified else []
    classified, unresolved_sites, known_targets, cond_counts = _classify_sites(
        sites, grants, findings, gaps, is_verified, len(planned)
    )
    candidates = _migration_candidates(planned, classified, limit)
    total_sites = len(classified)
    offset = _parse_cursor(cursor, scope, total_sites, "review")
    scope_desc = next(
        label
        for cond, label in (
            (consumer and provider, f"pair:{consumer}->{provider}"),
            (component, f"component:{component}:{dir_label}"),
            (consumer, f"consumer:{consumer}"),
            (provider, f"provider:{provider}"),
            (True, "system"),
        )
        if cond
    )

    def render(shown: int) -> Row:
        page_sites = classified[offset : offset + shown]
        cut = offset + shown < total_sites
        drawn = len(page_sites) if has_scan else len(grants)
        boundary = _component_boundary(
            db, comp_ids_by_name, component, direction, scope_only, has_scan, drawn
        )
        return (
            identity
            | freshness
            | {
                "consumer": consumer,
                "provider": provider,
                "component": component,
                "direction": dir_label,
                "scope_only": scope_only,
                "contract_grants": grants,
                "planned_declarations": planned,
                "migration_candidates": candidates,
                "observed_accesses": page_sites,
                "known_targets": sorted(known_targets),
                "unresolved_sites": unresolved_sites,
                "findings": findings,
                "coverage_gaps": gaps,
                "condition_counts": cond_counts,
                "component_boundary": boundary,
                "counts": {
                    "drawn_relationships": drawn,
                    "underlying_sites": total_sites if has_scan else None,
                    "omitted_relationships": (total_sites - len(page_sites)) if has_scan else 0,
                    "unresolved_sites": len(unresolved_sites) if has_scan else None,
                    "unit": "relationships_and_sites",
                    "scope": scope_desc,
                },
                "truncated": cut,
                "next_cursor": f"{scope}:{offset + shown}" if cut and shown else None,
            }
        )

    return _shrink_to_budget(render, min(limit, max(0, total_sites - offset)))
