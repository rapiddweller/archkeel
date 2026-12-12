# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The premises of a core frame: declared trojan horse reach (AD-664) and stated external users
(#1549).

A premise is a claim of the contract, not a proof. A PASS that rests on one is never a plain PASS:
the frame names each premise of a rule in `premises`, the trojan horse sites also in `assumed`, each
applied trojan horse declaration in `trojan_horse_reach`, and the premises of the run in words in
`assuming`.
This module reads these keys and writes the text lines; it decides nothing.
"""

from __future__ import annotations

import re
from collections.abc import Mapping, Sequence
from dataclasses import dataclass, field
from typing import Final

from .core_evidence import WindowDecision
from .core_json import CoreError, as_count, as_object, as_text, as_texts


@dataclass(frozen=True, slots=True)
class TrojanHorseRow:
    """One applied declaration of a trojan horse reach."""

    id: str
    module: str
    line: int
    trojan_horse: str
    loads: tuple[str, ...]
    changes: tuple[str, ...]
    rationale: str
    possible_loads: tuple[str, ...] = ()
    covered: tuple[str, ...] = ()
    covered_count: int = 0
    constant: str | None = None


#: The word of a premise kind: `trojan_horse_reach`, `external_user` or the name of a declared
# premise.
_KIND: Final = re.compile(r"[a-z][a-z_]*")
_APPROVED_WINDOW: Final = "approved_window"
_EXACT_SOURCE: Final = "exact_source"


@dataclass(frozen=True, slots=True)
class Premises:
    """The premises of the PASS rules: each rule with its (kind, subject) pairs, and the words."""

    rules: Mapping[str, tuple[tuple[str, str], ...]]
    assuming: str | None
    #: Each FAIL rule whose every violation rests on a declared reach, with the declaration ids.
    fails: Mapping[str, tuple[str, ...]] = field(default_factory=dict)
    #: The notes of the run (code, text): facts that change no verdict (AD-1054).
    notes: tuple[tuple[str, str], ...] = ()
    approvals: Mapping[str, tuple[WindowDecision, ...]] = field(default_factory=dict)

    def approved(self, rule: str) -> tuple[WindowDecision, ...]:
        """The approved decisions on this rule."""
        return self.approvals.get(rule, ())

    def other_subjects(self, rule: str) -> tuple[str, ...]:
        """The premises of this rule that are separate from its window approvals."""
        return tuple(
            subject for kind, subject in self.rules.get(rule, ()) if kind != _APPROVED_WINDOW
        )


def read_premises(
    frame: Mapping[str, object], conditional: set[str], passing: set[str], constructs: set[str]
) -> Premises:
    """The premises of passing rules and the words of the run (#1549)."""
    rules: dict[str, tuple[tuple[str, str], ...]] = {}
    approvals: dict[str, tuple[WindowDecision, ...]] = {}
    for rule, rows in as_object(frame.get("premises", {}), "premises").items():
        if not isinstance(rows, list) or not rows:
            raise CoreError(f"the core frame field premises.{rule} is not a list of premises")
        pairs = []
        decisions = []
        for row in rows:
            fields = as_object(row, f"premises.{rule}[]")
            kind = as_text(fields["kind"], "premises.kind")
            if not _KIND.fullmatch(kind):
                raise CoreError(f"the core frame names a premise of the kind {kind!r}")
            subject = as_text(fields["subject"], "premises.subject")
            decision = WindowDecision.read(fields.get("approval"))
            if (kind == _APPROVED_WINDOW) != (decision is not None):
                raise CoreError("the core frame names an approved premise without its decision")
            if decision is not None:
                if decision.premise_id != subject:
                    raise CoreError("the core frame names an approval with a different premise ID")
                decisions.append(decision)
            pairs.append((kind, subject))
        rules[rule] = tuple(pairs)
        if decisions:
            approvals[rule] = tuple(decisions)
    exceptions = {
        rule for rule, pairs in rules.items() if any(kind == _EXACT_SOURCE for kind, _ in pairs)
    }
    if not exceptions <= constructs:
        raise CoreError("the core frame grants an exact source outside a construct rule")
    if set(approvals) | exceptions != conditional or not set(rules) <= passing | conditional:
        raise CoreError("the core frame premises and its passing rules differ")
    fails = {
        rule: _texts(ids, f"fail_from_declared_reach.{rule}")
        for rule, ids in as_object(
            frame.get("fail_from_declared_reach", {}), "fail_from_declared_reach"
        ).items()
    }
    notes = tuple(
        (
            as_text(as_object(note, "notes[]")["code"], "notes.code"),
            as_text(as_object(note, "notes[]")["text"], "notes.text"),
        )
        for note in _list(frame.get("notes", []), "notes")
    )
    return Premises(rules, None, fails, notes, approvals)


def _list(value: object, where: str) -> list[object]:
    if not isinstance(value, list):
        raise CoreError(f"the core frame field {where} is not a list")
    return value


def _texts(value: object, where: str) -> tuple[str, ...]:
    if not isinstance(value, list):
        raise CoreError(f"the core frame field {where} is not a list")
    return tuple(as_text(item, f"{where}[]") for item in value)


def pass_qualifiers(frame: Mapping[str, object], passing: set[str]) -> dict[str, str]:
    """The rules that pass beyond the reference engine: each is a PASS or a CONDITIONAL PASS."""
    beyond = as_texts(frame["beyond"], "beyond")
    if not passing.issuperset(beyond):
        raise CoreError("the core frame names a rule beyond the reference that does not pass")
    return beyond


def read_trojan_horses(frame: Mapping[str, object]) -> tuple[TrojanHorseRow, ...]:
    """The applied declarations of the run."""
    value = frame.get("trojan_horse_reach", [])
    if not isinstance(value, list):
        raise CoreError("the core frame field trojan_horse_reach is not a list")
    rows = []
    for item in value:
        fields = as_object(item, "trojan_horse_reach[]")
        constant = fields.get("constant")
        rows.append(
            TrojanHorseRow(
                id=as_text(fields["id"], "trojan_horse_reach.id"),
                module=as_text(fields["module"], "trojan_horse_reach.module"),
                line=as_count(fields["line"], "trojan_horse_reach.line"),
                trojan_horse=as_text(fields["trojan_horse"], "trojan_horse_reach.trojan_horse"),
                loads=_texts(fields["loads"], "trojan_horse_reach.loads"),
                changes=_texts(fields["changes"], "trojan_horse_reach.changes"),
                rationale=as_text(fields["rationale"], "trojan_horse_reach.rationale"),
                possible_loads=_texts(
                    fields.get("possible_loads", []), "trojan_horse_reach.possible_loads"
                ),
                covered=_texts(fields.get("covered", []), "trojan_horse_reach.covered"),
                covered_count=as_count(
                    fields.get("covered_count", 0), "trojan_horse_reach.covered_count"
                ),
                constant=None
                if constant is None
                else as_text(constant, "trojan_horse_reach.constant"),
            )
        )
    return tuple(rows)


#: The group of a gap whose trojan horse has an applied declaration: it is a premise, not a job.
DECLARED: Final = "trojan_horse_reach.declared"


def declared(
    subjects: Sequence[str], lines: Sequence[int], trojan_horses: Sequence[TrojanHorseRow]
) -> str | None:
    """The id of the applied declaration of a gap, from its module and the lines of its evidence."""
    for row in trojan_horses:
        if row.module in subjects and row.line in lines:
            return row.id
    return None
