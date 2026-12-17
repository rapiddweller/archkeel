# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Guide Studio and MCP to the same evidence for each engineering question."""

from dataclasses import dataclass, field
from enum import StrEnum

from ..records.filters import number_arg, text_arg
from ..records.locations import Row
from ..records.pages import bounded, cursor_scope, parse_cursor

_TOOLS = {
    "Architecture": ("engineering_review", "relationship_review", "findings"),
    "Interfaces": ("map", "engineering_review", "relationship_review"),
    "Atlas": ("engineering_review", "map"),
    "Explore": ("search", "relations", "source"),
    "Scenarios": ("stories", "story_read", "source"),
    "Verification": ("verification", "findings", "source"),
}


class _Method(StrEnum):
    CHECK = "Deterministic check"
    INPUT = "Additional evidence"
    SIGNAL = "Measurement"
    REVIEW = "Review"


@dataclass(frozen=True)
class _Question:
    id: str
    title: str
    view: str
    principles: tuple[str, ...]
    ask: str
    probe: str
    kinds: tuple[str, ...] = ()
    method: _Method = field(kw_only=True)
    evidence: str = field(kw_only=True)


_QUESTIONS = (
    _Question(
        "Q01",
        "Zombie legacy",
        "Explore",
        ("YAGNI",),
        "Which callers still use the old path?",
        "Check external clients and migrations before you remove it.",
        method=_Method.INPUT,
        evidence="Callers of both paths and a list of supported entry points.",
    ),
    _Question(
        "Q02",
        "Dual authority",
        "Explore",
        ("SPOT", "DRY"),
        "Who owns the decision that both sites make?",
        "Try the same boundary value at both sites. Check whether their policies should agree.",
        method=_Method.REVIEW,
        evidence="Both decision sites and the policy that each owner must enforce.",
    ),
    _Question(
        "Q03",
        "Silent fallbacks",
        "Scenarios",
        ("Integrity",),
        "What replaces missing evidence?",
        "Remove a required input. Can a default still produce an apparent success?",
        method=_Method.INPUT,
        evidence="Required inputs and the observed result when one is absent.",
    ),
    _Question(
        "Q04",
        "Needless abstractions",
        "Atlas",
        ("KISS", "YAGNI"),
        "Which consumer needs this abstraction?",
        "Trace a direct call. Which validation, translation or isolation would disappear?",
        method=_Method.REVIEW,
        evidence="Current consumers and the guarantees of the abstraction.",
    ),
    _Question(
        "Q05",
        "Pass-through layers",
        "Scenarios",
        ("KISS",),
        "Which step only forwards arguments?",
        "Check for an actual policy or trust boundary before removing a step.",
        method=_Method.REVIEW,
        evidence="Inputs, outputs and side effects at each step.",
    ),
    _Question(
        "Q06",
        "Dead code",
        "Atlas",
        ("YAGNI",),
        "Which definitions lack an observed user?",
        "Check external entry points, callbacks and scan coverage.",
        ("unused_public",),
        method=_Method.SIGNAL,
        evidence="Definitions and incoming references within the scanned scope.",
    ),
    _Question(
        "Q07",
        "Meaningless stubs",
        "Atlas",
        ("YAGNI",),
        "Does this operation ignore its inputs?",
        "Find two inputs that require different results. Exclude intentional test doubles.",
        method=_Method.INPUT,
        evidence="Expected and actual outputs for distinct inputs.",
    ),
    _Question(
        "Q08",
        "Duplicate representations",
        "Explore",
        ("SPOT", "DRY"),
        "Which fields describe the same fact?",
        "Change one field. Does another owner need to repeat the change?",
        method=_Method.REVIEW,
        evidence="Field meanings, writers and serialization boundaries.",
    ),
    _Question(
        "Q09",
        "Encapsulation leaks",
        "Architecture",
        ("Encapsulation", "SoC"),
        "Does the consumer use a public operation or reach into an implementation?",
        "Check a permitted type transfer against a read of one of its members.",
        ("complete_requires", "interface_boundary", "forbidden_dependency", "sibling_isolation"),
        method=_Method.CHECK,
        evidence="Resolved accesses, provider publications and explicit grants.",
    ),
    _Question(
        "Q10",
        "Excessive public API",
        "Interfaces",
        ("YAGNI", "Encapsulation"),
        "Who needs each published operation?",
        "Check supported external clients before narrowing the port.",
        ("unused_public",),
        method=_Method.SIGNAL,
        evidence="Published operations and observed consumers per operation.",
    ),
    _Question(
        "Q11",
        "Weak typing",
        "Interfaces",
        ("Type safety",),
        "Which signature loses information?",
        "A matching signature can accept an opaque value. Inspect the declared type and its use.",
        ("signature_conformity", "forbidden_construct"),
        method=_Method.CHECK,
        evidence="Resolved signatures and the configured type restrictions.",
    ),
    _Question(
        "Q12",
        "Parameter complexity",
        "Interfaces",
        ("Type safety", "KISS"),
        "Which parameters travel together?",
        "Compare real calls. A long signature alone does not justify a new type.",
        method=_Method.SIGNAL,
        evidence="Parameter counts and argument groups at independent call sites.",
    ),
    _Question(
        "Q13",
        "Defensive overengineering",
        "Scenarios",
        ("KISS", "YAGNI"),
        "Where does a caller repeat a check?",
        "Check whether untrusted data enters between the two checks.",
        method=_Method.REVIEW,
        evidence="Validation sites and input changes between them.",
    ),
    _Question(
        "Q14",
        "Implicit state machines",
        "Scenarios",
        ("SoC", "Integrity"),
        "Which events change the allowed states?",
        "Try to reach a contradictory pair of flags. Verify the transition with a test.",
        method=_Method.INPUT,
        evidence="Allowed transitions and recorded before and after states.",
    ),
    _Question(
        "Q15",
        "Ownership violations",
        "Architecture",
        ("SPOT", "SoC"),
        "Who owns this module and who makes the decision?",
        "Even a module with one owner can implement another component’s policy.",
        ("complete_assignment",),
        method=_Method.REVIEW,
        evidence="Contract assignments, responsibilities and decision sites.",
    ),
    _Question(
        "Q16",
        "Circular dependencies",
        "Architecture",
        ("SoC",),
        "Which dependency closes the cycle?",
        "Follow each directed edge back to its starting point. Check the source of each hop.",
        ("no_component_cycles",),
        method=_Method.CHECK,
        evidence="Directed imports and coverage at the configured module or component level.",
    ),
    _Question(
        "Q17",
        "Repeated processing",
        "Scenarios",
        ("DRY",),
        "Which step processes the same input again?",
        "Check input revision and execution count. Two call sites may run on different paths.",
        method=_Method.INPUT,
        evidence="Call counts per input digest and cache hits for one run.",
    ),
    _Question(
        "Q18",
        "Performance traps",
        "Scenarios",
        ("KISS",),
        "What work grows with the input?",
        "Double the input and measure time and call count. A static edge has no duration.",
        method=_Method.SIGNAL,
        evidence="Phase timings, memory peaks and input sizes for comparable runs.",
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
        method=_Method.SIGNAL,
        evidence="Granted operations and measured uses for the same consumer.",
    ),
    _Question(
        "Q20",
        "False completeness",
        "Verification",
        ("Integrity",),
        "What evidence is missing or cut?",
        "Compare delivered and total rows. Check coverage even when there are no findings.",
        method=_Method.INPUT,
        evidence="Expected scope, delivered rows, totals, truncation and gaps.",
    ),
    _Question(
        "Q21",
        "Evidence loss",
        "Verification",
        ("Integrity", "SPOT"),
        "Can a reviewer follow the exact finding to source?",
        "Select two findings on one edge and compare their IDs, snapshot and locations.",
        method=_Method.INPUT,
        evidence="Original findings and returned source references on one snapshot.",
    ),
    _Question(
        "Q22",
        "Cosmetic refactoring",
        "Explore",
        ("SoC", "KISS"),
        "Which responsibility moved?",
        "Compare owners and callers before and after the split. File count alone gives no answer.",
        method=_Method.REVIEW,
        evidence="Both revisions and the responsibility of each changed module.",
    ),
    _Question(
        "Q23",
        "Test slop",
        "Verification",
        ("Integrity",),
        "Which test detects the wrong behavior?",
        "Change the decision and check which assertion fails. A reference alone proves no outcome.",
        method=_Method.INPUT,
        evidence="A passing control and a failing test for a specific defect.",
    ),
    _Question(
        "Q24",
        "Documentation drift",
        "Verification",
        ("SPOT", "Integrity"),
        "Does the documented example match a real caller?",
        "Run the example on the same revision. Compare the arguments, output and error path.",
        method=_Method.INPUT,
        evidence="A versioned example and its actual execution result.",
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
                    "method": row.method.value,
                    "evidence": row.evidence,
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
