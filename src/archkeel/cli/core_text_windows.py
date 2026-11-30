# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Write the window rows of a run for the text report."""

from __future__ import annotations

from .core_frame import CoreFrame, RuleStatus
from .core_gaps import SHOWN, rest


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
            if window.diagnosis:
                lines.append(f"    Diagnosis: {window.diagnosis}")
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
