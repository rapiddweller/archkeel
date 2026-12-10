# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Deterministic 16 KiB payload fitting for bounded relationship review replies."""

from __future__ import annotations

import json
import sqlite3
from collections.abc import Callable
from dataclasses import dataclass

from .explorer_finding import _finding_binding_matches
from .explorer_source import Row
from .explorer_verdict import _ANSWER_BYTES, _bounded, _has_table

_PRIMARY_BUCKETS = (
    "observed_accesses",
    "findings",
    "coverage_gaps",
    "migration_candidates_sites",
    "unresolved_sites",
    "known_targets",
)
_FALLBACK_BUCKETS = ("planned_declarations", "contract_grants")


def _bucket_items(answer: Row, key: str) -> list[object]:
    if key == "migration_candidates_sites":
        cands = answer.get("migration_candidates")
        if isinstance(cands, list) and cands and isinstance(cands[0], dict):
            sites = cands[0].get("observed_sites")
            return sites if isinstance(sites, list) else []
        return []
    val = answer.get(key)
    return val if isinstance(val, list) else []


def _can_shrink(answer: Row, key: str) -> bool:
    if key == "migration_candidates_sites":
        cands = answer.get("migration_candidates")
        return isinstance(cands, list) and bool(cands)
    items = _bucket_items(answer, key)
    if key == "observed_accesses":
        return len(items) > 1
    return bool(items)


def _bucket_bytes(answer: Row, key: str) -> int:
    if key == "migration_candidates_sites":
        return len(json.dumps(answer.get("migration_candidates", [])).encode())
    return len(json.dumps(_bucket_items(answer, key)).encode())


def _shrink_bucket(answer: Row, key: str) -> bool:
    if key == "migration_candidates_sites":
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
    if key == "observed_accesses":
        if len(items) <= 1:
            return False
        answer[key] = items[: max(1, len(items) // 2)]
        return True
    if not items:
        return False
    answer[key] = items[: len(items) // 2] if len(items) > 1 else []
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
    initial_totals: dict[str, int],
    total_accesses: int,
    shown_accesses: int,
    next_cursor: str | None,
    scope_params: Row,
) -> Row:
    review_args: Row = {k: v for k, v in scope_params.items() if v not in ("", False, None)}
    pair_args: Row = {
        k: v
        for k in ("consumer", "provider", "component")
        if isinstance(v := scope_params.get(k), str) and v
    }
    drilldown: Row = {}
    if next_cursor is not None or shown_accesses < initial_totals["observed_accesses"]:
        drilldown["observed_accesses"] = {
            "returned": shown_accesses,
            "total": total_accesses,
            "operation": "relationship_review",
            "args": review_args | ({"cursor": next_cursor} if next_cursor else {}),
        }
    for key, op, args in (
        ("findings", "findings", pair_args),
        ("coverage_gaps", "unknowns", {}),
        ("contract_grants", "contract_read", {}),
        ("planned_declarations", "contract_read", {}),
    ):
        init_n = initial_totals[key]
        cur_n = len(_bucket_items(answer, key))
        if cur_n < init_n:
            drilldown[key] = {"returned": cur_n, "total": init_n, "operation": op, "args": args}
    unres_init = initial_totals["unresolved_sites"]
    unres_cur = len(_bucket_items(answer, "unresolved_sites"))
    if unres_cur < unres_init:
        drilldown["unresolved_sites"] = {
            "returned": unres_cur,
            "total": unres_init,
            "operation": "relationship_review" if next_cursor else "relations",
            "args": (review_args | {"cursor": next_cursor}) if next_cursor else {"kind": "call"},
        }
    known_init = initial_totals["known_targets"]
    known_cur = len(_bucket_items(answer, "known_targets"))
    if known_cur < known_init:
        drilldown["known_targets"] = {
            "returned": known_cur,
            "total": known_init,
            "operation": "relations",
            "args": {"kind": "import"},
        }
    cand_init = initial_totals["migration_candidates_sites"]
    if cand_init > 0:
        cand_cur = len(_bucket_items(answer, "migration_candidates_sites"))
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
    initial_totals: dict[str, int],
    scope_params: Row,
) -> None:
    shown = len(_bucket_items(answer, "observed_accesses"))
    drawn = shown if has_scan else grant_count
    cut = offset + shown < total
    next_cursor = f"{scope}:{offset + shown}" if cut and shown > 0 else None
    answer["component_boundary"] = _boundary_for_drawn(base_boundary, drawn)
    answer["counts"] = {
        "drawn_relationships": drawn,
        "underlying_sites": total if has_scan else None,
        "omitted_relationships": (total - shown) if has_scan else 0,
        "unresolved_sites": unres_count if has_scan else None,
        "unit": "relationships_and_sites",
        "scope": scope_desc,
    }
    answer["truncated"] = cut or trimmed
    answer["next_cursor"] = next_cursor
    drilldown = _build_drilldown(
        answer,
        initial_totals=initial_totals,
        total_accesses=total,
        shown_accesses=shown,
        next_cursor=next_cursor,
        scope_params=scope_params,
    )
    if drilldown:
        answer["drilldown"] = drilldown
    else:
        answer.pop("drilldown", None)


@dataclass(frozen=True)
class EvalRequiresState:
    """Authoritative Eval verdict and evidence-hold state for `complete_requires`."""

    has_requires_rule: bool
    all_requires_unknown: bool
    member_evidence_held: bool
    unknown_reason: str | None
    member_hold_reason: str | None


def eval_requires_state(db: sqlite3.Connection, *, active: bool = True) -> EvalRequiresState:
    """Read `complete_requires` status and member-access evidence holds from Eval tables."""
    if not active or not _has_table(db, "rule_verdict"):
        return EvalRequiresState(False, False, False, None, None)
    rules = [json.loads(raw) for (raw,) in db.execute("SELECT body FROM rule_verdict").fetchall()]
    req_rules = [r for r in rules if isinstance(r, dict) and r.get("kind") == "complete_requires"]
    if not req_rules:
        return EvalRequiresState(False, False, False, None, None)
    all_unknown = all(str(r.get("status") or "").upper() == "UNKNOWN" for r in req_rules)
    req_ids = {str(r.get("rule")) for r in req_rules if r.get("rule")}
    member_held, member_reason, unknown_reason = False, None, None
    if _has_table(db, "gap"):
        for (raw,) in db.execute("SELECT body FROM gap WHERE kind='rule_unknown'").fetchall():
            row = json.loads(raw)
            if not isinstance(row, dict):
                continue
            rid = str(row.get("rule") or row.get("subject") or "")
            if req_ids and rid not in req_ids:
                continue
            snippets: list[str] = [
                s for k in ("missing", "reason", "why") if isinstance(s := row.get(k), str) and s
            ]
            if isinstance(holds := row.get("holds"), list):
                snippets.extend(
                    str(h["reason"])
                    for h in holds
                    if isinstance(h, dict) and isinstance(h.get("reason"), str) and h["reason"]
                )
            if unknown_reason is None and snippets:
                unknown_reason = snippets[0]
            for s in snippets:
                low = s.lower()
                if "grant.uses" in low or "member-access" in low or "accessed member" in low:
                    member_held = True
                    member_reason = member_reason or s
                    break
    if all_unknown and unknown_reason is None:
        unknown_reason = next(
            (
                str(r["reason"])
                for r in req_rules
                if isinstance(r.get("reason"), str) and r["reason"]
            ),
            None,
        )
    return EvalRequiresState(True, all_unknown, member_held, unknown_reason, member_reason)


def classify_granted_site(
    site: Row,
    match: tuple[Row, str | None, bool],
    eval_state: EvalRequiresState,
) -> tuple[str, Row]:
    """Enforce Eval as sole conformance authority even when a declared grant matches."""
    grant, granted_op, via_type_or_uses = match
    if not eval_state.has_requires_rule:
        return "undecided", site | {
            "condition": "undecided",
            "gap_ids": [],
            "reason": "No complete_requires rule was evaluated by Eval.",
        }
    if via_type_or_uses and eval_state.member_evidence_held:
        reason = eval_state.member_hold_reason or (
            "Incomplete member-access evidence for grant.uses; conformance is not proven by Eval."
        )
        return "undecided", site | {"condition": "undecided", "gap_ids": [], "reason": reason}
    if eval_state.all_requires_unknown:
        reason = eval_state.unknown_reason or (
            "Eval held the complete_requires rule as UNKNOWN; conformance is not proven."
        )
        return "undecided", site | {"condition": "undecided", "gap_ids": [], "reason": reason}
    return "covered", site | dict(
        condition="covered",
        grant_id=grant["id"],
        contract_declaration=grant["declaration"],
        granted_operation=granted_op,
    )


@dataclass(frozen=True)
class _IndexedFinding:
    finding: Row
    f_obs: str
    has_ev_or_locs: bool
    source: object


@dataclass(frozen=True)
class FindingIndex:
    """Pre-indexed findings by evidence id, source location, and component pair."""

    entries: tuple[_IndexedFinding, ...]
    by_ev: dict[object, list[int]]
    by_loc: dict[tuple[object, object], list[int]]
    by_pair: dict[tuple[object, object], list[int]]


def build_finding_index(findings: list[Row]) -> FindingIndex:
    """Index Eval findings once per scoped review call for fast site classification."""
    entries: list[_IndexedFinding] = []
    by_ev: dict[object, list[int]] = {}
    by_loc: dict[tuple[object, object], list[int]] = {}
    by_pair: dict[tuple[object, object], list[int]] = {}
    for idx, finding in enumerate(findings):
        f_obs_raw = finding.get("observed_binding")
        f_obs = f_obs_raw if isinstance(f_obs_raw, str) else ""
        f_ev_raw = finding.get("evidence")
        f_ev = f_ev_raw if isinstance(f_ev_raw, list) else []
        f_locs_raw = finding.get("locations")
        f_locs = (
            [(p.get("path"), p.get("line")) for p in f_locs_raw if isinstance(p, dict)]
            if isinstance(f_locs_raw, list)
            else []
        )
        for eid in f_ev:
            by_ev.setdefault(eid, []).append(idx)
        for loc in f_locs:
            by_loc.setdefault(loc, []).append(idx)
        pair = (finding.get("source_component"), finding.get("target_component"))
        by_pair.setdefault(pair, []).append(idx)
        entries.append(
            _IndexedFinding(
                finding=finding,
                f_obs=f_obs,
                has_ev_or_locs=bool(f_ev or f_locs),
                source=finding.get("source"),
            )
        )
    return FindingIndex(entries=tuple(entries), by_ev=by_ev, by_loc=by_loc, by_pair=by_pair)


def match_indexed_findings(site: Row, index: FindingIndex) -> list[Row]:
    """Match an observed access site to indexed Eval findings in original order."""
    ev_hits: set[int] = set()
    if isinstance(raw_ev := site.get("evidence_ids"), list):
        for eid in raw_ev:
            ev_hits.update(index.by_ev.get(eid, ()))
    if isinstance(raw_locs := site.get("locations"), list):
        for loc in raw_locs:
            if isinstance(loc, dict):
                ev_hits.update(index.by_loc.get((loc.get("path"), loc.get("line")), ()))
    pair = (site.get("source_component"), site.get("target_component"))
    candidates = ev_hits | set(index.by_pair.get(pair, ()))
    if not candidates:
        return []
    src_mod = str(site.get("source_module") or "")
    matched: list[Row] = []
    for idx in sorted(candidates):
        entry = index.entries[idx]
        site_match = idx in ev_hits
        if not site_match:
            specific = ":" in entry.f_obs and _finding_binding_matches(site, entry.f_obs, False)
            if not (specific or not entry.has_ev_or_locs):
                continue
        if entry.f_obs:
            exact = site_match or not entry.has_ev_or_locs
            if not _finding_binding_matches(site, entry.f_obs, exact):
                continue
        elif entry.source and src_mod and entry.source != src_mod:
            continue
        matched.append(entry.finding)
    return matched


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
    """Fit all variable-length collections in a review reply within `_ANSWER_BYTES`."""
    # Component boundary depends on `drawn` only via `outside_view_relationships`; fetch once.
    base_boundary = boundary_for(0)
    params = scope_params or {}
    initial_totals: dict[str, int] = {
        key: len(_bucket_items(answer, key)) for key in (*_PRIMARY_BUCKETS, *_FALLBACK_BUCKETS)
    }
    trimmed = False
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
    while len(json.dumps(answer).encode()) > _ANSWER_BYTES:
        candidates = [k for k in _PRIMARY_BUCKETS if _can_shrink(answer, k)]
        if not candidates:
            candidates = [k for k in _FALLBACK_BUCKETS if _can_shrink(answer, k)]
        if not candidates:
            break
        heaviest = max(candidates, key=lambda k: _bucket_bytes(answer, k))
        if not _shrink_bucket(answer, heaviest):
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
    return _bounded(answer)
