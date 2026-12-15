# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Guide Studio and MCP to the same evidence for each engineering question."""

from dataclasses import dataclass

from .explorer_filters import number_arg, text_arg
from .explorer_finding import cursor_scope, parse_cursor
from .explorer_pages import bounded
from .explorer_source import Row

_TOOLS = {
    "Architecture": ("engineering_review", "relationship_review", "findings"),
    "Interfaces": ("map", "contract_read", "relationship_review"),
    "Atlas": ("engineering_review", "map"),
    "Compare": ("search", "relations", "source"),
    "Scenarios": ("stories", "story_read", "source"),
    "Verification": ("verification", "findings", "source"),
}


@dataclass(frozen=True)
class _Question:
    id: str
    title: str
    view: str
    principles: tuple[str, ...]
    ask: str
    probe: str
    kinds: tuple[str, ...] = ()


_QUESTIONS = (
    _Question(
        "Q01",
        "Zombie legacy",
        "Compare",
        ("YAGNI",),
        "Which callers still use the old path?",
        "Check external clients and migrations before you remove it.",
    ),
    _Question(
        "Q02",
        "Dual authority",
        "Compare",
        ("SPOT", "DRY"),
        "Who owns the decision that both sites make?",
        "Try the same boundary value at both sites. Check whether their policies should agree.",
    ),
    _Question(
        "Q03",
        "Silent fallbacks",
        "Scenarios",
        ("Integrity",),
        "What replaces missing evidence?",
        "Remove a required input. Can a default still produce an apparent success?",
    ),
    _Question(
        "Q04",
        "Needless abstractions",
        "Atlas",
        ("KISS", "YAGNI"),
        "Which consumer needs this abstraction?",
        "Trace a direct call. Which validation, translation or isolation would disappear?",
    ),
    _Question(
        "Q05",
        "Pass-through layers",
        "Scenarios",
        ("KISS",),
        "Which step only forwards arguments?",
        "Check for an actual policy or trust boundary before removing a step.",
    ),
    _Question(
        "Q06",
        "Dead code",
        "Atlas",
        ("YAGNI",),
        "Which definitions lack an observed user?",
        "Check external entry points, callbacks and scan coverage.",
        ("unused_public",),
    ),
    _Question(
        "Q07",
        "Meaningless stubs",
        "Atlas",
        ("YAGNI",),
        "Does this operation ignore its inputs?",
        "Find two inputs that require different results. Exclude intentional test doubles.",
    ),
    _Question(
        "Q08",
        "Duplicate representations",
        "Compare",
        ("SPOT", "DRY"),
        "Which fields describe the same fact?",
        "Change one field. Does another owner need to repeat the change?",
    ),
    _Question(
        "Q09",
        "Encapsulation leaks",
        "Architecture",
        ("Encapsulation", "SoC"),
        "Does the consumer use a public operation or reach into an implementation?",
        "Check a permitted type transfer against a read of one of its members.",
        ("complete_requires", "interface_boundary", "forbidden_dependency", "sibling_isolation"),
    ),
    _Question(
        "Q10",
        "Excessive public API",
        "Interfaces",
        ("YAGNI", "Encapsulation"),
        "Who needs each published operation?",
        "Check supported external clients before narrowing the port.",
        ("unused_public",),
    ),
    _Question(
        "Q11",
        "Weak typing",
        "Interfaces",
        ("Type safety",),
        "Which signature loses information?",
        "A matching signature can accept an opaque value. Inspect the declared type and its use.",
        ("signature_conformity", "forbidden_construct"),
    ),
    _Question(
        "Q12",
        "Parameter complexity",
        "Interfaces",
        ("Type safety", "KISS"),
        "Which parameters travel together?",
        "Compare real calls. A long signature alone does not justify a new type.",
    ),
    _Question(
        "Q13",
        "Defensive overengineering",
        "Scenarios",
        ("KISS", "YAGNI"),
        "Where does a caller repeat a check?",
        "Check whether untrusted data enters between the two checks.",
    ),
    _Question(
        "Q14",
        "Implicit state machines",
        "Scenarios",
        ("SoC", "Integrity"),
        "Which events change the allowed states?",
        "Try to reach a contradictory pair of flags. Verify the transition with a test.",
    ),
    _Question(
        "Q15",
        "Ownership violations",
        "Architecture",
        ("SPOT", "SoC"),
        "Who owns this module and who makes the decision?",
        "Even a module with one owner can implement another component’s policy.",
        ("complete_assignment",),
    ),
    _Question(
        "Q16",
        "Circular dependencies",
        "Architecture",
        ("SoC",),
        "Which dependency closes the cycle?",
        "Follow each directed edge back to its starting point. Check the source of each hop.",
        ("no_component_cycles",),
    ),
    _Question(
        "Q17",
        "Repeated processing",
        "Scenarios",
        ("DRY",),
        "Which step processes the same input again?",
        "Check input revision and execution count. Two call sites may run on different paths.",
    ),
    _Question(
        "Q18",
        "Performance traps",
        "Scenarios",
        ("KISS",),
        "What work grows with the input?",
        "Double the input and measure time and call count. A static edge has no duration.",
    ),
    _Question(
        "Q19",
        "Excessive permissions",
        "Architecture",
        ("Encapsulation", "YAGNI"),
        "Which grants exceed observed access?",
        "Check the approved scope and rare users before reducing access.",
        (
            "complete_requires",
            "external_dependency_scope",
            "complete_external_scope",
            "layer_order",
        ),
    ),
    _Question(
        "Q20",
        "False completeness",
        "Verification",
        ("Integrity",),
        "What evidence is missing or cut?",
        "Compare delivered and total rows. Check coverage even when there are no findings.",
    ),
    _Question(
        "Q21",
        "Evidence loss",
        "Verification",
        ("Integrity", "SPOT"),
        "Can a reviewer follow the exact finding to source?",
        "Select two findings on one edge and compare their IDs, snapshot and locations.",
    ),
    _Question(
        "Q22",
        "Cosmetic refactoring",
        "Compare",
        ("SoC", "KISS"),
        "Which responsibility moved?",
        "Compare owners and callers before and after the split. File count alone gives no answer.",
    ),
    _Question(
        "Q23",
        "Test slop",
        "Verification",
        ("Integrity",),
        "Which test detects the wrong behavior?",
        "Change the decision and check which assertion fails. A reference alone proves no outcome.",
    ),
    _Question(
        "Q24",
        "Documentation drift",
        "Verification",
        ("SPOT", "Integrity"),
        "Does the documented example match a real caller?",
        "Run the example on the same revision. Compare the arguments, output and error path.",
    ),
)


def _question(identifier: str) -> _Question:
    for row in _QUESTIONS:
        if row.id == identifier:
            return row
    raise ValueError(f"unknown review question: {identifier}")


def question_kinds(question: str) -> tuple[str, ...]:
    """Return related Eval kinds. An empty tuple means manual review."""
    return _question(question).kinds


def question_ids(kind: str) -> list[str]:
    """Return all prompts that can use this rule kind without deciding a verdict."""
    return [q.id for q in _QUESTIONS if kind in q.kinds]


def read_catalog(args: Row, snapshot: str) -> Row:
    """Page the review guide. The snapshot binds subsequent evidence requests."""
    if text_arg(args, "component", "") or text_arg(args, "rule", ""):
        raise ValueError("catalog takes question or principle filters")
    question = text_arg(args, "question", "")
    principle = text_arg(args, "principle", "")
    if principle and not any(principle in row.principles for row in _QUESTIONS):
        raise ValueError(f"unknown engineering principle: {principle}")
    source = (_question(question),) if question else _QUESTIONS
    rows = [row for row in source if not principle or principle in row.principles]
    scope = cursor_scope(snapshot, "catalog", question, principle)
    start = parse_cursor(text_arg(args, "cursor", ""), scope, len(rows), "catalog")
    end = start + number_arg(args, "limit", 8, 25)
    return bounded(
        {
            "snapshot": snapshot,
            "view": "catalog",
            "items": [
                {
                    "id": row.id,
                    "title": row.title,
                    "view": row.view,
                    "ask": row.ask,
                    "probe": row.probe,
                    "principles": list(row.principles),
                    "kinds": list(row.kinds),
                    "tools": [*_TOOLS[row.view], *(("rules",) if row.kinds else ())],
                }
                for row in rows[start:end]
            ],
            "total": len(rows),
            "truncated": end < len(rows),
            "next_cursor": f"{scope}:{end}" if end < len(rows) else None,
        }
    )
