# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The `verification` key for a frame that a test plants by hand.

A real run gets this key from the core (`native/report/src/verification.rs`). A planted frame has
none, so the text that reads the result would print "no verification result". This adapter gives a
planted frame the key that the core would give it. It is test code: no product code uses it.
"""

from __future__ import annotations

from typing import Any

WORDS = ("PASS", "CONDITIONAL_PASS", "UNKNOWN", "FAIL")


def published(document: dict[str, Any]) -> dict[str, Any]:
    """Return `document` with the key `verification` added; the frame is changed in place."""
    rules = document.get("rules", {})
    places = document.get("locations", {})
    why = document.get("rule_rationales", {})

    def located(evidence: list[str]) -> list[dict[str, Any]]:
        return [{"column": None, "end_line": None, **places[e]} for e in evidence if e in places]

    findings = [
        {
            "id": row.get("id"),
            "rule": rule,
            "status": "FAIL",
            "source_component": row.get("source_component"),
            "target_component": row.get("target_component"),
            "source": row["source"],
            "target": row.get("target"),
            "cause": row["cause"],
            "evidence": row.get("evidence", []),
            "locations": located(row.get("evidence", [])),
            "origin": row.get("evidence_origin", "unspecified"),
            "guidance": None,
            "rationale": why.get(rule),
            "from_declared_reach": False,
        }
        for rule, rows in document.get("details", {}).items()
        for row in rows
    ]
    gaps = [
        {
            "id": row["subject"],
            "kind": row["kind"],
            "reason": row["reason"],
            "source": "contract",
            "rule": None,
            "action": row.get("action"),
            "detail": None,
            "locations": [],
        }
        for row in document.get("gaps", [])
    ] + [
        {
            "id": row["id"],
            "kind": row["kind"],
            "reason": row["reason"],
            "source": "collection",
            "rule": None,
            "action": None,
            "detail": row.get("detail"),
            "locations": located(row.get("evidence", [])),
        }
        for row in document.get("collection_gaps", [])
    ]
    unknown = [
        {
            "rule": rule,
            "why": document.get("unknown_kinds", {}).get(rule),
            "missing": document.get("explained", {}).get(rule),
            "holds": [],
            "guidance": None,
            "rationale": why.get(rule),
        }
        for rule, (_, status) in rules.items()
        if status == "UNKNOWN"
    ]
    premises = [
        {
            "rule": rule,
            "kind": row["kind"],
            "subject": row["subject"],
            "premise_id": None,
            "decided_by": None,
            "authored_by": None,
            "approved_by": None,
        }
        for rule, rows in document.get("premises", {}).items()
        for row in rows
    ]
    document["verification"] = {
        "kind": "current",
        "mode": document.get("mode", "verification"),
        "status": document["status"],
        "scope": document.get("scope", "complete"),
        "revision": {
            "git_head": None,
            "dirty": False,
            "contract_digest": document.get("contract_digest"),
        },
        "counts": {word: sum(1 for _, s in rules.values() if s == word) for word in WORDS},
        "findings_count": len(findings),
        "gaps_count": len(gaps),
        "findings": findings,
        "gaps": gaps,
        "unknown": unknown,
        "premises": premises,
        "assumption": document.get("premise"),
        "excluded_sources": document.get("excluded_sources", []),
        "rules": [
            {"id": rule, "kind": kind, "status": status, "rationale": why.get(rule)}
            for rule, (kind, status) in sorted(rules.items())
        ],
    }
    return document
