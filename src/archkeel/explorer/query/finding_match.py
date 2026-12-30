# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Classify unmatched Core finding IDs as moved, ambiguous, or unpaired without guessing."""

from __future__ import annotations

from collections import defaultdict
from dataclasses import dataclass

from ..records.locations import Row

MATCH_GROUPS = ("newly_reported", "no_longer_reported", "persisting", "moved", "ambiguous_matches")


@dataclass(frozen=True, slots=True)
class MatchResult:
    """Exact partition of unmatched old and new finding IDs by location-free evidence."""

    moved: list[Row]
    ambiguous: list[Row]
    unmatched_old_ids: set[str]
    unmatched_new_ids: set[str]


def _valid_location(item: object) -> dict[str, object] | None:
    if (
        not isinstance(item, dict)
        or not isinstance(item.get("path"), str)
        or not item["path"]
        or type(item.get("line")) is not int
        or item["line"] < 1
    ):
        return None
    return item


def _all_locations(row: Row) -> list[dict[str, object]] | None:
    """Return all validated source locations, or None if missing or any entry is invalid."""
    locations = row.get("locations")
    if not isinstance(locations, list) or not locations:
        return None
    validated: list[dict[str, object]] = []
    for item in locations:
        loc = _valid_location(item)
        if loc is None:
            return None
        validated.append(loc)
    return validated


def first_location(row: Row) -> dict[str, object] | None:
    """Return the first valid source location `{path, line, ...}` or None."""
    locations = row.get("locations")
    if not isinstance(locations, list) or not locations:
        return None
    return _valid_location(locations[0])


def _location_anchor(locs: list[dict[str, object]] | None) -> tuple[tuple[object, ...], ...] | None:
    if locs is None:
        return None
    return tuple(
        (loc["path"], loc["line"], col if type(col := loc.get("column")) is int else None)
        for loc in locs
    )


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


def _evidence_ids(row: Row) -> list[str]:
    raw = row.get("evidence")
    if not isinstance(raw, list):
        return []
    return [item for item in raw if isinstance(item, str) and item]


def _uncertainty_reasons(
    *,
    contract_revision_changed: bool,
    coverage_changed: bool | None,
    engine_changed: bool | None,
    engine_one_sided_unknown: bool,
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
    elif engine_one_sided_unknown:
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
        "previous_evidence": _evidence_ids(old_row),
        "current_evidence": _evidence_ids(new_row),
        "previous_location": old_locs[0] if old_locs else None,
        "current_location": new_locs[0] if new_locs else None,
        "previous_locations": old_locs,
        "current_locations": new_locs,
        "previous_locations_count": len(old_locs),
        "current_locations_count": len(new_locs),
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
    *,
    previous_rule_status: str | None = None,
    current_rule_status: str | None = None,
    unknown_kind: str | None = None,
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
    if previous_rule_status is not None or current_rule_status is not None:
        entry["previous_rule_status"] = previous_rule_status
        entry["current_rule_status"] = current_rule_status
    if unknown_kind is not None:
        entry["unknown_kind"] = unknown_kind
    return entry


def _pair_or_flag(
    old_id: str,
    new_id: str,
    old_findings: dict[str, Row],
    new_findings: dict[str, Row],
    base_reasons: list[str],
    moved: list[Row],
    ambiguous: list[Row],
    old_sym: tuple[str, ...] | None,
    new_sym: tuple[str, ...] | None,
    unmatched_old: set[str],
    unmatched_new: set[str],
) -> None:
    old_row, new_row = old_findings[old_id], new_findings[new_id]
    if old_sym is not None and new_sym is not None and old_sym != new_sym:
        # Proven distinct enclosing symbols never form a moved pair, even beside None rows.
        unmatched_old.add(old_id)
        unmatched_new.add(new_id)
        return
    reasons = list(base_reasons)
    if _all_locations(old_row) is None or _all_locations(new_row) is None:
        reasons.append("missing_location")
    if not _evidence_ids(old_row) or not _evidence_ids(new_row):
        reasons.append("missing_evidence")
    if old_sym is None or new_sym is None:
        reasons.append("missing_enclosing_symbol")
    if reasons:
        ambiguous.append(
            _ambiguous_entry(reasons[0], reasons, [old_id], [new_id], old_findings, new_findings)
        )
    else:
        moved.append(_moved_entry(old_id, old_row, new_id, new_row, old_sym, new_sym))


def classify_unmatched(
    old_only: set[str],
    new_only: set[str],
    old_findings: dict[str, Row],
    new_findings: dict[str, Row],
    *,
    contract_revision_changed: bool,
    coverage_changed: bool | None,
    engine_changed: bool | None = None,
    engine_one_sided_unknown: bool = False,
    before_rule_statuses: dict[str, str] | None = None,
    after_rule_statuses: dict[str, str] | None = None,
    before_unknown_kinds: dict[str, str] | None = None,
    after_unknown_kinds: dict[str, str] | None = None,
    old_enclosing: dict[str, tuple[str, ...] | None] | None = None,
    new_enclosing: dict[str, tuple[str, ...] | None] | None = None,
) -> MatchResult:
    """Match unmatched old and new finding IDs while preserving multiplicity and uncertainty."""
    base_reasons = _uncertainty_reasons(
        contract_revision_changed=contract_revision_changed,
        coverage_changed=coverage_changed,
        engine_changed=engine_changed,
        engine_one_sided_unknown=engine_one_sided_unknown,
    )
    old_syms = old_enclosing or {}
    new_syms = new_enclosing or {}
    old_groups: dict[tuple[object, ...], list[str]] = defaultdict(list)
    new_groups: dict[tuple[object, ...], list[str]] = defaultdict(list)
    unmatched_old: set[str] = set()
    unmatched_new: set[str] = set()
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

    moved: list[Row] = []
    ambiguous: list[Row] = []
    for key in sorted(old_groups.keys() | new_groups.keys(), key=repr):
        o_ids = old_groups.get(key, [])
        n_ids = new_groups.get(key, [])
        if not o_ids:
            unmatched_new.update(n_ids)
            continue
        if not n_ids:
            unmatched_old.update(o_ids)
            continue
        # When every row has a proven enclosing symbol, never pair across different symbols.
        if all(old_syms.get(i) is not None for i in o_ids) and all(
            new_syms.get(i) is not None for i in n_ids
        ):
            o_by_sym: dict[tuple[str, ...], list[str]] = defaultdict(list)
            n_by_sym: dict[tuple[str, ...], list[str]] = defaultdict(list)
            for oid in o_ids:
                sym = old_syms[oid]
                assert sym is not None
                o_by_sym[sym].append(oid)
            for nid in n_ids:
                sym = new_syms[nid]
                assert sym is not None
                n_by_sym[sym].append(nid)
            subgroups = [
                (o_by_sym.get(sym, []), n_by_sym.get(sym, []))
                for sym in sorted(o_by_sym.keys() | n_by_sym.keys())
            ]
        else:
            subgroups = [(o_ids, n_ids)]
        for sub_o, sub_n in subgroups:
            if not sub_o:
                unmatched_new.update(sub_n)
                continue
            if not sub_n:
                unmatched_old.update(sub_o)
                continue
            if len(sub_o) == 1 and len(sub_n) == 1:
                _pair_or_flag(
                    sub_o[0],
                    sub_n[0],
                    old_findings,
                    new_findings,
                    base_reasons,
                    moved,
                    ambiguous,
                    old_syms.get(sub_o[0]),
                    new_syms.get(sub_n[0]),
                    unmatched_old,
                    unmatched_new,
                )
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
                    _pair_or_flag(
                        oh[0],
                        nh[0],
                        old_findings,
                        new_findings,
                        base_reasons,
                        moved,
                        ambiguous,
                        old_syms.get(oh[0]),
                        new_syms.get(nh[0]),
                        unmatched_old,
                        unmatched_new,
                    )
                    paired_old.add(oh[0])
                    paired_new.add(nh[0])
            rem_o = [oid for oid in sub_o if oid not in paired_old]
            rem_n = [nid for nid in sub_n if nid not in paired_new]
            if not rem_o:
                unmatched_new.update(rem_n)
            elif not rem_n:
                unmatched_old.update(rem_o)
            elif len(rem_o) == 1 and len(rem_n) == 1:
                _pair_or_flag(
                    rem_o[0],
                    rem_n[0],
                    old_findings,
                    new_findings,
                    base_reasons,
                    moved,
                    ambiguous,
                    old_syms.get(rem_o[0]),
                    new_syms.get(rem_n[0]),
                    unmatched_old,
                    unmatched_new,
                )
            else:
                reasons = [*base_reasons, "ambiguous_multiplicity"]
                ambiguous.append(
                    _ambiguous_entry(reasons[0], reasons, rem_o, rem_n, old_findings, new_findings)
                )

    before_states = before_rule_statuses or {}
    after_states = after_rule_statuses or {}
    before_kinds = before_unknown_kinds or {}
    after_kinds = after_unknown_kinds or {}
    for oid in sorted(unmatched_old):
        rule = old_findings[oid].get("rule")
        if isinstance(rule, str) and (after_states.get(rule) == "UNKNOWN" or rule in after_kinds):
            unmatched_old.remove(oid)
            reasons = [*base_reasons, "rule_unknown"]
            ambiguous.append(
                _ambiguous_entry(
                    "rule_unknown",
                    reasons,
                    [oid],
                    [],
                    old_findings,
                    new_findings,
                    previous_rule_status=before_states.get(rule),
                    current_rule_status=after_states.get(rule) or "UNKNOWN",
                    unknown_kind=after_kinds.get(rule),
                )
            )
    for nid in sorted(unmatched_new):
        rule = new_findings[nid].get("rule")
        if isinstance(rule, str) and (before_states.get(rule) == "UNKNOWN" or rule in before_kinds):
            unmatched_new.remove(nid)
            reasons = [*base_reasons, "rule_was_unknown"]
            ambiguous.append(
                _ambiguous_entry(
                    "rule_was_unknown",
                    reasons,
                    [],
                    [nid],
                    old_findings,
                    new_findings,
                    previous_rule_status=before_states.get(rule) or "UNKNOWN",
                    current_rule_status=after_states.get(rule),
                    unknown_kind=before_kinds.get(rule),
                )
            )

    def _ids(row: Row, field: str) -> tuple[str, ...]:
        raw = row[field]
        return tuple(str(x) for x in raw) if isinstance(raw, list) else ()

    moved.sort(key=lambda r: (str(r["previous_id"]), str(r["current_id"])))
    ambiguous.sort(key=lambda r: (_ids(r, "old_ids"), _ids(r, "new_ids")))
    return MatchResult(moved, ambiguous, unmatched_old, unmatched_new)
