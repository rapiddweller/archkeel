# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Canonical verdict row models, finding projection, snapshot element linking, and bounded holds.

One source of truth shared by `verification()` and `findings()` so both surfaces expose the exact
same Core finding fields and snapshot element links.
"""

from __future__ import annotations

import hashlib
import json
import sqlite3
from collections.abc import Iterable, Mapping
from dataclasses import dataclass
from enum import StrEnum

from .explorer_source import Row

CANONICAL_FINDING_FIELDS: tuple[str, ...] = (
    "id",
    "rule",
    "status",
    "source_component",
    "target_component",
    "source",
    "target",
    "observed_binding",
    "contract_declaration",
    "cause",
    "evidence",
    "locations",
    "origin",
    "guidance",
    "rationale",
    "from_declared_reach",
    "declared_by",
    "members",
    "path",
)


class Basis(StrEnum):
    """How sure ArchKeel is about one row. Nothing is inferred."""

    PROVEN = "proven"
    # The row rests on a possible import that the contract declares, not on an observed one.
    DECLARED = "declared"
    UNKNOWN = "unknown"


@dataclass(frozen=True, slots=True)
class Finding:
    """One violation of a rule, as the core reported it."""

    rule: str
    subject: str
    at: str | None
    basis: Basis
    components: tuple[str, ...]
    detail: Mapping[str, object] | None = None
    canonical: Mapping[str, object] | None = None


@dataclass(frozen=True, slots=True)
class Unknown:
    """One part that the core did not decide. A gap or undecided rule is never proven."""

    kind: str
    subject: str
    reason: str
    at: str | None
    action: str | None = None
    fact_id: str | None = None
    evidence: tuple[str, ...] = ()
    part: str | None = None
    subjects: tuple[str, ...] | None = None
    detail: str | None = None
    rule: str | None = None
    why: str | None = None
    missing: str | None = None
    holds: tuple[object, ...] = ()
    holds_total: int | None = None
    holds_truncated: bool = False
    guidance: str | None = None
    rationale: str | None = None


@dataclass(frozen=True, slots=True)
class VerdictRows:
    """The verdict of one scan, ready to store."""

    status: str
    exit_code: int
    rules_violated: int
    unknown_rules: int
    contract_digest: str | None
    rationales: Mapping[str, str]
    findings: tuple[Finding, ...]
    unknowns: tuple[Unknown, ...]
    # Digest of each file that the scan assessed, to tell later whether the verdict is stale.
    sources: Mapping[str, str]
    # The paths that the scan left out as test sources (AD-1119).
    excluded: tuple[str, ...] = ()
    rules: tuple[Mapping[str, object], ...] = ()
    presentation: Mapping[str, object] | None = None


_ORIGIN_BASIS: Mapping[str, Basis] = {
    "observed": Basis.PROVEN,
    "declared": Basis.DECLARED,
    "unspecified": Basis.UNKNOWN,
}


def _element(db: sqlite3.Connection, kind: str, name: object) -> str | None:
    """The id of the one element of this kind and name; `None` when none or several match."""
    if not isinstance(name, str):
        return None
    rows = db.execute("SELECT id FROM element WHERE kind=? AND name=?", (kind, name)).fetchall()
    return str(rows[0][0]) if len(rows) == 1 else None


def _module_element(db: sqlite3.Connection, name: object) -> str | None:
    """The snapshot id of one module by direct single-part id or unique part-qualified name."""
    if not isinstance(name, str) or not name:
        return None
    direct = f"module:{name}"
    if db.execute("SELECT 1 FROM element WHERE id=?", (direct,)).fetchone() is not None:
        return direct
    return _element(db, "module", name)


def _has_elements(db: sqlite3.Connection) -> bool:
    return (
        db.execute("SELECT 1 FROM sqlite_schema WHERE type='table' AND name='element'").fetchone()
        is not None
    )


def _located_finding(db: sqlite3.Connection, finding: object) -> object:
    """Attach snapshot element ids to one published finding without modifying Core fields.

    The key of the core is a component id, the key of the snapshot is an element id, and the two
    differ. Core fields stay verbatim so `verification()` reproduces the published frame rows.
    """
    if not isinstance(finding, dict):
        return finding
    has_elements = _has_elements(db)
    return finding | {
        "source_element": _element(db, "component", finding.get("source_component"))
        if has_elements
        else None,
        "target_element": _element(db, "component", finding.get("target_component"))
        if has_elements
        else None,
        "source_module_element": _module_element(db, finding.get("source"))
        if has_elements
        else None,
    }


def canonical_finding_fields(finding: Mapping[str, object]) -> dict[str, object]:
    """Copy every published field of one Core verification finding without dropping or renaming."""
    normalized: dict[str, object] = {
        "id": None,
        "status": "FAIL",
        "source_component": None,
        "target_component": None,
        "target": None,
        "observed_binding": None,
        "contract_declaration": None,
        "evidence": [],
        "locations": [],
        "origin": "unspecified",
        "guidance": None,
        "rationale": None,
        "from_declared_reach": False,
        "declared_by": [],
        "members": None,
        "path": [],
    }
    normalized.update(finding)
    return normalized


def finding_subject(finding: Mapping[str, object]) -> str:
    """Display subject of one canonical finding: `source` or `source -> target`."""
    source = str(finding.get("source", ""))
    target = finding.get("target")
    return source if target is None else f"{source} -> {target}"


def finding_at(finding: Mapping[str, object]) -> str | None:
    """First published `path:line` site of one canonical finding, or `None` when none exists."""
    locations = finding.get("locations")
    if not isinstance(locations, list):
        return None
    for place in locations:
        if isinstance(place, Mapping):
            path = place.get("path")
            line = place.get("line")
            if isinstance(path, str) and type(line) is int:
                return f"{path}:{line}"
    return None


def finding_basis(origin: object) -> Basis:
    """Map the canonical `origin` word to the summary `basis` enum."""
    if isinstance(origin, str):
        return _ORIGIN_BASIS.get(origin, Basis.UNKNOWN)
    return Basis.UNKNOWN


def finding_components(finding: Mapping[str, object], extra: Iterable[str] = ()) -> tuple[str, ...]:
    """All component ids involved in one finding (source, target, owning, cycle participants)."""
    found: set[str] = set()
    for key in ("source_component", "target_component", "component"):
        value = finding.get(key)
        if isinstance(value, str) and value:
            found.add(value)
    for item in extra:
        if item:
            found.add(item)
    return tuple(sorted(found))


def finding_sort_key(finding: Finding) -> tuple[str, str, str, str, str]:
    """Deterministic sort order for stored violations across identical runs."""
    canonical = finding.canonical or {}
    return (
        finding.rule,
        finding.subject,
        finding.at or "",
        str(canonical.get("id") or ""),
        str(canonical.get("cause") or ""),
    )


def finding_row_body(finding: Finding) -> Row:
    """Serialize one finding for SQLite storage with canonical fields and indexed components."""
    canonical = None if finding.canonical is None else canonical_finding_fields(finding.canonical)
    components = (
        finding.components
        if canonical is None
        else finding_components(canonical, finding.components)
    )
    return {
        **(canonical or {}),
        "rule": finding.rule,
        "basis": finding.basis,
        "subject": finding.subject,
        **({} if finding.at is None else {"at": finding.at}),
        "components": components,
        **({} if finding.detail is None else {"detail": finding.detail}),
    }


def present_finding(db: sqlite3.Connection, item: Row) -> Row:
    """Strip internal index keys and attach snapshot element links via the shared projection."""
    cleaned = {key: value for key, value in item.items() if key != "components"}
    if "source" in cleaned:
        located = _located_finding(db, cleaned)
        if isinstance(located, dict):
            return located
    return cleaned


def unknown_row_body(unknown: Unknown) -> Row:
    """Serialize one gap or undecided rule for SQLite storage without dropping canonical fields."""
    optional = (
        ("action", unknown.action),
        ("part", unknown.part),
        ("subjects", unknown.subjects),
        ("detail", unknown.detail),
    )
    body: Row = {
        "kind": unknown.kind,
        "basis": Basis.UNKNOWN,
        "subject": unknown.subject,
        "reason": unknown.reason,
        **({} if unknown.at is None else {"at": unknown.at}),
        **{field: value for field, value in optional if value is not None},
    }
    if unknown.fact_id is not None:
        body |= {"fact_id": unknown.fact_id, "evidence_ids": unknown.evidence}
    if unknown.rule is not None:
        body |= {
            "rule": unknown.rule,
            "why": unknown.why,
            "missing": unknown.missing,
            "holds": list(unknown.holds),
            "guidance": unknown.guidance,
            "rationale": unknown.rationale,
        }
        if unknown.holds_truncated:
            body |= {"holds_total": unknown.holds_total, "holds_truncated": True}
    return body


def unknown_rule_row(entry: Mapping[str, object], budget: int) -> Unknown:
    """Build one `Unknown` row from a canonical `frame["verification"]["unknown"]` entry."""
    rule = str(entry.get("rule", ""))
    why = entry.get("why")
    why_text = why if isinstance(why, str) else None
    missing = entry.get("missing")
    missing_text = missing if isinstance(missing, str) else None
    guidance = entry.get("guidance")
    guidance_text = guidance if isinstance(guidance, str) else None
    rationale = entry.get("rationale")
    rationale_text = rationale if isinstance(rationale, str) else None
    holds, holds_total, holds_truncated = bound_holds(entry.get("holds"), budget)
    first_hold_reason = next(
        (
            reason
            for hold in holds
            if isinstance(hold, Mapping)
            and isinstance(reason := hold.get("reason"), str)
            and reason
        ),
        None,
    )
    reason = missing_text or first_hold_reason or why_text or "rule undecided"
    return Unknown(
        kind="rule_unknown",
        subject=rule,
        reason=reason,
        at=None,
        action=guidance_text,
        rule=rule,
        why=why_text,
        missing=missing_text,
        holds=holds,
        holds_total=holds_total,
        holds_truncated=holds_truncated,
        guidance=guidance_text,
        rationale=rationale_text,
    )


def bound_holds(holds: object, budget: int) -> tuple[tuple[object, ...], int, bool]:
    """Keep rule holds whole when within `budget` bytes, else cap to preserve response bounds."""
    if not isinstance(holds, list):
        return (), 0, False
    total = len(holds)
    if not total:
        return (), 0, False
    if len(json.dumps(holds).encode()) <= budget:
        return tuple(holds), total, False
    kept: list[object] = []
    for item in holds:
        candidate = [*kept, item]
        if kept and len(json.dumps(candidate).encode()) > budget:
            break
        kept.append(item)
    return tuple(kept), total, len(kept) < total


_HEX = frozenset("0123456789abcdef")


def _is_sha256_text(value: object) -> bool:
    return isinstance(value, str) and len(value) == 64 and all(ch in _HEX for ch in value)


def _cursor_scope(snapshot: str, *parts: object) -> str:
    payload = json.dumps([snapshot, *parts], separators=(",", ":")).encode()
    return hashlib.sha256(payload).hexdigest()[:16]


def _parse_cursor(cursor: str, scope: str, total: int, label: str) -> int:
    if not cursor:
        return 0
    head, sep, tail = cursor.partition(":")
    if sep != ":" or head != scope or not tail.isascii() or not tail.isdecimal():
        raise ValueError(f"stale or invalid {label} cursor for this snapshot and scope")
    offset = int(tail)
    if offset >= total:
        raise ValueError(f"stale or invalid {label} cursor for this snapshot and scope")
    return offset


def _binding_matches(observed: str | None, pattern: str) -> bool:
    if not observed or not pattern:
        return False
    if observed == pattern:
        return True
    norm_obs, norm_pat = observed.replace(":", "."), pattern.replace(":", ".")
    return norm_obs == norm_pat or norm_obs.startswith(norm_pat + ".")


def _uses_allows(grant: Row, pattern: str, binding: str) -> bool:
    norm_obs, norm_pat = binding.replace(":", "."), pattern.replace(":", ".")
    if not binding or not pattern or not norm_obs.startswith(norm_pat + "."):
        return False
    member = norm_obs[len(norm_pat) + 1 :].partition(".")[0]
    pat_type = pattern.rpartition(":")[2] or pattern.rsplit(".", 1)[-1]
    for entry in _dict_list(grant.get("uses")):
        u_type, u_bind = str(entry.get("type") or ""), str(entry.get("type_binding") or "")
        if (u_type == pat_type or (u_bind and u_bind.replace(":", ".") == norm_pat)) and (
            member in _str_list(entry.get("members"))
        ):
            return True
    return False


def _finding_binding_matches(site: Row, f_obs: str, exact_site: bool) -> bool:
    binding = str(site.get("binding") or "")
    target_mod = str(site.get("target_module") or "")
    if ":" not in f_obs:
        return not target_mod or f_obs == target_mod or _binding_matches(binding, f_obs)
    f_mod, _, f_tail = f_obs.partition(":")
    if not f_tail.startswith(("uses:", "opaque:")):
        return _binding_matches(binding, f_obs)
    member_ref = f_tail.partition(":")[2]
    type_name, _, _ = member_ref.partition(".")
    if _binding_matches(binding, f"{f_mod}:{member_ref}"):
        return True
    return exact_site and target_mod == f_mod and binding == f"{f_mod}:{type_name}"


def _matching_findings(site: Row, findings: list[Row]) -> list[Row]:
    """Match an observed access site to Eval findings without overriding symbol bindings."""
    raw_ev = site.get("evidence_ids")
    ev = set(raw_ev) if isinstance(raw_ev, list) else set()
    raw_locs = site.get("locations")
    locs = (
        {(loc.get("path"), loc.get("line")) for loc in raw_locs if isinstance(loc, dict)}
        if isinstance(raw_locs, list)
        else set()
    )
    src_mod = str(site.get("source_module") or "")
    src_comp, dst_comp = site.get("source_component"), site.get("target_component")
    matched: list[Row] = []
    for finding in findings:
        f_obs = finding.get("observed_binding")
        f_ev_raw = finding.get("evidence")
        f_ev = set(f_ev_raw) if isinstance(f_ev_raw, list) else set()
        f_locs_raw = finding.get("locations")
        f_locs = (
            {(p.get("path"), p.get("line")) for p in f_locs_raw if isinstance(p, dict)}
            if isinstance(f_locs_raw, list)
            else set()
        )
        site_match = bool(ev & f_ev) or bool(locs & f_locs)
        pair_match = (
            finding.get("source_component") == src_comp
            and finding.get("target_component") == dst_comp
        )
        specific = (
            isinstance(f_obs, str) and ":" in f_obs and _finding_binding_matches(site, f_obs, False)
        )
        if not site_match and not (pair_match and (specific or not (f_ev or f_locs))):
            continue
        if isinstance(f_obs, str) and f_obs:
            if not _finding_binding_matches(site, f_obs, site_match or not (f_ev or f_locs)):
                continue
        elif finding.get("source") and src_mod and finding.get("source") != src_mod:
            continue
        matched.append(finding)
    return matched


def _str_list(value: object) -> list[str]:
    return [item for item in value if isinstance(item, str)] if isinstance(value, list) else []


def _dict_list(value: object) -> list[Row]:
    return [item for item in value if isinstance(item, dict)] if isinstance(value, list) else []


def _matching_grant(site: Row, grants: list[Row]) -> tuple[Row, str | None] | None:
    """Return the active `(grant, granted_operation)` covering `site`, or `None`."""
    src_comp, dst_comp = site.get("source_component"), site.get("target_component")
    binding, target_mod = str(site.get("binding") or ""), str(site.get("target_module") or "")
    norm_obs, sym = binding.replace(":", "."), str(site.get("symbol") or "")
    for grant in grants:
        if grant.get("lifecycle") == "planned":
            continue
        if grant["consumer"] != src_comp or grant["provider"] != dst_comp:
            continue
        through_list = _str_list(grant.get("through"))
        ops_list = _str_list(grant.get("granted_operations"))
        for idx, pat in enumerate(through_list):
            if (
                norm_obs == pat.replace(":", ".")
                or (target_mod and pat == target_mod and "." not in sym)
                or _uses_allows(grant, pat, binding)
            ):
                return grant, (ops_list[idx] if idx < len(ops_list) else pat)
        for tbind in _str_list(grant.get("type_bindings")):
            if norm_obs == tbind.replace(":", ".") or _uses_allows(grant, tbind, binding):
                return grant, tbind
    return None
