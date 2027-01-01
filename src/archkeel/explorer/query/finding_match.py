# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Classify unmatched Core finding IDs as moved, ambiguous, or unpaired without guessing."""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Mapping
from dataclasses import dataclass

from ..records.locations import Row

MATCH_GROUPS = (
    "newly_reported",
    "no_longer_reported",
    "persisting",
    "moved",
    "id_changed",
    "ambiguous_matches",
)


@dataclass(frozen=True, slots=True)
class _RuleContext:
    """Per-rule verdict, unknown kind, and hold evidence across both snapshots."""

    before_states: Mapping[str, str]
    after_states: Mapping[str, str]
    before_kinds: Mapping[str, str]
    after_kinds: Mapping[str, str]
    before_holds: Mapping[str, tuple[object, ...]]
    after_holds: Mapping[str, tuple[object, ...]]


@dataclass(frozen=True, slots=True)
class MatchResult:
    """Exact partition of unmatched old and new finding IDs by location-free evidence."""

    moved: list[Row]
    id_changed: list[Row]
    ambiguous: list[Row]
    unmatched_old_ids: set[str]
    unmatched_new_ids: set[str]


def valid_location(item: object) -> dict[str, object] | None:
    """Return a validated `{path, line, ...}` location dict, or None if invalid."""
    return (
        item
        if isinstance(item, dict)
        and isinstance(item.get("path"), str)
        and item["path"]
        and type(item.get("line")) is int
        and item["line"] >= 1
        else None
    )


def _all_locations(row: Row) -> list[dict[str, object]] | None:
    """Return all validated source locations, or None if missing or any entry is invalid."""
    locations = row.get("locations")
    if not isinstance(locations, list) or not locations:
        return None
    validated: list[dict[str, object]] = []
    for item in locations:
        loc = valid_location(item)
        if loc is None:
            return None
        validated.append(loc)
    return validated


def first_location(row: Row) -> dict[str, object] | None:
    """Return the first valid source location `{path, line, ...}` or None."""
    locs = row.get("locations")
    return valid_location(locs[0]) if isinstance(locs, list) and locs else None


def _location_anchor(locs: list[dict[str, object]] | None) -> tuple[tuple[object, ...], ...] | None:
    if locs is None:
        return None

    def _n(loc: dict[str, object], key: str) -> int | None:
        return val if type(val := loc.get(key)) is int else None

    return tuple((loc["path"], loc["line"], _n(loc, "column"), _n(loc, "end_line")) for loc in locs)


def _freeze(value: object) -> object:
    if isinstance(value, dict):
        items = [(_freeze(k), _freeze(v)) for k, v in value.items()]
        items.sort(key=repr)
        return ("dict", tuple(items))
    if isinstance(value, list):
        return ("list", tuple(_freeze(item) for item in value))
    if isinstance(value, tuple):
        return ("tuple", tuple(_freeze(item) for item in value))
    if isinstance(value, (str, int, float, bool)) or value is None:
        return (type(value).__name__, value)
    return (type(value).__name__, repr(value))


def _match_key(row: Row) -> tuple[object, ...] | None:
    """Return a location-free semantic identity key, or None when identity is incomplete."""
    rule = row.get("rule")
    source = row.get("source")
    cause = row.get("cause")
    target = row.get("target")
    if (
        not isinstance(rule, str)
        or not rule
        or not isinstance(source, str)
        or not source
        or not isinstance(cause, str)
        or not cause
        or (target is not None and not isinstance(target, str))
    ):
        return None
    members = row.get("members")
    frozen_members: object = (
        tuple(sorted(m for m in members if isinstance(m, str)))
        if isinstance(members, list) and all(isinstance(m, str) for m in members)
        else _freeze(members)
    )
    path = row.get("path")
    path_edges: object = (
        tuple(
            (
                _freeze(step.get("from")),
                _freeze(step.get("to")),
                _freeze(step.get("possible")),
                _freeze(step.get("declared")),
            )
            if isinstance(step, dict)
            else _freeze(step)
            for step in path
        )
        if isinstance(path, list)
        else _freeze(path)
    )
    return (
        rule,
        _freeze(row.get("source_component")),
        _freeze(row.get("target_component")),
        source,
        target,
        cause,
        _freeze(row.get("requires_cause")),
        _freeze(row.get("observed_binding")),
        _freeze(row.get("contract_declaration")),
        frozen_members,
        _freeze(path_edges),
    )


def evidence_ids(row: Row) -> list[str]:
    """Return non-empty string evidence IDs published on a finding row."""
    raw = row.get("evidence")
    return [i for i in raw if isinstance(i, str) and i] if isinstance(raw, list) else []


def _uncertainty_reasons(
    *,
    contract_revision_changed: bool,
    coverage_changed: bool | None,
    engine_changed: bool | None,
    engine_unknown: bool,
) -> list[str]:
    reasons: list[str] = []
    if contract_revision_changed:
        reasons.append("contract_revision_changed")
    if coverage_changed is True:
        reasons.append("coverage_changed")
    elif coverage_changed is None:
        reasons.append("coverage_unknown")
    if engine_changed is True:
        reasons.append("engine_changed")
    elif engine_unknown:
        reasons.append("engine_unknown")
    return reasons


def _moved_entry(
    old_id: str,
    old_row: Row,
    new_id: str,
    new_row: Row,
    old_sym: tuple[str, ...] | None,
    new_sym: tuple[str, ...] | None,
) -> Row:
    old_locs = _all_locations(old_row) or []
    new_locs = _all_locations(new_row) or []
    return {
        "previous_id": old_id,
        "current_id": new_id,
        "rule": new_row.get("rule"),
        "source": new_row.get("source"),
        "target": new_row.get("target"),
        "cause": new_row.get("cause"),
        "observed_binding": new_row.get("observed_binding"),
        "contract_declaration": new_row.get("contract_declaration"),
        "previous_evidence": evidence_ids(old_row),
        "current_evidence": evidence_ids(new_row),
        "previous_location": old_locs[0] if old_locs else None,
        "current_location": new_locs[0] if new_locs else None,
        "previous_locations": old_locs,
        "current_locations": new_locs,
        "previous_locations_count": len(old_locs),
        "current_locations_count": len(new_locs),
        "location_changed": old_locs != new_locs,
        "previous_enclosing_symbols": list(old_sym) if old_sym is not None else [],
        "current_enclosing_symbols": list(new_sym) if new_sym is not None else [],
    }


def _ambiguous_entry(
    reason: str,
    reasons: list[str],
    old_ids: list[str],
    new_ids: list[str],
    old_findings: dict[str, Row],
    new_findings: dict[str, Row],
    extra: Row | None = None,
) -> Row:
    sample = new_findings[new_ids[0]] if new_ids else old_findings[old_ids[0]]
    entry: Row = {
        "reason": reason,
        "reasons": reasons,
        "rule": sample.get("rule"),
        "source": sample.get("source"),
        "target": sample.get("target"),
        "cause": sample.get("cause"),
        "observed_binding": sample.get("observed_binding"),
        "old_count": len(old_ids),
        "new_count": len(new_ids),
        "extra_old": max(0, len(old_ids) - len(new_ids)),
        "extra_new": max(0, len(new_ids) - len(old_ids)),
        "old_ids": old_ids,
        "new_ids": new_ids,
        "old_locations": [first_location(old_findings[i]) for i in old_ids],
        "new_locations": [first_location(new_findings[i]) for i in new_ids],
    }
    if extra:
        entry.update(extra)
    return entry


def _flag_unpaired(
    unmatched: set[str],
    old_findings: dict[str, Row],
    new_findings: dict[str, Row],
    base_reasons: list[str],
    ambiguous: list[Row],
    ctx: _RuleContext,
    *,
    is_old: bool,
) -> None:
    findings = old_findings if is_old else new_findings
    target_states, target_kinds, target_holds = (
        (ctx.after_states, ctx.after_kinds, ctx.after_holds)
        if is_old
        else (ctx.before_states, ctx.before_kinds, ctx.before_holds)
    )
    reason_unk = "rule_unknown" if is_old else "rule_was_unknown"
    for fid in sorted(unmatched):
        rule = findings[fid].get("rule")
        if not isinstance(rule, str):
            continue
        oids, nids = ([fid], []) if is_old else ([], [fid])
        if target_states.get(rule) == "UNKNOWN" or rule in target_kinds:
            unmatched.remove(fid)
            prev_st = (
                ctx.before_states.get(rule)
                if is_old
                else (ctx.before_states.get(rule) or "UNKNOWN")
            )
            curr_st = (
                (ctx.after_states.get(rule) or "UNKNOWN") if is_old else ctx.after_states.get(rule)
            )
            extra: Row = {"previous_rule_status": prev_st, "current_rule_status": curr_st}
            if (kind := target_kinds.get(rule)) is not None:
                extra["unknown_kind"] = kind
            ambiguous.append(
                _ambiguous_entry(
                    reason_unk,
                    [*base_reasons, reason_unk],
                    oids,
                    nids,
                    old_findings,
                    new_findings,
                    extra,
                )
            )
        elif target_holds.get(rule) and ctx.before_holds.get(rule) != ctx.after_holds.get(rule):
            unmatched.remove(fid)
            extra = {
                "previous_rule_hold_count": len(ctx.before_holds.get(rule, ())),
                "current_rule_hold_count": len(ctx.after_holds.get(rule, ())),
            }
            ambiguous.append(
                _ambiguous_entry(
                    "rule_hold_changed",
                    [*base_reasons, "rule_hold_changed"],
                    oids,
                    nids,
                    old_findings,
                    new_findings,
                    extra,
                )
            )
        elif base_reasons:
            unmatched.remove(fid)
            ambiguous.append(
                _ambiguous_entry(
                    base_reasons[0], list(base_reasons), oids, nids, old_findings, new_findings
                )
            )


def _group_by_symbol(
    ids: list[str], syms: Mapping[str, tuple[str, ...] | None]
) -> tuple[dict[tuple[str, ...], list[str]], list[str]]:
    groups: dict[tuple[str, ...], list[str]] = defaultdict(list)
    missing: list[str] = []
    for fid in ids:
        if (sym := syms.get(fid)) is not None:
            groups[sym].append(fid)
        else:
            missing.append(fid)
    return groups, missing


def classify_unmatched(
    old_only: set[str],
    new_only: set[str],
    old_findings: dict[str, Row],
    new_findings: dict[str, Row],
    *,
    contract_revision_changed: bool,
    coverage_changed: bool | None,
    engine_changed: bool | None = None,
    engine_unknown: bool = False,
    before_rule_statuses: Mapping[str, str] | None = None,
    after_rule_statuses: Mapping[str, str] | None = None,
    before_unknown_kinds: Mapping[str, str] | None = None,
    after_unknown_kinds: Mapping[str, str] | None = None,
    before_rule_holds: Mapping[str, tuple[object, ...]] | None = None,
    after_rule_holds: Mapping[str, tuple[object, ...]] | None = None,
    old_enclosing: Mapping[str, tuple[str, ...] | None] | None = None,
    new_enclosing: Mapping[str, tuple[str, ...] | None] | None = None,
) -> MatchResult:
    """Match unmatched old and new finding IDs while preserving multiplicity and uncertainty."""
    base_reasons = _uncertainty_reasons(
        contract_revision_changed=contract_revision_changed,
        coverage_changed=coverage_changed,
        engine_changed=engine_changed,
        engine_unknown=engine_unknown,
    )
    old_syms = old_enclosing or {}
    new_syms = new_enclosing or {}
    old_groups: dict[tuple[object, ...], list[str]] = defaultdict(list)
    new_groups: dict[tuple[object, ...], list[str]] = defaultdict(list)
    unmatched_old: set[str] = set()
    unmatched_new: set[str] = set()
    moved: list[Row] = []
    id_changed: list[Row] = []
    ambiguous: list[Row] = []

    def _pair(old_id: str, new_id: str) -> None:
        old_row, new_row = old_findings[old_id], new_findings[new_id]
        old_sym, new_sym = old_syms.get(old_id), new_syms.get(new_id)
        if old_sym is not None and new_sym is not None and old_sym != new_sym:
            # Proven distinct enclosing symbols never form a moved pair, even beside None rows.
            unmatched_old.add(old_id)
            unmatched_new.add(new_id)
            return
        reasons = list(base_reasons)
        if _all_locations(old_row) is None or _all_locations(new_row) is None:
            reasons.append("missing_location")
        if not evidence_ids(old_row) or not evidence_ids(new_row):
            reasons.append("missing_evidence")
        if old_sym is None or new_sym is None:
            reasons.append("missing_enclosing_symbol")
        if reasons:
            ambiguous.append(
                _ambiguous_entry(
                    reasons[0], reasons, [old_id], [new_id], old_findings, new_findings
                )
            )
        else:
            entry = _moved_entry(old_id, old_row, new_id, new_row, old_sym, new_sym)
            (moved if entry["location_changed"] else id_changed).append(entry)

    for fid in sorted(old_only):
        key = _match_key(old_findings[fid])
        if key is None:
            unmatched_old.add(fid)
        else:
            old_groups[key].append(fid)
    for fid in sorted(new_only):
        key = _match_key(new_findings[fid])
        if key is None:
            unmatched_new.add(fid)
        else:
            new_groups[key].append(fid)

    for key in sorted(old_groups.keys() | new_groups.keys(), key=repr):
        o_ids = old_groups.get(key, [])
        n_ids = new_groups.get(key, [])
        if not o_ids:
            unmatched_new.update(n_ids)
            continue
        if not n_ids:
            unmatched_old.update(o_ids)
            continue
        # Pair symbols proven on both sides so a sibling None-symbol row cannot poison them.
        o_by_sym, o_none = _group_by_symbol(o_ids, old_syms)
        n_by_sym, n_none = _group_by_symbol(n_ids, new_syms)
        if not o_none and not n_none:
            subgroups = [
                (o_by_sym.get(sym, []), n_by_sym.get(sym, []))
                for sym in sorted(o_by_sym.keys() | n_by_sym.keys())
            ]
        else:
            shared = sorted(o_by_sym.keys() & n_by_sym.keys())
            subgroups = [(o_by_sym[sym], n_by_sym[sym]) for sym in shared]
            left_o = o_none + [i for s, ids in o_by_sym.items() if s not in shared for i in ids]
            left_n = n_none + [i for s, ids in n_by_sym.items() if s not in shared for i in ids]
            subgroups.append((left_o, left_n))
        for idx, (sub_o, sub_n) in enumerate(subgroups):
            has_leftover = bool(o_none or n_none) and idx < len(subgroups) - 1
            if not sub_o:
                (left_n.extend if has_leftover and o_none else unmatched_new.update)(sub_n)
                continue
            if not sub_n:
                (left_o.extend if has_leftover and n_none else unmatched_old.update)(sub_o)
                continue
            if len(sub_o) == 1 and len(sub_n) == 1:
                _pair(sub_o[0], sub_n[0])
                continue
            # Anchor unique identical full-location pairs first (e.g. unchanged site + duplicate).
            old_by_loc: dict[tuple[tuple[object, ...], ...], list[str]] = defaultdict(list)
            new_by_loc: dict[tuple[tuple[object, ...], ...], list[str]] = defaultdict(list)
            for oid in sub_o:
                if (anc := _location_anchor(_all_locations(old_findings[oid]))) is not None:
                    old_by_loc[anc].append(oid)
            for nid in sub_n:
                if (anc := _location_anchor(_all_locations(new_findings[nid]))) is not None:
                    new_by_loc[anc].append(nid)
            paired_old: set[str] = set()
            paired_new: set[str] = set()
            for anc in sorted(old_by_loc.keys() & new_by_loc.keys(), key=repr):
                oh, nh = old_by_loc[anc], new_by_loc[anc]
                if len(oh) == 1 and len(nh) == 1:
                    _pair(oh[0], nh[0])
                    paired_old.add(oh[0])
                    paired_new.add(nh[0])
            rem_o = [oid for oid in sub_o if oid not in paired_old]
            rem_n = [nid for nid in sub_n if nid not in paired_new]
            if not rem_o:
                (left_n.extend if has_leftover and o_none else unmatched_new.update)(rem_n)
            elif not rem_n:
                (left_o.extend if has_leftover and n_none else unmatched_old.update)(rem_o)
            elif len(rem_o) == 1 and len(rem_n) == 1:
                _pair(rem_o[0], rem_n[0])
            elif has_leftover and (
                (len(rem_o) > len(rem_n) and n_none) or (len(rem_n) > len(rem_o) and o_none)
            ):
                left_o.extend(rem_o)
                left_n.extend(rem_n)
            else:
                reasons = [*base_reasons, "ambiguous_multiplicity"]
                ambiguous.append(
                    _ambiguous_entry(reasons[0], reasons, rem_o, rem_n, old_findings, new_findings)
                )

    ctx = _RuleContext(
        before_states=before_rule_statuses or {},
        after_states=after_rule_statuses or {},
        before_kinds=before_unknown_kinds or {},
        after_kinds=after_unknown_kinds or {},
        before_holds=before_rule_holds or {},
        after_holds=after_rule_holds or {},
    )
    _flag_unpaired(
        unmatched_old, old_findings, new_findings, base_reasons, ambiguous, ctx, is_old=True
    )
    _flag_unpaired(
        unmatched_new, old_findings, new_findings, base_reasons, ambiguous, ctx, is_old=False
    )

    def _ids(row: Row, field: str) -> tuple[str, ...]:
        raw = row[field]
        return tuple(str(x) for x in raw) if isinstance(raw, list) else ()

    moved.sort(key=lambda r: (str(r["previous_id"]), str(r["current_id"])))
    id_changed.sort(key=lambda r: (str(r["previous_id"]), str(r["current_id"])))
    ambiguous.sort(key=lambda r: (_ids(r, "old_ids"), _ids(r, "new_ids")))
    return MatchResult(moved, id_changed, ambiguous, unmatched_old, unmatched_new)
