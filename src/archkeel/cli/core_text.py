# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The text of a run for a person: a header, the problems of the input, then the published result.

The verdict, the counts, the findings, the gaps, the unknown rules and the premises are the one
block that `core_verdict_view` renders from the `verification` key of the frame. The text never
prints a machine code; the JSON keeps them.
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence

from ..delivery.core_exit import Outcome, word_of
from ..delivery.words import contract_fix, file_limit, kind_label, plain, readable
from ..exchange.core_evidence import call_lines, read_details
from ..exchange.core_frame import CoreFrame, Status
from ..exchange.core_frame_gaps import is_problem
from ..exchange.core_json import Gap, as_object
from ..exchange.gap_kind import GapKind
from .commands import Command
from .core_verdict_view import LABELS, Style, render_rules
from .core_verdict_view import render as render_verdict


def _contract_files(document: Mapping[str, object]) -> list[str]:
    """The contract files that the scan read, as the core named them."""
    self_test = document.get("self_test")
    collect = self_test.get("collect") if isinstance(self_test, dict) else None
    files = collect.get("contract_files") if isinstance(collect, dict) else None
    return sorted(files) if isinstance(files, dict) else []


def _result(frame: CoreFrame) -> Mapping[str, object] | None:
    """The verification result that the core published, or `None` (a refusal, a failure)."""
    found = frame.document.get("verification")
    return found if isinstance(found, Mapping) else None


def _reason_of(frame: CoreFrame, outcome: Outcome, result: Mapping[str, object] | None) -> str:
    """Why the run exits as it does: one sentence for the header. The counts are the core's."""
    match outcome:
        case Outcome.COMMAND_REFUSED:
            return "the scan did not run"
        case Outcome.DELIVERY_FAILED:
            return f"a file could not be written; the recorded frame status is {frame.status}"
        case Outcome.VERDICT:
            pass
    if result is None:
        if any(gap.kind is GapKind.CONTRACT_REFUSED for gap in frame.gaps):
            return "the contract is invalid; no rule ran"
        if any(is_problem(gap.kind) for gap in frame.gaps):
            return "no rule could be read: see the problem below"
        return "the core published no verification result"
    counts = result.get("counts")
    counts = counts if isinstance(counts, Mapping) else {}
    return " · ".join(f"{LABELS[word]} {counts.get(word, 0)}" for word in LABELS)


def header(
    command: Command, frame: CoreFrame, code: int, outcome: Outcome, scanned: str = ""
) -> str:
    """The first line: the verdict word, the exit code, the counts of the rules and (AD-776) the
    root and the configuration that the run scanned. The verdict word is the core's."""
    result = _result(frame)
    word = "DELIVERY FAILED" if outcome is Outcome.DELIVERY_FAILED else word_of(code)
    if word == Status.PASS.word and result is not None:
        # An exit of 0 reads PASS or CONDITIONAL PASS: the core says which.
        word = LABELS.get(str(result.get("status")), word)
    return readable(
        f"{command}: {word} -> exit {code} ({_reason_of(frame, outcome, result)}){scanned}"
    )


def _problem(gap: Gap, files: Sequence[str]) -> list[str]:
    """One error of the input: the file, what the core read, and what to write instead."""
    reason = plain(gap.reason).removeprefix("refused: ")
    if gap.kind is not GapKind.CONTRACT_REFUSED:
        return [f"Problem: {kind_label(gap.kind)}: {reason}"]
    where = files[0] if len(files) == 1 else "the contract"
    return [f"Problem: {where}: {reason}", f"Fix: {contract_fix(reason)}"]


def _errors(frame: CoreFrame, contract_files: Sequence[str]) -> list[str]:
    """The errors of the input, each printed once."""
    errors = list(
        dict.fromkeys(
            line
            for gap in frame.gaps
            if is_problem(gap.kind)
            for line in _problem(gap, contract_files)
        )
    )
    return errors


def _engineering(frame: CoreFrame, show_all: bool) -> list[str]:
    if (hold := frame.document.get("engineering_unavailable")) is not None:
        reason = as_object(hold, "engineering_unavailable")["reason"]
        return [f"Engineering observations unavailable: {reason}"]
    groups = as_object(frame.document.get("engineering", {}), "engineering")
    if not groups:
        return []
    rationales = as_object(frame.document.get("rule_rationales", {}), "rule_rationales")
    lines = ["Engineering observations (outside the verdict):"]
    for key, raw in groups.items():
        group = as_object(raw, key)
        effect = f" · {group['effect']}" if "effect" in group else ""
        lines.append(f"  {key}{effect} · complete: {group['complete']}")
        if "files" in group:
            files = as_object(group["files"], key)
            lines.append(
                f"    {files['selected']} files selected, {files['read']} read, "
                f"{files['unattributed']} without one owner"
            )
        if isinstance(rationale := rationales.get(key), str):
            lines.append(f"    Rationale: {rationale}")
        holds = group["holds"]
        if isinstance(holds, list):
            lines.extend(f"    {as_object(h, key)['reason']}" for h in holds)
        for site in read_details({key: group["sites"]})[key]:
            places = [frame.locations[e] for e in site.evidence if e in frame.locations]
            where = ", ".join(f"{p.path}:{p.line}" for p in places)
            published = site.published or {}
            subject = key if published.get("unit") == "selection" else site.source
            lines.append(f"    {subject} {file_limit(published) or where}")
            if not show_all:
                lines.append("    Use --all for all sites.")
                break
    return lines


def render(
    command: Command,
    frame: CoreFrame,
    code: int,
    *,
    outcome: Outcome,
    scanned: str = "",
    problems: Sequence[str] = (),
    show_all: bool = False,
    system: Mapping[str, object] | None = None,
    contract_files: Sequence[str] = (),
    style: Style = Style.PLAIN,
    contract_state: str = "",
) -> list[str]:
    """The text of one run: the header, the problems of the input, then the published result.

    Everything about the verdict (counts, findings, gaps, unknown rules, premises, the assumption
    and the excluded sources) is the one block of `core_verdict_view`. This function adds only what
    a run without a result needs: the problems of the input.
    """
    out = [
        header(command, frame, code, outcome, scanned),
        *_errors(frame, contract_files),
        *problems,
    ]
    if system:
        out.extend(_system(system))
    if (result := _result(frame)) is not None:
        out.append(render_verdict(result, style, show_all=show_all, contract_state=contract_state))
        if show_all:
            out.append(render_rules(result))
        out.extend(_engineering(frame, show_all))
        out.extend(_undecided_accesses(result))
    if (topology := frame.topology) is not None:
        out.append(
            f"Topology: {len(topology.modules)}/{topology.total['modules']} modules, "
            f"{len(topology.edges)}/{topology.total['edges']} edges; "
            f"complete: {topology.complete}; truncated: {topology.truncated}"
        )
    out.extend(call_lines(frame.measures, frame.measures_state))
    return [readable(line) for line in out]


def _undecided_accesses(result: Mapping[str, object]) -> list[str]:
    """How many accesses have no proven target, and one place for each cause (AD-4555)."""
    total = result.get("undecided_accesses")
    if not total:
        return []
    causes = result.get("access_causes")
    out = [f"Undecided accesses (information, no verdict of its own): {total}"]
    for cause in causes if isinstance(causes, list) else []:
        place = next(iter(cause["locations"]), None)
        where = f"{place['path']}:{place['line']}:{place['column']}" if place else "no place"
        out.append(f"  {cause['count']} · first at {where} · {cause['example']['reason']}")
    return out


def _system(system: Mapping[str, object]) -> list[str]:
    """The title of a system run, then one line for each part, as the core named it."""
    out = [f"System {system.get('title')}:"]
    for part in system.get("parts", []):  # type: ignore[attr-defined]
        if isinstance(part, dict):
            named = f"{part.get('title')} ({part.get('profile')})"
            out.append(f"  {named}: {part.get('status')}, {len(part.get('rules', []))} rules")
    return out


def refusal(
    command: Command | None, code: int, message: str, fix: str | None, scanned: str = ""
) -> list[str]:
    """The text of a command that could not run: the problem, then the fix."""
    head = f"{command}: " if command is not None else ""
    out = [f"{head}REFUSED -> exit {code}{scanned}", f"Problem: {message}"]
    if fix:
        out.append(f"Fix: {fix}")
    return [readable(line) for line in out]


_SUMMARY_LINES = 15


def summary(
    command: Command,
    frame: CoreFrame,
    code: int,
    contract_files: Sequence[str] = (),
    problems: Sequence[str] = (),
    *,
    outcome: Outcome,
    scanned: str = "",
    style: Style = Style.PLAIN,
    contract_state: str = "",
) -> list[str]:
    """The text for a CI log: at most 15 lines of `render` so logs stay bounded."""
    blocks = render(
        command,
        frame,
        code,
        outcome=outcome,
        scanned=scanned,
        problems=problems,
        contract_files=contract_files,
        style=style,
        contract_state=contract_state,
    )
    lines = [line for block in blocks for line in block.splitlines()]
    if len(lines) <= _SUMMARY_LINES:
        return lines
    omitted = len(lines) - (_SUMMARY_LINES - 1)
    return [
        *lines[: _SUMMARY_LINES - 1],
        f"Details: {omitted} more lines omitted; use --text, --all or --json",
    ]
