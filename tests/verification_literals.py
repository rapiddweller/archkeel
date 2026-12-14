# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Literal `verification` results for a frame that a test plants by hand.

A real run gets this key from the core (`native/report/src/verification.rs`). A planted frame has
none, so the text would print "no verification result". These functions only shape the data that
the test states: they count nothing, group nothing and decide nothing. The caller writes each
number. No product code uses this module.
"""

from __future__ import annotations

from typing import Any


def result(
    status: str,
    counts: dict[str, int],
    **more: Any,
) -> dict[str, Any]:
    """A result: `counts` is written by the caller, every list defaults to empty."""
    total = {"PASS": 0, "CONDITIONAL_PASS": 0, "UNKNOWN": 0, "FAIL": 0, **counts}
    evaluated = sum(total.values())
    return {
        "kind": "current",
        "mode": "verification",
        "status": status,
        "scope": "complete",
        "revision": {"git_head": None, "dirty": False, "contract_revision": None},
        "counts": total,
        "declared_rules_count": evaluated,
        "builtin_checks_count": 0,
        "evaluated_rules_count": evaluated,
        "findings_count": 0,
        "gaps_count": 0,
        "gap_breakdown": {"collection": 0, "contract": 0},
        "coverage": [{"part": None, "states": None}],
        "undecided_accesses": 0,
        "undecided_evidence_ids": 0,
        "access_causes": [],
        "applied_premises": 0,
        "shared_window_gap_ids": 0,
        "access_conformance": {"items": []},
        "findings": [],
        "gaps": [],
        "unknown": [],
        "premises": [],
        "assumption": None,
        "excluded_sources": [],
        "gap_groups": [],
        "missing_packages": None,
        "windows": [],
        "window_rules": [],
        "rules": [],
        **more,
    }


def finding(rule: str, source: str, target: str | None, **more: Any) -> dict[str, Any]:
    """A finding row of the rule `rule`."""
    return {
        "id": None,
        "rule": rule,
        "status": "FAIL",
        "source_component": None,
        "target_component": None,
        "source": source,
        "target": target,
        "observed_binding": None,
        "contract_declaration": None,
        "cause": "forbidden dependency",
        "evidence": [],
        "locations": [],
        "origin": "observed",
        "guidance": None,
        "rationale": None,
        "from_declared_reach": False,
        "declared_by": [],
        "members": None,
        "path": [],
        **more,
    }


def gap(identifier: str, kind: str, reason: str, **more: Any) -> dict[str, Any]:
    """A gap row (a collection gap unless `source` says otherwise)."""
    return {
        "id": identifier,
        "source": "collection",
        "kind": kind,
        "rule": None,
        "reason": reason,
        "action": None,
        "detail": None,
        "locations": [],
        **more,
    }


def unknown(rule: str, why: str, missing: str, **more: Any) -> dict[str, Any]:
    """An UNKNOWN rule with the evidence that is missing."""
    return {
        "rule": rule,
        "why": why,
        "missing": missing,
        "holds": [],
        "guidance": None,
        "rationale": None,
        **more,
    }


def place(path: str, line: int) -> dict[str, Any]:
    """A source location."""
    return {"path": path, "line": line, "column": None, "end_line": None}
