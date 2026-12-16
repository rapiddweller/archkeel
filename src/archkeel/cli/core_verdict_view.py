# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""One renderer of the published verification result, in three styles.

Input: `verification` in the core frame (`src/native/report/src/verification.rs`). This module
reads it and decides nothing: it counts nothing, groups nothing and never maps a status. The core
published the counters, the findings, the gaps, the unknown rules and the premises.

Styles: `PLAIN` (no escape code; the default), `ANSI` (a terminal that allows colour) and
`MARKDOWN` (the GitHub job summary). A status is always a text label; colour only adds to it.
"""

from __future__ import annotations

import os
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from enum import StrEnum
from typing import Final, TextIO

from .core_words import GAP_ACTIONS, kind_label, plain, readable, unknown_cause

LABELS: Final = {
    "PASS": "PASS",
    "CONDITIONAL_PASS": "CONDITIONAL PASS",
    "UNKNOWN": "UNKNOWN",
    "FAIL": "FAIL",
}
_COLOURS: Final = {"PASS": "32", "CONDITIONAL_PASS": "33", "UNKNOWN": "33", "FAIL": "31"}
LISTED: Final = 20
GITHUB_SUMMARY: Final = "GITHUB_STEP_SUMMARY"


class Style(StrEnum):
    """How the result reads: plain text, a colour terminal or GitHub Markdown."""

    PLAIN = "plain"
    ANSI = "ansi"
    MARKDOWN = "markdown"


def terminal_style(stream: TextIO, environment: Mapping[str, str], *, no_color: bool) -> Style:
    """ANSI only for a terminal, with NO_COLOR unset and no `--no-color`; plain text otherwise."""
    if no_color or environment.get("NO_COLOR") or environment.get("TERM") == "dumb":
        return Style.PLAIN
    return Style.ANSI if stream.isatty() else Style.PLAIN


def github_summary_path(environment: Mapping[str, str] | None = None) -> str | None:
    """The file that a GitHub job reads as its summary, when the run is such a job."""
    return (environment if environment is not None else os.environ).get(GITHUB_SUMMARY) or None


def _label(status: str) -> str:
    return LABELS.get(status, status)


def _text(value: object) -> str:
    """A text of the core in plain words: no issue or decision number, real module characters."""
    return readable(plain(str(value)))


def _site(places: object) -> str:
    """The `path:line` of the first place."""
    first = places[0] if isinstance(places, list) and places else {}
    return f"{first.get('path')}:{first.get('line')}" if isinstance(first, Mapping) else ""


def _path_lines(steps: list[Mapping[str, object]]) -> list[str]:
    """The closed path of a cycle or the chain of an indirect dependency, with one site a step."""
    if not steps:
        return []
    names = [str(step.get("from")) for step in steps] + [str(steps[-1].get("to"))]
    sites = [_site(step.get("locations")) for step in steps if step.get("locations")]
    where = f" ({', '.join(sites)})" if sites else ""
    lines = [_text(f"path: {' -> '.join(names)}{where}")]
    for step in steps:
        for edge in _items(step.get("declared")):
            if isinstance(edge, Mapping):
                lines.append(
                    _text(
                        f"{edge.get('source')} -> {edge.get('target')}, "
                        f"declared by {edge.get('declaration')}"
                    )
                )
    return lines


def _place(places: object) -> str:
    if not isinstance(places, Sequence) or not places:
        return "no source location"
    first = places[0]
    if not isinstance(first, Mapping):
        return "no source location"
    column = first.get("column")
    tail = f":{column}" if isinstance(column, int) else ""
    return f"{first.get('path')}:{first.get('line')}{tail}"


def _ends(row: Mapping[str, object]) -> str:
    source, target = row.get("source_component"), row.get("target_component")
    if source and target:
        return f"{source} -> {target}"
    return str(source or target or "-")


def render(
    result: Mapping[str, object], style: Style = Style.PLAIN, *, show_all: bool = False
) -> str:
    """The summary of one verification result."""
    return _Writer(result, style, LISTED if not show_all else None).text()


@dataclass(frozen=True, slots=True)
class _Writer:
    result: Mapping[str, object]
    style: Style
    limit: int | None

    def tag(self, status: str) -> str:
        label = f"[{_label(status)}]"
        if self.style is Style.ANSI and status in _COLOURS:
            return f"\x1b[1;{_COLOURS[status]}m{label}\x1b[0m"
        return f"**{label}**" if self.style is Style.MARKDOWN else label

    def rows(self, key: str) -> list[Mapping[str, object]]:
        found = self.result.get(key)
        return [row for row in found if isinstance(row, Mapping)] if isinstance(found, list) else []

    def counts(self) -> Mapping[str, object]:
        counts = self.result.get("counts")
        return counts if isinstance(counts, Mapping) else {}

    def head(self) -> list[str]:
        status = str(self.result.get("status"))
        revision = self.result.get("revision")
        revision = revision if isinstance(revision, Mapping) else {}
        head = str(revision.get("git_head") or "no revision")
        state = "uncommitted changes" if revision.get("dirty") else "clean tree"
        digest = str(revision.get("contract_revision") or "no contract")
        counts = self.counts()
        counters = " · ".join(f"{_label(word)} {counts.get(word, 0)}" for word in LABELS)
        found = (
            f"Findings (proven violations): {self.result.get('findings_count', 0)} · "
            f"coverage gaps: {self.result.get('gaps_count', 0)}"
        )
        scope = f"Scope: {self.result.get('scope')} · revision {head} ({state}) · contract {digest}"
        if self.style is Style.MARKDOWN:
            table = ["| " + " | ".join(_label(w) for w in LABELS) + " |", "|---|---|---|---|"]
            table.append("| " + " | ".join(str(counts.get(w, 0)) for w in LABELS) + " |")
            return [
                f"## ArchKeel verification: {self.tag(status)}",
                "",
                scope,
                "",
                *table,
                "",
                found,
            ]
        title = f"ArchKeel verification: {self.tag(status)}"
        return [title, scope, f"Rules: {counters}", found]

    def cut(self, rows: list[Mapping[str, object]]) -> tuple[list[Mapping[str, object]], int]:
        if self.limit is None or len(rows) <= self.limit:
            return rows, 0
        return rows[: self.limit], len(rows) - self.limit

    def bullet(self, tag: str, title: str, *details: str) -> list[str]:
        if self.style is Style.MARKDOWN:
            return [f"- {tag} {title}", *(f"  - {line}" for line in details if line)]
        pad = " " * (len(_strip(tag)) + 3)
        return [f"  {tag} {title}", *(f"{pad}{line}" for line in details if line)]

    def section(self, title: str, count: int) -> list[str]:
        heading = f"{title} ({count})"
        return ["", f"### {heading}" if self.style is Style.MARKDOWN else heading]

    def notes(self) -> list[str]:
        """The one assumption of the collector and the test sources that the scan left out."""
        out = []
        if assumption := self.result.get("assumption"):
            out.append(f"Assumption: {_text(assumption)}")
        excluded = _items(self.result.get("excluded_sources"))
        if excluded:
            out.append("Excluded test sources:")
            out.extend(f"  {_text(path)}" for path in excluded)
        return out

    def _finding_bullet(self, row: Mapping[str, object], *, include_rationale: bool) -> list[str]:
        declared_by = ", ".join(str(d) for d in _items(row.get("declared_by")))
        evidence_items = [str(e) for e in _items(row.get("evidence"))]
        observed_raw = row.get("observed_binding")
        observed = (
            f"observed: {_text(observed_raw)}"
            if observed_raw and str(observed_raw) != str(row.get("target") or "")
            else ""
        )
        decl = row.get("contract_declaration")
        rationale = row.get("rationale") if include_rationale else None
        steps = [s for s in _items(row.get("path")) if isinstance(s, Mapping)]
        site = next((s["locations"] for s in steps or [row] if s.get("locations")), None)
        source_line = (
            _text(f"{row.get('source')} -> {row.get('target')}")
            if row.get("target")
            else _text(row.get("source"))
        )
        return self.bullet(
            self.tag("FAIL"),
            f"{row.get('rule')}  {_ends(row)}  {_place(site)}",
            source_line,
            f"reason: {_text(row.get('cause'))}",
            observed,
            f"declaration: {_text(decl)}" if decl else "",
            *_path_lines(steps),
            "evidence: " + ", ".join(evidence_items) if evidence_items else "",
            f"rationale: {_text(rationale)}" if rationale else "",
            f"guidance: {row['guidance']}" if row.get("guidance") else "",
            f"from a declared reach (declared by {declared_by})" if declared_by else "",
        )

    def findings(self) -> list[str]:
        all_rows = self.rows("findings")
        rows, more = self.cut(all_rows)
        if not rows:
            return []
        out = self.section("Findings", int(str(self.result.get("findings_count", len(rows)))))
        crossings, remaining = self.cut(self.rows("related_crossings"))
        for crossing in crossings:
            rules = ", ".join(str(rule) for rule in _items(crossing["rules"]))
            out.append(
                f"  {_text(crossing['consumer'])} -> {_text(crossing['provider'])}"
                f" via {_text(crossing['binding'])} ({rules})"
            )
        out += self.more(remaining, "related crossings")
        totals: dict[tuple[str, str, str], int] = {}
        for row in all_rows:
            totals[_finding_group_key(row)] = totals.get(_finding_group_key(row), 0) + 1
        grouped: dict[tuple[str, str, str], list[Mapping[str, object]]] = {}
        for row in rows:
            grouped.setdefault(_finding_group_key(row), []).append(row)
        for (rule, ends, cause), group in grouped.items():
            total = totals[(rule, ends, cause)]
            is_group = total > 1
            if is_group:
                shown_note = f" ({len(group)} shown)" if len(group) < total else ""
                heading = f"{total} x {rule}  {ends}: {_text(cause)}{shown_note}"
                out.append(f"- **{heading}**" if self.style is Style.MARKDOWN else f"  {heading}")
                if rationale := group[0].get("rationale"):
                    pad = "  " if self.style is Style.MARKDOWN else "      "
                    out.append(f"{pad}rationale: {_text(rationale)}")
            for row in group:
                out += self._finding_bullet(row, include_rationale=not is_group)
        return out + self.more(more, "findings")

    def windows(self) -> list[str]:
        """The windows of each rule: the count, the approval patterns and each window."""
        rules = [r for r in self.rows("window_rules") if r.get("windows") or r.get("patterns")]
        if not rules:
            return []
        rows = self.rows("windows")
        count = len(rows) if rows else sum(int(str(r.get("windows", 0))) for r in rules)
        out = self.section("Windows", count)
        by_rule: dict[str, list[Mapping[str, object]]] = {}
        for row in rows:
            by_rule.setdefault(str(row.get("rule") or ""), []).append(row)
        # WHY: render rules that own concrete window sites first so summary truncation never hides
        # actionable site lines behind dozens of rule-level window counters.
        ordered = sorted(rules, key=lambda r: 0 if by_rule.get(str(r.get("rule") or "")) else 1)
        shown_rules, more_rules = self.cut(ordered)
        for rule in shown_rules:
            out.append(
                f"  {rule.get('rule')}: windows: {rule.get('windows')}, open: {rule.get('open')}"
            )
            for pattern in _items(rule.get("patterns")):
                if isinstance(pattern, Mapping):
                    out.append(
                        f"    {pattern.get('pattern_id')}: {pattern.get('accepted')} accepted, "
                        f"{pattern.get('expected')} expected"
                    )
            mine = by_rule.get(str(rule.get("rule") or ""), [])
            shown, more = self.cut(mine)
            out.extend(_window_line(window) for window in shown)
            out += self.more(more, "windows")
        return out + self.more(more_rules, "window rules")

    def unknown(self) -> list[str]:
        rows, more = self.cut(self.rows("unknown"))
        if not rows:
            return []
        out = self.section("Unknown rules: evidence is missing", len(self.rows("unknown")))
        for row in rows:
            missing_text = _text(row.get("missing") or "the core names no text")
            holds = [
                f"hold: {_text(h.get('reason'))}"
                for h in _items(row.get("holds"))
                if isinstance(h, Mapping)
            ]
            # WHY: omit a single hold line when it repeats `missing` verbatim; keep multi-hold lists
            # intact so `--all` truncation counts match Core's published hold count.
            if len(holds) == 1 and holds[0] == f"hold: {missing_text}":
                holds = []
            shown_holds = holds if self.limit is None else holds[:HOLDS_SHOWN]
            extra_holds: list[str] = []
            if hidden := len(holds) - len(shown_holds):
                word = "hold" if hidden == 1 else "holds"
                extra_holds.append(f"... and {hidden} more {word}; run with --all")
            guidance = f"guidance: {_text(row['guidance'])}" if row.get("guidance") else ""
            out += self.bullet(
                self.tag("UNKNOWN"),
                f"{row.get('rule')}  ({unknown_cause(row.get('why'))})",
                f"missing: {missing_text}",
                *shown_holds,
                *extra_holds,
                guidance,
            )
        return out + self.more(more, "unknown rules")

    def premises(self) -> list[str]:
        rows, more = self.cut(self.rows("premises"))
        if not rows:
            return []
        out = self.section("Premises of a pass", len(self.rows("premises")))
        for row in rows:
            who = ", ".join(
                f"{name} {row[key]}"
                for name, key in (("decided by", "decided_by"), ("approved by", "approved_by"))
                if row.get(key)
            )
            out += self.bullet(
                self.tag("CONDITIONAL_PASS") if row.get("premise_id") else "[PREMISE]",
                f"{row.get('rule')}  {row.get('kind')}: {_text(row.get('subject'))}",
                f"premise: {row.get('premise_id')}" if row.get("premise_id") else "",
                who,
            )
        return out + self.more(more, "premises")

    def gaps(self) -> list[str]:
        rows, more = self.cut(self.rows("gaps"))
        if not rows:
            return []
        out = self.section(
            "Coverage gaps (not violations)", int(str(self.result.get("gaps_count", len(rows))))
        )
        out += self.causes()
        for row in rows:
            code = row.get("action")
            action = f"action: {_action(str(code))}" if code else ""
            subject = "" if str(row.get("id")).startswith("hygiene:") else f"{row.get('id')}: "
            out += self.bullet(
                "[GAP]",
                f"{kind_label(str(row.get('kind')))} ({row.get('source')})",
                f"{subject}{_text(row.get('reason'))}",
                _text(row["detail"]) if row.get("detail") else "",
                "at " + _place(row.get("locations")) if row.get("locations") else "",
                action,
            )
        return out + self.more(more, "gaps")

    def causes(self) -> list[str]:
        """The collection gaps by kind and cause, and the imports of packages that are missing."""
        out: list[str] = []
        for group in self.rows("gap_groups"):
            label = kind_label(str(group.get("kind")))
            causes = [c for c in _items(group.get("causes")) if isinstance(c, Mapping)]
            if len(causes) > 1:
                out.append(f"  {group.get('count')} x {label}, in {len(causes)} causes:")
                shown = causes if self.limit is None else causes[:CAUSES_SHOWN]
                for cause in shown:
                    out.append(f"      {cause.get('count')} x {_cause_words(cause)}")
                    out.append(f"          e.g. {_example(cause)}")
                if hidden := len(causes) - len(shown):
                    word = "cause" if hidden == 1 else "causes"
                    out.append(f"      and {hidden} more {word} (--all lists them)")
            else:
                for cause in causes:
                    out.append(f"  {cause.get('count')} x {_one_cause(label, cause)}")
                    if cause.get("guidance"):
                        out.append(f"      Fix: {cause['guidance']}")
        packages = self.result.get("missing_packages")
        if isinstance(packages, Mapping):
            names = [
                str(p.get("name"))
                for p in _items(packages.get("packages"))
                if isinstance(p, Mapping)
            ]
            shown_names = names if self.limit is None else names[:PACKAGES_SHOWN]
            rest = len(names) - len(shown_names)
            listed = ", ".join(shown_names) + (
                f" and {rest} more (--all lists them)" if rest else ""
            )
            out.append(
                f"  {packages.get('count')} imports point to packages that could not be found "
                f"(most likely not installed): {listed}"
            )
            out.append(f"      Fix: {packages.get('guidance')}")
        return out

    def more(self, count: int, noun: str) -> list[str]:
        return [f"  and {count} more {noun}; use --all or --json"] if count else []

    def guidance(self) -> list[str]:
        """Actionable CLI next steps derived strictly from the published verification state."""
        if self.style is Style.MARKDOWN:
            return []
        status = str(self.result.get("status") or "")
        findings_count = int(str(self.result.get("findings_count", 0) or 0))
        gaps_count = int(str(self.result.get("gaps_count", 0) or 0))
        if status == "PASS" and findings_count == 0 and gaps_count == 0:
            return []
        has_draft_gaps = any(
            row.get("kind") in {"responsibility.missing", "rationale.placeholder"}
            for row in self.rows("gaps")
        )
        flags = "--all or --json" if self.limit is not None else "--json"
        action = (
            "complete open draft fields in .archkeel.json (or via `archkeel contract edit --help`)"
            " and inspect in `archkeel studio`"
            if has_draft_gaps
            else "inspect evidence in `archkeel studio`"
        )
        return ["", f"Guidance: {action}; run with {flags} for full details."]

    def text(self) -> str:
        sections = (
            self.head(),
            self.notes(),
            self.findings(),
            self.windows(),
            self.unknown(),
            self.premises(),
            self.gaps(),
            self.guidance(),
        )
        return "\n".join(line for lines in sections for line in lines)


def _window_line(window: Mapping[str, object]) -> str:
    approval = window.get("approval")
    state = (
        f"approved by {approval.get('approved_by')} [{approval.get('pattern_id')}]"
        if isinstance(approval, Mapping)
        else f"open: {window.get('action')}"
    )
    diag = f" [Diagnosis: {window['diagnosis']}]" if window.get("diagnosis") else ""
    at = _place(window.get("locations")) if window.get("locations") else window.get("id")
    return "    " + _text(f"{at}{diag}: {window.get('cause')}. {state}")


def _finding_group_key(row: Mapping[str, object]) -> tuple[str, str, str]:
    return (str(row.get("rule") or ""), _ends(row), str(row.get("cause") or ""))


def _action(code: str) -> str:
    """The words of a gap action that the core named, or the code when the shell has none."""
    return next((words for known, words in GAP_ACTIONS.items() if str(known) == code), code)


NOT_FOUND_CAUSE: Final = "project_module_not_found"
NOT_FOUND_WORDS: Final = "an imported module that has no file in the scan"
HOLDS_SHOWN: Final = 3
CAUSES_SHOWN: Final = 3
PACKAGES_SHOWN: Final = 5


def _cause_words(cause: Mapping[str, object]) -> str:
    return NOT_FOUND_WORDS if cause.get("cause") == NOT_FOUND_CAUSE else _text(cause.get("cause"))


def _example(cause: Mapping[str, object]) -> str:
    where = _place(cause.get("example_locations"))
    place = f" ({where})" if cause.get("example_locations") else ""
    return f"{_text(cause.get('example_reason'))}{place}"


def _one_cause(label: str, cause: Mapping[str, object]) -> str:
    """A kind with one cause: the form `label: reason`, or the missing module with its place."""
    if cause.get("cause") == NOT_FOUND_CAUSE:
        name = str(cause.get("example_reason")).removeprefix(NOT_FOUND_CAUSE + ": ")
        where = _place(cause.get("example_locations"))
        return f"{NOT_FOUND_WORDS}\n      {where}: {_text(name)}"
    return f"{label}: {_text(cause.get('example_reason'))}"


def render_rules(result: Mapping[str, object]) -> str:
    """Every rule with its verdict (the option `--all`)."""
    rows = result.get("rules")
    lines = ["Rule verdicts:"]
    for row in rows if isinstance(rows, list) else []:
        if isinstance(row, Mapping):
            lines.append(f"  {row.get('id')}: {_label(str(row.get('status')))} ({row.get('kind')})")
    return "\n".join(lines)


def _items(value: object) -> list[object]:
    return list(value) if isinstance(value, list) else []


def _strip(text: str) -> str:
    out, skip = [], False
    for char in text:
        if skip:
            skip = char != "m"
        elif char == "\x1b":
            skip = True
        else:
            out.append(char)
    return "".join(out)
