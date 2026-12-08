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
        "gap_groups": grouped(document.get("collection_gaps", []), located),
        "missing_packages": missing_packages(document.get("collection_gaps", [])),
        "rules": [
            {"id": rule, "kind": kind, "status": status, "rationale": why.get(rule)}
            for rule, (kind, status) in sorted(rules.items())
        ],
    }
    return document


def grouped(gaps: list[dict[str, Any]], located: Any) -> list[dict[str, Any]]:
    """The collection gaps by kind and cause, largest first (the core's `gap_groups`)."""
    kinds: dict[str, dict[str, list[dict[str, Any]]]] = {}
    for gap in gaps:
        cause = gap["reason"].split(": ", 1)[0]
        kinds.setdefault(gap["kind"], {}).setdefault(cause, []).append(gap)
    groups = []
    for kind, causes in kinds.items():
        rows = [
            {
                "cause": cause,
                "count": len(members),
                "example_reason": members[0]["reason"],
                "example_locations": located(members[0].get("evidence", [])),
                "guidance": FIX_NOT_FOUND if cause == "project_module_not_found" else None,
            }
            for cause, members in causes.items()
        ]
        rows.sort(key=lambda row: (-row["count"], row["cause"]))
        groups.append({"kind": kind, "count": sum(r["count"] for r in rows), "causes": rows})
    return sorted(groups, key=lambda group: (-group["count"], group["kind"]))


def missing_packages(gaps: list[dict[str, Any]]) -> dict[str, Any] | None:
    """The unresolved imports of bare package names, by package (the core's `missing_packages`)."""
    counts: dict[str, int] = {}
    for gap in gaps:
        specifier = gap["reason"].removeprefix("Unresolved module: ")
        if (
            specifier == gap["reason"]
            or not specifier
            or specifier[0] in "./~#"
            or ":" in specifier
        ):
            continue
        parts = specifier.split("/")
        name = "/".join(parts[:2]) if specifier.startswith("@") else parts[0]
        counts[name] = counts.get(name, 0) + 1
    if not counts:
        return None
    ranked = sorted(counts.items(), key=lambda item: (-item[1], item[0]))
    return {
        "count": sum(counts.values()),
        "packages": [{"name": name, "count": count} for name, count in ranked],
        "guidance": FIX_NOT_INSTALLED,
    }


FIX_NOT_FOUND = (
    "generate or build the module before the scan, or leave out the files that import it."
)
FIX_NOT_INSTALLED = (
    "if they are not installed, install them (your package manager) and run again; "
    "or leave out the files that import them."
)
