# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The text of a run for a person: the verdict and its reason first, then what to do (AD-432).

Order: the header (verdict word, exit code and reason), the problems of the command, the next
action, the violations, the rules that wait and the gaps grouped by cause with a count and a few
examples. `--all` lists everything. The text never prints a machine code; the JSON keeps them.
"""

from __future__ import annotations

from collections import Counter
from collections.abc import Mapping, Sequence

from .core_baseline import BaselineResult, BaselineState
from .core_baseline import lines as baseline_lines
from .core_evidence import ViolationDetail, call_lines
from .core_exit import Outcome, verdict_code, word_of
from .core_frame import CoreCommand as Command
from .core_frame import CoreFrame, GapKind, RuleStatus, Status
from .core_gaps import SHOWN, group_lines, not_installed_lines, places, rest
from .core_json import Gap, GapAction
from .core_trojan_horses import qualifier as premise_qualifier
from .core_trojan_horses import trojan_horse_lines
from .core_words import CAUSE_FIXES, GAP_ACTIONS, contract_fix, kind_label, plain, readable

#: The named parts that an `init` draft leaves: decisions that the person has not made yet.
DRAFT_KINDS = frozenset(
    {
        GapKind.DECISION_OPEN,
        GapKind.RESPONSIBILITY_MISSING,
        GapKind.RATIONALE_PLACEHOLDER,
        GapKind.RATIONALE_REPEATED,
    }
)
#: A named part that is an error of the input, not a limit of the scan: it is printed first.
PROBLEM_KINDS = frozenset(
    {
        GapKind.CONTRACT_REFUSED,
        GapKind.INSIDE_CONTRACT_MISSING,
        GapKind.REPLY_REFUSED,
        GapKind.REPLY_ABSENT,
        GapKind.REQUEST_DIFFERS,
    }
)
_VIOLATIONS_SHOWN = 10
_MAX_JOBS = 3
_SUMMARY_LINES = 15
_SUMMARY_VIOLATIONS = 5


def _invalid(baseline: BaselineResult) -> str:
    """`FILE is not valid: why`, from the one gap that the core names for an invalid file."""
    gap = baseline.gaps[0]
    why = plain(gap.reason).removeprefix(f"{gap.subject}: ")
    return f"{gap.subject} is not valid: {why}"


def _baseline_reason(frame: CoreFrame, baseline: BaselineResult, code: int) -> str:
    """Why a verdict with a baseline part exits with `code`: by the state that the core gave."""
    match baseline.state:
        case BaselineState.DRIFT:
            return (
                f"the run differs from the baseline: {len(baseline.new)} new, "
                f"{len(baseline.gone)} no longer present"
            )
        case BaselineState.INVALID:
            return f"baseline {_invalid(baseline)}"
        case BaselineState.NOT_COMPARED:
            return "the baseline cannot be compared: a part of the run is refused"
        case BaselineState.NOT_WRITTEN:
            return "the baseline cannot be written: a part of the run is refused"
        case BaselineState.CURRENT | BaselineState.WRITTEN:
            if code == 0 and frame.status is Status.FAIL:
                return f"{sum(frame.violations.values())} violations are accepted by the baseline"
            if code == 2:
                kept = (
                    f"{sum(frame.violations.values())} violations accepted by the baseline; "
                    if frame.violations
                    else ""
                )
                return (
                    f"{kept}{baseline.accepted_unknowns} accepted items stay UNKNOWN: "
                    "a baseline records them and does not decide them"
                )
            return "nothing differs from the baseline"


def _rowless(frame: CoreFrame) -> list[str]:
    """The rules of the contract that have no row: each unported rule, and each rule that
    `explain` names without a row (#1507)."""
    named = {gap.subject for gap in frame.gaps if gap.kind is GapKind.RULE_KIND_NOT_PORTED}
    if frame.explain is not None:
        named |= set(frame.explain.rules)
    return sorted(named - set(frame.rules))


def _reason_of(frame: CoreFrame, code: int, outcome: Outcome) -> str:
    """Why the run exits with `code`: one sentence for the header."""
    match outcome:
        case Outcome.COLLECT_REFUSED | Outcome.COMMAND_REFUSED:
            return "the scan did not run"
        case Outcome.DELIVERY_FAILED if code != verdict_code(frame):
            return (
                f"the run is {frame.status}; the exit is {code} because a file could not be written"
            )
        case Outcome.DELIVERY_FAILED | Outcome.VERDICT:
            pass
    if (baseline := frame.baseline) is not None:
        return _baseline_reason(frame, baseline, code)
    counts = Counter(verdict.status for verdict in frame.rules.values())
    total = len(frame.rules)
    if not frame.rules and any(gap.kind in PROBLEM_KINDS for gap in frame.gaps):
        return "no rule could be read: see the problem below"
    if frame.status is Status.PASS and (words := frame.premises.assuming) is not None:
        return f"all {total} rules pass; {len(frame.premises.rules)} pass under {words}"
    if frame.status is Status.PASS:
        return f"all {total} rules pass"
    if frame.status is Status.FAIL:
        return f"{sum(frame.violations.values())} violations in {counts[RuleStatus.FAIL]} rules"
    # #1507: a rule without a row (an unported kind, or a rule that `explain` names and that has
    # no row) is no UNKNOWN row, but it does not pass either: the line counts it.
    rowless = _rowless(frame)
    if rowless and not counts[RuleStatus.UNKNOWN]:
        return (
            f"{total} of {total + len(rowless)} rules pass; {len(rowless)} rules have no "
            f"decision: {', '.join(rowless[:3])}{', ...' if len(rowless) > 3 else ''}"
        )
    if not counts[RuleStatus.UNKNOWN] and total:
        held = [gap for gap in frame.gaps if gap.kind is not GapKind.COLLECT]
        draft = [gap for gap in held if gap.kind in DRAFT_KINDS | {GapKind.GRAPH_DRIFT}]
        if held and len(draft) == len(held) and any(gap.kind in DRAFT_KINDS for gap in draft):
            return (
                f"all {total} rules pass; the run stays UNKNOWN because the contract draft "
                f"has {len(draft)} open decisions"
            )
        parts = len(held) + len(frame.collection_gaps)
        return f"all {total} rules pass; the run stays UNKNOWN because {parts} gaps are open"
    return f"{counts[RuleStatus.UNKNOWN]} of {total} rules cannot be decided"


def header(
    command: Command, frame: CoreFrame, code: int, outcome: Outcome, scanned: str = ""
) -> str:
    """The first line: the word of the exit code, the code, the reason and (AD-776) the root
    and the configuration that the run scanned."""
    invalid = frame.baseline is not None and frame.baseline.state is BaselineState.INVALID
    word = "REFUSED" if invalid else word_of(code)
    # #1549: a PASS that rests on a premise of the contract is never the bare word PASS.
    words = frame.premises.assuming
    if word == "PASS" and frame.status is Status.PASS and frame.premises.rules and words:
        word = premise_qualifier(words)
    return readable(
        f"{command}: {word} -> exit {code} ({_reason_of(frame, code, outcome)}){scanned}"
    )


def _new_violations(frame: CoreFrame, total: int) -> int:
    """How many violations the baseline does not accept: all of them when no baseline is read."""
    baseline = frame.baseline
    if baseline is None or baseline.state not in {
        BaselineState.CURRENT,
        BaselineState.WRITTEN,
        BaselineState.DRIFT,
    }:
        return total
    return sum(1 for change in baseline.new if change.what.value == "violation")


def _next_action(frame: CoreFrame, groups: Sequence[tuple[str, int]]) -> str | None:
    """The top jobs, in the order to do them, each with its count (at most three)."""
    jobs = []
    if frame.details:
        count = sum(len(rows) for rows in frame.details.values())
        if (new := _new_violations(frame, count)) == count:
            jobs.append(f"remove the {count} violations, or review the declared restriction")
        elif new:
            jobs.append(f"remove the {new} new violations that the baseline does not accept")
    for label, count in groups:
        jobs.append(
            "fix the problem above" if label == "the problem above" else f"{count} x {label}"
        )
    if not jobs and (frame.explained or any(gap.kind is not GapKind.COLLECT for gap in frame.gaps)):
        jobs.append("resolve the named parts below")
    if not jobs:
        return None
    top = jobs[:_MAX_JOBS]
    listed = top[0] if len(top) == 1 else "; ".join(f"{n}. {job}" for n, job in enumerate(top, 1))
    more = f" ({len(jobs) - _MAX_JOBS} more below)" if len(jobs) > _MAX_JOBS else ""
    return f"{listed}{more}. Then run again."


def _edge(frame: CoreFrame, row: ViolationDetail) -> tuple[str, list[str]]:
    """Show the violation and its sites. A cycle keeps the order of its closed path."""
    if row.path:
        names = [step.source for step in row.path] + [row.path[-1].target]
        sites = [places(frame, [step.evidence], 1) if step.evidence else [] for step in row.path]
        return " -> ".join(names), [site for found in sites for site in found]
    if row.members:
        return f"cycle among {', '.join(row.members)}", places(frame, row.evidence, SHOWN)
    if row.line_count is not None:
        return f"{row.source} ({row.line_count} lines)", []
    edge = row.source if row.target is None else f"{row.source} -> {row.target}"
    return edge, places(frame, row.evidence, SHOWN)


def _declared_edges(frame: CoreFrame, rule: str, index: int) -> str:
    """The declared imports that a cycle uses: the declaration, its site module and the target."""
    cycles = None if frame.explain is None else frame.explain.cycles.get(rule)
    items = [] if cycles is None else [item for item in cycles.items if item.index == index]
    by_edge: dict[tuple[str, str], list[str]] = {}
    for item in items:
        for step in item.path:
            for edge in step.declared:
                ids = by_edge.setdefault((edge.source, edge.target), [])
                ids.append(edge.declaration)
    lines = [
        f"    {source} -> {target}, declared by {', '.join(dict.fromkeys(ids))}"
        for (source, target), ids in list(by_edge.items())[:3]
    ]
    if len(by_edge) > 3:
        lines.append(f"    and {len(by_edge) - 3} more declared edges")
    return "".join(f"\n{line}" for line in lines)


def _violation_lines(frame: CoreFrame, show_all: bool) -> list[str]:
    rows = [(rule, row) for rule, found in frame.details.items() for row in found]
    if not rows:
        return []
    new = _new_violations(frame, len(rows))
    if new == len(rows):
        lines = [f"Violations ({len(rows)}):"]
    elif new == 0:
        lines = [f"Violations accepted by the baseline ({len(rows)}):"]
    else:
        lines = [
            f"Violations ({len(rows)}: {new} new, {len(rows) - new} accepted by the baseline):"
        ]
    texts: dict[str, int] = {}
    positions = {rule: 0 for rule in frame.details}
    for rule, row in rows if show_all else rows[:_VIOLATIONS_SHOWN]:
        positions[rule] += 1
        edge, sites = _edge(frame, row)
        where = ", ".join(sites)
        cause = row.cause
        if row.members is not None:
            cause = "contract graph cycle"
            if row.possible:
                cause += " (uses a declared possible dependency)"
        elif row.possible:
            cause += " (the contract declares this possibility)"
        text = f"  {rule}: {cause}: {edge}" + (f" ({where})" if where else "")
        text += _declared_edges(frame, rule, positions[rule] - 1)
        texts[text] = texts.get(text, 0) + 1  # one line per place; a repeat is counted
    lines.extend(f"{text} (x{n})" if n > 1 else text for text, n in texts.items())
    if more := rest(len(rows), _VIOLATIONS_SHOWN, show_all):
        lines.append(f"  {more.strip()}")
    causes = dict.fromkeys(row.cause for _, row in rows)
    lines.extend(
        f"  Fix for '{cause}': {CAUSE_FIXES[cause]}" for cause in causes if cause in CAUSE_FIXES
    )
    return lines


def _waiting_lines(frame: CoreFrame, show_all: bool) -> list[str]:
    """The UNKNOWN rules grouped by the reason that holds them."""
    groups: dict[str, list[str]] = {}
    for rule, reason in frame.explained.items():
        groups.setdefault(plain(reason), []).append(rule)
    if not groups:
        return []
    lines = [f"Rules that wait ({len(frame.explained)}):"]
    for reason, rules in sorted(groups.items(), key=lambda item: (-len(item[1]), item[0])):
        shown = rules if show_all else rules[:SHOWN]
        more = rest(len(rules), SHOWN, show_all)
        lines.append(f"  {len(rules)} rules: {reason}")
        lines.append(f"      {', '.join(shown)}{more}")
    return lines


def _window_lines(frame: CoreFrame, show_all: bool) -> list[str]:
    lines: list[str] = []
    for rule, windows in frame.window_findings.items():
        count = sum(window.is_open for window in windows)
        approved = frame.premises.approved(rule)
        label = (
            "; ".join(decision.qualifier for decision in approved)
            if approved
            else frame.rules[rule].status
        )
        lines.append(f"{rule}: {label}, windows: {count}")
        for pattern, (accepted, expected) in frame.pattern_counts.get(rule, {}).items():
            lines.append(f"  {pattern}: {accepted} accepted, {expected} expected")
        for window in windows if show_all else windows[:SHOWN]:
            at = window.at(frame.locations) or window.id
            decision = window.approval
            action = (
                (
                    f"{decision.qualifier}; authored_by: {decision.authored_by}; "
                    f"approved_by: {decision.approved_by}"
                )
                if decision
                else window.action
            )
            pattern = f" [{decision.pattern_id}]" if decision and decision.pattern_id else ""
            lines.append(f"  {at}{pattern}: {window.cause}. {action}")
            lines.extend(f"    {rule}: {why}" for rule, why in (window.no_effect or {}).items())
        if more := rest(len(windows), SHOWN, show_all):
            lines.append(f"  {more.strip()}")
    for rule, count in frame.window_counts.items():
        verdict = frame.rules.get(rule)
        if verdict is not None:
            label = "; ".join(decision.qualifier for decision in frame.premises.approved(rule))
            if not label:
                label = "PASS (doors)" if verdict.status is RuleStatus.PASS else verdict.status
            lines.append(f"  {rule}: {label}, windows: {count}")
    return lines


def _named_lines(frame: CoreFrame, show_all: bool) -> tuple[list[str], list[tuple[str, int]]]:
    """The parts that the core names and does not decide, one group for each kind."""
    groups: dict[str, list[tuple[str, str]]] = {}
    actions: dict[str, Counter[GapAction]] = {}
    for gap in frame.gaps:
        if gap.kind is not GapKind.COLLECT and gap.kind not in PROBLEM_KINDS:
            groups.setdefault(gap.kind, []).append((gap.subject, plain(gap.reason)))
            if gap.action is not None:
                actions.setdefault(gap.kind, Counter())[gap.action] += 1
    ranked = sorted(groups.items(), key=lambda item: (-len(item[1]), item[0]))
    lines = (
        [f"Gaps with no rule of their own ({sum(len(rows) for _, rows in ranked)}):"]
        if ranked
        else []
    )
    for kind, rows in ranked:
        lines.append(f"  {len(rows)} x {kind_label(kind)}")
        lines.extend(
            f"      {count} x {GAP_ACTIONS[action]}"
            for action, count in sorted(actions.get(kind, Counter()).items())
        )
        for subject, reason in rows if show_all else rows[:SHOWN]:
            lines.append(
                f"      {reason if subject.startswith('hygiene:') else f'{subject}: {reason}'}"
            )
        if more := rest(len(rows), SHOWN, show_all):
            lines.append(f"      {more.strip()}")
    return lines, [(kind_label(kind), len(rows)) for kind, rows in ranked]


def _problem(gap: Gap, files: Sequence[str]) -> list[str]:
    """One error of the input: the file, what the core read, and what to write instead."""
    reason = plain(gap.reason).removeprefix("refused: ")
    if gap.kind is not GapKind.CONTRACT_REFUSED:
        return [f"Problem: {kind_label(gap.kind)}: {reason}"]
    where = files[0] if len(files) == 1 else "the contract"
    return [f"Problem: {where}: {reason}", f"Fix: {contract_fix(reason)}"]


def _errors(frame: CoreFrame, contract_files: Sequence[str]) -> list[str]:
    """The errors of the input and of the baseline file, each printed once."""
    errors = list(
        dict.fromkeys(
            line
            for gap in frame.gaps
            if gap.kind in PROBLEM_KINDS
            for line in _problem(gap, contract_files)
        )
    )
    baseline = frame.baseline
    if baseline is not None and baseline.state is BaselineState.INVALID:
        errors += [
            f"Problem: baseline {_invalid(baseline)}",
            "Fix: write the file again with --write-baseline FILE. A baseline of release 4.0.1, "
            "or one that was edited, does not fit schema 1.4.0; the run is not compared with it.",
        ]
    return errors


#: Day one: the first run of a draft that finds a cycle says what it is, once (a cycle stays FAIL).
_CYCLE_NOTE = (
    "The drafted rule 'no component cycles' rejects this cycle in the contract graph. "
    "The cycle does not show that the imports execute together."
)


def _cycle_note(frame: CoreFrame, drafted: bool) -> list[str]:
    """The day-one note, when this run drafted the contract and a component cycle is violated."""
    kinds = {frame.rules[rule].kind for rule in frame.details if rule in frame.rules}
    return [_CYCLE_NOTE] if drafted and "no_component_cycles" in kinds else []


def render(
    command: Command,
    frame: CoreFrame,
    code: int,
    *,
    outcome: Outcome,
    scanned: str = "",
    drafted: bool = False,
    problems: Sequence[str] = (),
    show_all: bool = False,
    system: Mapping[str, object] | None = None,
    contract_files: Sequence[str] = (),
    ignored: Mapping[str, str] | None = None,
) -> list[str]:
    """The text of one run, in reading order. `problems` are the errors of the command.

    `ignored` maps a missing module to the Git ignore rule that covers its file.
    """
    gap_lines, ranking = group_lines(frame, show_all, ignored)
    named_lines, named_ranking = _named_lines(frame, show_all)
    ranking = sorted([*ranking, *named_ranking], key=lambda item: -item[1])
    errors = _errors(frame, contract_files)
    refused_file = frame.baseline is not None and frame.baseline.state is BaselineState.INVALID
    out = [header(command, frame, code, outcome, scanned), *errors, *problems]
    if errors:
        ranking = [("the problem above", len(errors)), *ranking]
    if (action := _next_action(frame, ranking)) is not None:
        out.append(f"Next: {action}")
    if frame.premise is not None:
        out.append(f"Assumption: {frame.premise}")
    if frame.excluded_sources:
        out.append("Excluded test sources:")
        out.extend(f"  {path}" for path in frame.excluded_sources)
    out.extend(trojan_horse_lines(frame.premises, frame.trojan_horses, SHOWN, show_all))
    if system:
        out.extend(_system(system))
    out.extend(_violation_lines(frame, show_all))
    out.extend(_window_lines(frame, show_all))
    out.extend(_cycle_note(frame, drafted))
    out.extend(_waiting_lines(frame, show_all))
    if gap_lines:
        out.append(f"Gaps in the scan ({len(frame.collection_gaps)}):")
        out.extend(not_installed_lines(frame))
        out.extend(gap_lines)
    out.extend(named_lines)
    if frame.baseline is not None and not refused_file:
        out.extend(baseline_lines(frame.baseline))
    if (topology := frame.topology) is not None:
        out.append(
            f"Topology: {len(topology.modules)}/{topology.total['modules']} modules, "
            f"{len(topology.edges)}/{topology.total['edges']} edges; "
            f"complete: {topology.complete}; truncated: {topology.truncated}"
        )
    out.extend(call_lines(frame.measures))
    return [readable(line) for line in out]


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


def summary(
    command: Command,
    frame: CoreFrame,
    code: int,
    contract_files: Sequence[str] = (),
    problems: Sequence[str] = (),
    ignored: Mapping[str, str] | None = None,
    *,
    outcome: Outcome,
    scanned: str = "",
) -> list[str]:
    """The text for a CI log: the header, the errors, the top jobs and a few violations.

    It prints about fifteen lines at most, whatever the size of the run.
    """
    _, ranking = group_lines(frame, False, ignored)
    _, named = _named_lines(frame, False)
    errors = _errors(frame, contract_files)
    ranking = sorted([*ranking, *named], key=lambda item: -item[1])
    if errors:
        ranking = [("the problem above", len(errors)), *ranking]
    out = [header(command, frame, code, outcome, scanned), *errors, *problems]
    if (action := _next_action(frame, ranking)) is not None:
        out.append(f"Next: {action}")
    rows = [(rule, row) for rule, found in frame.details.items() for row in found]
    for rule, row in rows[:_SUMMARY_VIOLATIONS]:
        out.append(f"  {rule}: {row.cause}: {_edge(frame, row)[0]}")
    if len(rows) > _SUMMARY_VIOLATIONS:
        out.append(f"  and {len(rows) - _SUMMARY_VIOLATIONS} more violations")
    out.append("Details: archkeel validate --text (all: --all); machine output: --json")
    return [readable(line) for line in out[:_SUMMARY_LINES]]
