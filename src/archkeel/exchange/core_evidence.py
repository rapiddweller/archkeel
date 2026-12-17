# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Read evidence metadata without interpreting rule semantics."""

from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from enum import StrEnum
from typing import Self

from .core_json import CoreError, as_count, as_object, as_text


@dataclass(frozen=True, slots=True)
class _PathStep:
    """One step of the closed path of a cycle: two members in import order, the number of imports
    and the evidence key of one of them (AD-786)."""

    source: str
    target: str
    imports: int
    evidence: str | None
    source_component: str | None
    target_component: str | None


@dataclass(frozen=True, slots=True)
class ViolationDetail:
    """One violation of a rule: source, target, cause and the keys of its evidence. A cycle adds
    its sorted members and its closed path; its source and target are its identity, no path."""

    source: str
    target: str | None
    cause: str
    evidence: tuple[str, ...]
    members: tuple[str, ...] | None = None
    path: tuple[_PathStep, ...] | None = None
    possible: bool = False
    value: int | None = None
    published: Mapping[str, object] | None = None


@dataclass(frozen=True, slots=True)
class Location:
    """A place in a source file: a path and a line."""

    path: str
    line: int
    evidence_id: str | None = None


@dataclass(frozen=True, slots=True)
class CollectionGap:
    """A part of the code that the collector could not read, with its reason and evidence."""

    kind: str
    subjects: tuple[str, ...]
    reason: str
    evidence: tuple[str, ...]
    id: str
    # The collector's free text beside the reason; no part of the gap key (AD-540).
    detail: str | None = None
    part: str | None = None


class _DecisionRole(StrEnum):
    """A contract decision role."""

    AGENT = "agent"
    ARCHITECT = "architect"


@dataclass(frozen=True, slots=True)
class WindowDecision:
    """The approval of one exact runtime site."""

    premise_id: str
    decided_by: _DecisionRole
    authored_by: _DecisionRole
    approved_by: str
    pattern_id: str | None = None

    @property
    def qualifier(self) -> str:
        """The verdict text for a passing row that uses this decision."""
        return (
            f"CONDITIONAL PASS under assumption {self.premise_id} (decided_by: {self.decided_by})"
        )

    @classmethod
    def read(cls, value: object) -> Self | None:
        """Read the approval when the core reports one."""
        if value is None:
            return None
        fields = as_object(value, "approval")
        try:
            return cls(
                as_text(fields["premise_id"], "approval.premise_id"),
                _DecisionRole(as_text(fields["decided_by"], "approval.decided_by")),
                _DecisionRole(as_text(fields["authored_by"], "approval.authored_by")),
                as_text(fields["approved_by"], "approval.approved_by"),
                (
                    as_text(fields["pattern_id"], "approval.pattern_id")
                    if "pattern_id" in fields
                    else None
                ),
            )
        except ValueError as error:
            raise CoreError("the core frame names an invalid approval role") from error


@dataclass(frozen=True, slots=True)
class Window:
    """A runtime effect, its status, and its first action."""

    id: str
    cause: str
    action: str
    evidence: tuple[str, ...]
    file: str | None
    line: int | None
    approval: WindowDecision | None = None
    read_path: str | None = None
    diagnosis: str | None = None

    @property
    def is_open(self) -> bool:
        """True if the window still needs a proof or approval."""
        return self.approval is None

    def at(self, locations: Mapping[str, Location]) -> str | None:
        """Read the observed site, with the direct file first when present."""
        if self.read_path is not None:
            return next(
                (
                    f"{site.path}:{site.line}"
                    for key in self.evidence
                    if (site := locations.get(key)) and site.path == self.read_path
                ),
                self.read_path,
            )
        if self.file is not None:
            return self.file if self.line is None else f"{self.file}:{self.line}"
        return next(
            (f"{site.path}:{site.line}" for key in self.evidence if (site := locations.get(key))),
            None,
        )


def read_windows(
    value: object, allow_open: Mapping[str, bool]
) -> tuple[dict[str, tuple[Window, ...]], dict[str, tuple[Window, ...]]]:
    """Read all findings and the view that needs a decision or has an approval."""
    findings = {
        rule: tuple(_window(row) for row in _list(rows, f"windows.{rule}"))
        for rule, rows in as_object(value, "windows").items()
    }
    for rule, rows in findings.items():
        if rule not in allow_open or (not allow_open[rule] and any(row.is_open for row in rows)):
            raise CoreError(f"the core frame has inconsistent windows for {rule}")
    return findings, findings


def check_inventory(
    frame: Mapping[str, object],
    windows: Mapping[str, tuple[Window, ...]],
    required: set[str],
    passing: set[str],
    violations: Mapping[str, int],
) -> None:
    """Compare the inventory with both projections, including a measured zero."""
    inventory = as_object(frame.get("window_inventory", {}), "window_inventory")
    if inventory.keys() != windows.keys() or not required <= inventory.keys():
        missing = (inventory.keys() ^ windows.keys()) | (required - inventory.keys())
        raise CoreError(f"inconsistent window inventory for {sorted(missing)}")
    for rule, rows in windows.items():
        item = as_object(inventory[rule], "window_inventory")
        if as_count(item.get("count"), "window_inventory.count") != len(rows):
            raise CoreError(f"window inventory count differs for {rule}")
        if rule in passing and item.get("complete") is not True:
            raise CoreError(f"incomplete window inventory for passing rule {rule}")
        observed = _strings(item.get("observations", []), "window_inventory.observations")
        open_ids = {window.id for window in rows if window.is_open}
        if len({window.id for window in rows}) != len(rows):
            raise CoreError(f"duplicate window for {rule}")
        if len(set(observed)) != len(observed) or not set(observed) <= open_ids:
            raise CoreError(f"inconsistent window observations for {rule}")
        holds = as_object(frame.get("rule_holds", {}), "rule_holds").get(rule, [])
        held = {
            key
            for value in _list(holds, "rule_holds")
            for key in _strings(as_object(value, "hold").get("gap_ids", []), "gap_ids")
        }
        unresolved = open_ids - set(observed)
        if violations.get(rule, 0) == 0 and rule not in passing and unresolved <= held:
            continue
        if len(unresolved) != violations.get(rule, 0):
            raise CoreError(f"open windows differ from the violation count for {rule}")
    result = as_object(frame["verification"], "verification")
    reported = _list(result.get("windows"), "verification.windows")
    expected = ((rule, window) for rule, rows in windows.items() for window in rows)
    if len(reported) != sum(map(len, windows.values())):
        raise CoreError("verification.windows differs from the window inventory count")
    for value, (rule, window) in zip(reported, expected, strict=True):
        row = as_object(value, "verification.windows")
        if (
            row.get("rule") != rule
            or row.get("id") != window.id
            or row.get("open") is not window.is_open
        ):
            raise CoreError(f"verification.windows differs from the window inventory for {rule}")


def _window(value: object) -> Window:
    row = as_object(value, "window")
    site = as_object(row["pattern_site"], "pattern_site") if "pattern_site" in row else None
    diagnosis = row.get("diagnosis")
    return Window(
        as_text(row["id"], "window.id"),
        as_text(row["cause"], "window.cause"),
        as_text(row["action"], "window.action"),
        _strings(row["evidence"], "window.evidence"),
        None if row["file"] is None else as_text(row["file"], "window.file"),
        None if row["line"] is None else as_count(row["line"], "window.line"),
        WindowDecision.read(row.get("approval")),
        None if site is None else as_text(site["path"], "pattern_site.path"),
        None if diagnosis is None else as_text(diagnosis, "window.diagnosis"),
    )


def read_window_links(
    value: object, windows: Mapping[str, tuple[Window, ...]]
) -> dict[str, tuple[str, ...]]:
    """Read the links after checking their counts and open window IDs."""
    known = {window.id for rows in windows.values() for window in rows if window.is_open}
    links: dict[str, tuple[str, ...]] = {}
    for rule, item in as_object(value, "rule_windows").items():
        row = as_object(item, f"rule_windows.{rule}")
        count = as_count(row["count"], "rule_windows.count")
        ids = _strings(row["ids"], "rule_windows.ids")
        if len(ids) != count or len(set(ids)) != count or not known.issuperset(ids):
            raise CoreError(f"invalid window links for {rule}")
        links[rule] = ids
    return links


def read_open_counts(
    published: object,
    windows: Mapping[str, tuple[Window, ...]],
    links: Mapping[str, tuple[str, ...]],
) -> dict[str, int]:
    """Read the open window count that the core publishes for each rule.

    The core owns the count (links first, then owned windows). Reject a publication that does not
    name exactly the rules with windows or links, or whose total or open count contradicts the
    frame. The frame is compared, not recounted for display.
    """
    counts: dict[str, int] = {}
    for value in _list(published, "verification.window_rules"):
        row = as_object(value, "verification.window_rules")
        rule = as_text(row["rule"], "verification.window_rules.rule")
        total = as_count(row["windows"], "verification.window_rules.windows")
        open_count = as_count(row["open"], "verification.window_rules.open")
        if rule in links:
            held, held_open = len(links[rule]), len(links[rule])
        else:
            held = len(windows.get(rule, ()))
            held_open = sum(window.is_open for window in windows.get(rule, ()))
        if rule in counts or total != held or open_count != held_open:
            raise CoreError(f"inconsistent published window count for {rule}")
        counts[rule] = open_count
    if counts.keys() != windows.keys() | links.keys():
        raise CoreError("the published window rules differ from the windows and links")
    return counts


def read_pattern_counts(
    value: object, windows: Mapping[str, tuple[Window, ...]]
) -> dict[str, dict[str, tuple[int, int]]]:
    """Check each pattern's count and exact list against the acceptance inventory."""
    counts: dict[str, dict[str, tuple[int, int]]] = {}
    for rule, raw in as_object(value, "window_patterns").items():
        if rule not in windows:
            raise CoreError(f"no window inventory for {rule}")
        groups: dict[str, set[str]] = {}
        for window in windows[rule]:
            if window.approval and window.approval.pattern_id:
                groups.setdefault(window.approval.pattern_id, set()).add(window.id)
        counts[rule] = {}
        for pattern, item in as_object(raw, f"window_patterns.{rule}").items():
            row = as_object(item, "window pattern")
            expected = as_count(row["expected"], "window pattern expected")
            accepted = as_object(row["accepted"], "window pattern accepted")
            count = as_count(accepted["count"], "window pattern count")
            ids = _strings(accepted["ids"], "window pattern ids")
            listed = set(ids)
            if (
                len(ids) != count
                or len(listed) != count
                or count > expected
                or listed != groups.pop(pattern, set())
            ):
                raise CoreError(f"invalid window pattern coverage for {pattern}")
            counts[rule][pattern] = (count, expected)
        if groups:
            raise CoreError(f"unlisted window pattern covers a site in {rule}")
    return counts


def check_rows(
    require_protocol: bool,
    unknown_kinds: Mapping[str, object],
    explained: Mapping[str, object],
    violations: Mapping[str, int],
    details: Mapping[str, Sequence[ViolationDetail]],
) -> None:
    """Check that the typed causes and violation details agree with the rule rows."""
    if require_protocol:
        if unknown_kinds.keys() != explained.keys():
            raise CoreError("the core frame UNKNOWN rules lack their typed cause kinds")
        for rule, count in violations.items():
            if len(details.get(rule, ())) != count:
                raise CoreError(f"the core frame FAIL rule {rule} lacks its violation details")
    if not details.keys() <= violations.keys():
        raise CoreError("the core frame gives violation details to a rule without violations")


def _list(value: object, where: str) -> list[object]:
    if not isinstance(value, list):
        raise CoreError(f"the core frame field {where} is not a list")
    return list(value)


def _strings(value: object, where: str) -> tuple[str, ...]:
    return tuple(as_text(item, where) for item in _list(value, where))


def read_details(value: object) -> dict[str, tuple[ViolationDetail, ...]]:
    """Read the violation rows of each rule."""
    result: dict[str, tuple[ViolationDetail, ...]] = {}
    for rule, rows in as_object(value, "details").items():
        details: list[ViolationDetail] = []
        for row in _list(rows, f"details.{rule}"):
            item = as_object(row, "detail")
            members = item.get("members")
            details.append(
                ViolationDetail(
                    as_text(item["source"], "detail.source"),
                    None if item["target"] is None else as_text(item["target"], "detail.target"),
                    as_text(item["cause"], "detail.cause"),
                    _strings(item["evidence"], "detail.evidence"),
                    None if members is None else _strings(members, "detail.members"),
                    _path(item["path"]) if "path" in item else None,
                    item.get("possible") is True,
                    as_count(item["value"], "detail.value") if "value" in item else None,
                    item,
                )
            )
        result[rule] = tuple(details)
    return result


def _path(value: object) -> tuple[_PathStep, ...]:
    steps = []
    for row in _list(value, "detail.path"):
        step = as_object(row, "detail.path")
        evidence = step["evidence"]
        steps.append(
            _PathStep(
                as_text(step["from"], "detail.path.from"),
                as_text(step["to"], "detail.path.to"),
                as_count(step["imports"], "detail.path.imports"),
                None if evidence is None else as_text(evidence, "detail.path.evidence"),
                as_text(step["source_component"], "detail.path.source_component")
                if step["source_component"] is not None
                else None,
                as_text(step["target_component"], "detail.path.target_component")
                if step["target_component"] is not None
                else None,
            )
        )
    return tuple(steps)


def read_locations(value: object) -> dict[str, Location]:
    """Read the table of source locations by evidence key."""
    result: dict[str, Location] = {}
    for key, row in as_object(value, "locations").items():
        item = as_object(row, "location")
        result[key] = Location(
            as_text(item["path"], "location.path"), as_count(item["line"], "location.line")
        )
    return result


def check_access_locations(verification: object, locations: Mapping[str, Location]) -> None:
    """Reject access evidence that cannot resolve to a source location."""
    result = as_object(verification, "verification")
    access = as_object(result.get("access_conformance", {}), "verification.access_conformance")
    for row in _list(access.get("items", []), "verification.access_conformance.items"):
        item = as_object(row, "verification.access_conformance.items[]")
        for key in _strings(item.get("evidence", []), "access_conformance.evidence"):
            if key not in locations:
                raise CoreError(f"the core frame has a missing source location for {key}")


def read_collection_gaps(value: object) -> tuple[CollectionGap, ...]:
    """Read the gaps of the collector."""
    gaps: list[CollectionGap] = []
    for row in _list(value, "collection_gaps"):
        item = as_object(row, "collection gap")
        gaps.append(
            CollectionGap(
                as_text(item.get("kind"), "collection gap.kind"),
                _strings(item.get("subjects"), "collection gap.subjects"),
                as_text(item.get("reason"), "collection gap.reason"),
                _strings(item.get("evidence"), "collection gap.evidence"),
                as_text(item.get("id"), "collection gap.id"),
                as_text(item["detail"], "collection gap.detail")
                if "detail" in item  # the core omits an absent detail; a null is no text
                else None,
                as_text(item["part"], "collection gap.part")
                if item.get("part") is not None
                else None,
            )
        )
    return tuple(gaps)


_MEANING = (
    "A resolved name counts here even without a definition link. "
    "Studio needs that link for a resolved call edge. Studio lists source candidates separately. "
    "An unresolved call has no proven target and is no edge. A call rule with insufficient "
    "evidence stays UNKNOWN. A proven violation yields FAIL. Import rules use import evidence."
)


def _percent(part: int, total: int) -> str:
    """`part` of `total` as a percentage with one decimal; no total is `n/a`, not 0."""
    return f"{100 * part / total:.1f}%" if total else "n/a"


def call_lines(measures: Mapping[str, int] | None, state: str | None = None) -> Sequence[str]:
    """The summary of how many calls the core resolved, or nothing when it did not measure.

    A joined run says `NOT_MEASURED`: the counts of one part do not state a system of several parts.
    An absent `measures` alone says nothing."""
    if state == "NOT_MEASURED":
        return [
            "Calls: NOT_MEASURED (the counts of one part do not state a system of several parts)."
        ]
    if measures is None:
        return []
    total, resolved = measures["calls_total"], measures["calls_resolved"]
    others = ", ".join(
        f"{measures[key]} {word}"
        for key, word in (
            ("calls_partial", "partly resolved"),
            ("calls_builtin", "builtin"),
            ("calls_external", "outside the scan"),
            ("calls_unresolved", "unresolved"),
        )
    )
    return [
        f"Calls: {resolved} of {total} resolved ({_percent(resolved, total)}); {others}.",
        _MEANING,
    ]
