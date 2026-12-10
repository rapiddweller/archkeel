# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Bounded, scoped architectural relationship review over pinned Explorer snapshots."""

from __future__ import annotations

import json
import sqlite3
from collections.abc import Mapping
from pathlib import Path

from .explorer_finding import _dict_list, _is_sha256_text, _matching_grant, _str_list
from .explorer_map_relations import _collect_grants, _collect_planned
from .explorer_records import (
    _artifact,
    _component_catalog,
    _declared_docs,
    _element_owners,
    _owned_elements,
    _site_locations,
)
from .explorer_review_budget import (
    EvalRequiresState,
    build_finding_index,
    classify_granted_site,
    eval_requires_state,
    match_indexed_findings,
)
from .explorer_source import Row
from .explorer_store import SnapshotIdentity
from .explorer_verdict import (
    _file_matches,
    _freshness,
    _has_table,
    _is_contract_path,
    _scoped_findings,
)
from .explorer_verification import _scoped_gaps

_SITE_KINDS = ("import_site", "inferred_receiver", "call", "source_call")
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
    raw_docs = tree.get("documents")
    docs = (
        {
            cid: doc
            for doc in raw_docs.values()
            if isinstance(doc, dict) and isinstance(cid := doc.get("id"), str)
        }
        if isinstance(raw_docs, dict)
        else {}
    )
    return (rev if isinstance(rev, str) else None), docs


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


def _endpoint_clauses(
    c_owned: set[str],
    p_owned: set[str],
    k_owned: set[str],
    direction: str,
    scope_only: bool,
    allow_null_target: bool = False,
) -> tuple[list[str], list[object]]:
    in_json = "IN (SELECT value FROM json_each(?))"
    null_tgt = " OR (target IS NULL AND kind IN ('call','source_call','inferred_receiver'))"
    tgt = f"(target {in_json}{null_tgt})" if allow_null_target else f"target {in_json}"
    clauses, qp = list[str](), list[object]()
    if c_owned and p_owned:
        clauses.extend((f"source {in_json}", tgt))
        qp.extend((json.dumps(sorted(c_owned)), json.dumps(sorted(p_owned))))
    elif c_owned or p_owned or k_owned:
        seed = json.dumps(sorted(c_owned or p_owned or k_owned))
        if c_owned or (k_owned and direction == "out"):
            clauses, qp = [f"source {in_json}"], [seed]
        elif p_owned or (k_owned and direction == "in"):
            clauses, qp = [tgt], [seed]
        elif scope_only:
            clauses, qp = [f"source {in_json}", f"target {in_json}"], [seed, seed]
        else:
            clauses, qp = [f"(source {in_json} OR {tgt})"], [seed, seed]
    return clauses, qp


def _site_rows(
    db: sqlite3.Connection,
    c_owned: set[str],
    p_owned: set[str],
    k_owned: set[str],
    direction: str,
    scope_only: bool,
) -> list[tuple[str, str | None, str | None, str, str]]:
    ep_clauses, ep_qp = _endpoint_clauses(c_owned, p_owned, k_owned, direction, scope_only, True)
    where = " AND ".join([f"kind IN ({','.join('?' * len(_SITE_KINDS))})", *ep_clauses])
    rows = db.execute(
        f"SELECT id,source,target,kind,body FROM relation WHERE {where} ORDER BY id",
        [*_SITE_KINDS, *ep_qp],
    ).fetchall()
    if rows:
        return rows
    imp_ep, imp_qp = _endpoint_clauses(c_owned, p_owned, k_owned, direction, scope_only, False)
    imp_where = " AND ".join(["kind='import'", "source LIKE 'module:%'", *imp_ep])
    return db.execute(
        f"SELECT id,source,target,kind,body FROM relation WHERE {imp_where} ORDER BY id", imp_qp
    ).fetchall()


def _definition_modules(db: sqlite3.Connection, def_ids: set[str]) -> dict[str, str]:
    if not def_ids:
        return {}
    rows = db.execute(
        "WITH RECURSIVE climb(origin,id,parent,kind,name) AS ("
        "SELECT id,id,parent,kind,name FROM element "
        "WHERE id IN (SELECT value FROM json_each(?)) UNION "
        "SELECT climb.origin,element.id,element.parent,element.kind,element.name "
        "FROM climb JOIN element ON element.id=climb.parent WHERE climb.kind!='module'"
        ") SELECT origin,name FROM climb WHERE kind='module'",
        (json.dumps(sorted(def_ids)),),
    ).fetchall()
    return {str(origin): str(name) for origin, name in rows}


def _resolve_target_mod(
    dst: str | None, body: Row, def_mods: Mapping[str, str], mod_names: list[str]
) -> object:
    if isinstance(tmod := body.get("target_module"), str) and tmod:
        return tmod.removeprefix("module:")
    for ep in (dst, body.get("target_owner")):
        if isinstance(ep, str) and ep.startswith("definition:") and ep in def_mods:
            return def_mods[ep]
    if isinstance(dst, str) and dst.startswith("module:"):
        return dst.removeprefix("module:")
    if isinstance(owner := body.get("target_owner"), str) and not owner.startswith("definition:"):
        return owner.removeprefix("module:")
    if targets := _str_list(body.get("targets")):
        t0 = targets[0]
        if hit := next((m for m in mod_names if t0 == m or t0.startswith(m + ".")), None):
            return hit
    return body.get("target_name")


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
    c_owned, p_owned, k_owned = (
        _owned_elements(db, comp_ids_by_name.get(n, []) if n else [])
        for n in (consumer, provider, component)
    )
    if (consumer and not c_owned) or (provider and not p_owned) or (component and not k_owned):
        return [], set()
    rows = _site_rows(db, c_owned, p_owned, k_owned, direction, scope_only)
    mod_rows = db.execute("SELECT id,name FROM element WHERE kind='module'").fetchall()
    elem_ids = {ep for _, s, t, _, _ in rows for ep in (s, t) if isinstance(ep, str)} | {
        str(mid) for mid, _ in mod_rows
    }
    owners = _element_owners(db, elem_ids, comp_names)
    mod_comps = {str(name): owners[str(mid)] for mid, name in mod_rows if str(mid) in owners}
    mod_names = sorted(mod_comps, key=len, reverse=True)
    bodies = [(rid, src, dst, rkind, json.loads(raw)) for rid, src, dst, rkind, raw in rows]
    def_mods = _definition_modules(
        db,
        {
            ep
            for _, _, dst, _, body in bodies
            for ep in (dst, body.get("target_owner"))
            if isinstance(ep, str) and ep.startswith("definition:")
        },
    )
    sites, owned_modules = list[Row](), set[str]()
    for rid, src, dst, rkind, body in bodies:
        src_mod = body.get("source_module") or body.get("source_name")
        dst_mod = _resolve_target_mod(dst, body, def_mods, mod_names)
        src_comp = owners.get(src) if src else None
        dst_comp = (
            owners.get(dst)
            if dst
            else (mod_comps.get(dst_mod) if isinstance(dst_mod, str) else None)
        )
        if (consumer and src_comp != consumer) or (provider and dst_comp != provider):
            continue
        if (direction == "in" and component and dst_comp != component) or (
            direction == "out" and component and src_comp != component
        ):
            continue
        if scope_only and component and (src_comp != component or dst_comp != component):
            continue
        if isinstance(src_mod, str):
            owned_modules.add(src_mod)
        targets = _str_list(body.get("targets"))
        tname = body.get("target_name") or (targets[0] if targets else None)
        symbol = body.get("symbol")
        if not symbol and isinstance(tname, str):
            if isinstance(dst_mod, str) and dst_mod and tname.startswith(dst_mod + "."):
                symbol = tname[len(dst_mod) + 1 :]
            elif "." in tname:
                symbol = tname.rsplit(".", 1)[-1]
        symbol = symbol or body.get("expression")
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
                locations=_site_locations(body.get("evidence")),
            )
        )
    sites.sort(key=_site_sort_key)
    return sites, owned_modules


def _site_sort_key(site: Row) -> tuple[str, int, int, str, str]:
    locs = site["locations"]
    f = locs[0] if isinstance(locs, list) and locs and isinstance(locs[0], dict) else {}
    return (
        str(f.get("path") or ""),
        int(f.get("line") or 0),
        int(f.get("column") or 0),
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
    eval_state: EvalRequiresState,
) -> tuple[list[Row], list[Row], set[str], dict[str, int]]:
    gap_by_ev: dict[str, list[str]] = {}
    for gap in gaps:
        gid = str(gap.get("fact_id") or gap.get("gap_row_id") or "")
        for eid in _str_list(gap.get("evidence_ids")):
            gap_by_ev.setdefault(eid, []).append(gid)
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
        elif (mg := _matching_grant(site, grants)) is not None:
            cond, entry = classify_granted_site(site, mg, eval_state)
            counts[cond] += 1
            classified.append(entry)
        elif site["source_component"] and site["source_component"] == site["target_component"]:
            counts["covered"] += 1
            classified.append(
                site | {"condition": "covered", "grant_id": None, "contract_declaration": None}
            )
        else:
            counts["undecided"] += 1
            msg = "No contract grant covers this binding and no rule finding was published."
            classified.append(site | {"condition": "undecided", "gap_ids": mgaps, "reason": msg})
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


def _review_scope_data(
    db: sqlite3.Connection,
    root: Path,
    snap: str,
    current: SnapshotIdentity | None,
    digests: Mapping[str, str] | None,
    scope_args: tuple[str, str, str, str, str, bool, int],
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
        elif db.execute("SELECT 1 FROM relation WHERE kind='requires' LIMIT 1").fetchone() and (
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
    eval_state = eval_requires_state(db, active=is_verified)
    classified, unresolved_sites, known_targets, cond_counts = _classify_sites(
        sites, grants, findings, gaps, is_verified, len(planned), eval_state
    )
    base: Row = (
        identity
        | freshness
        | dict(
            consumer=consumer,
            provider=provider,
            component=component,
            direction=dir_label,
            scope_only=scope_only,
            contract_grants=grants,
            planned_declarations=planned,
            migration_candidates=_migration_candidates(planned, classified, limit),
            known_targets=sorted(known_targets),
            unresolved_sites=unresolved_sites,
            findings=findings,
            coverage_gaps=gaps,
            condition_counts=cond_counts,
        )
    )
    return base, classified, comp_ids_by_name
