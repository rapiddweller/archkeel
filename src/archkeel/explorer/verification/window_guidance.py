# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Say in plain words why a window is open and what an agent can do (AD-2260, AD-2374, AD-1810).

The text only restates published fields. It decides nothing: a window is closed by a door in the
code or by an independent human GitHub review, never by an agent (AD-3580).
"""

from __future__ import annotations

import json
from collections.abc import Callable, Mapping
from typing import Final

from ..records.locations import Row
from ..records.rows import record_object, row_iter

_MEANING: Final = {
    "python_writer": (
        "The code writes to an attribute that the scan cannot prove belongs to the writing object."
        " The write can change state that another module reads."
    ),
    "python_runtime": (
        "The code chooses at run time what to execute or load, for example eval, exec, compile,"
        " an import by name or pickle. The scan cannot see the target."
    ),
    "python_import_system": (
        "The code changes the import system. Later imports can resolve to other modules."
    ),
}
# A rule that reads PASS holds no window open.
_CLOSED: Final = frozenset({"PASS"})
_FALLBACK: Final = "The scan cannot prove what this code does at run time."

# Keys are the `ApprovalRejection` values that the core publishes.
_REJECTION: Final = {
    "human_authorization_missing": (
        "The contract holds an entry for this window. No independent human review in GitHub is"
        " bound to its entry_digest, so the entry does not apply."
    ),
    "incomplete_inventory": "The scan did not establish the full set of windows.",
    "class_changed": "The set changed. Read the pattern delta and request a new review.",
    "digest_changed": "The entry text changed after the review. A human must review it again.",
    "witness_changed": "The code at the site changed after the review. A human must review again.",
    "ambiguous_operation": "More than one operation matches the entry. Narrow the site first.",
}
_DOOR: Final = (
    "Replace the runtime effect with written structure: a declared operation, a typed value or a"
    " fixed import. Then call rescan. The window must be gone."
)
_APPROVE: Final = (
    "Propose an approval entry with a reason. A human reviews it in GitHub and the review binds to"
    " its entry_digest. Until then the window stays open."
)
_LIMIT: Final = (
    "An agent cannot approve or close a window. contract_edit returns authorized=false."
    " Only a door in the code or an independent human review closes it."
)


#: Sent once per page, not once per window.
PAGE_GUIDANCE: Final = {"door": _DOOR, "approve": _APPROVE, "agent_limit": _LIMIT}


def guided(items: list[Row], document: Row) -> list[Row]:
    """Add `guidance` to each window item. The window itself stays as published."""
    verdicts = record_object(document.get("rules", {}))
    open_rules = {
        rule: set(ids)
        for rule, held in record_object(document.get("rule_windows", {})).items()
        if isinstance(held, dict)
        and isinstance(ids := held.get("ids"), list)
        and _status(verdicts.get(rule)) not in _CLOSED
    }
    return [_guide(item, open_rules) for item in items]


def _status(entry: object) -> str | None:
    """The rule frame stores `[kind, status]`. A missing rule counts as open, never as closed."""
    return str(entry[1]) if isinstance(entry, list) and len(entry) > 1 else None


def _guide(item: Row, open_rules: dict[str, set[object]]) -> Row:
    """The core publishes `approval` only for a window that an approval closes (AD-1810)."""
    window = record_object(item["window"])
    approved = window.get("approval") is not None
    rejected = list(row_iter(window.get("rejected_approvals")))
    guidance: Row = {
        "state": "approved" if approved else "open",
        "meaning": _MEANING.get(str(window.get("window_kind")), _FALLBACK),
        "also_holds_rules": []
        if approved
        else sorted(r for r, ids in open_rules.items() if window.get("id") in ids),
        "existing_approvals": [
            {**r, "meaning": _REJECTION.get(str(r.get("reason")), "The entry does not apply.")}
            for r in rejected
        ],
    }
    if not (approved or rejected) and record_object(window.get("runtime_site", {})):
        guidance["approval_draft"] = {
            "status": "proposal_only",
            "premise_id": None,
            "rationale": None,
            "entry_digest": None,
            "to_complete": (
                "Copy window_kind and runtime_site of this window into the entry. A person writes"
                " premise_id and the reason. The core sets entry_digest."
            ),
        }
    return item | {"guidance": guidance}


def window_location_ids(value: object, valid: Mapping[str, object], found: set[str]) -> None:
    """Collect every location id referenced by evidence or locations fields inside one window."""
    if isinstance(value, dict):
        for key, item in value.items():
            if key in {"evidence", "evidence_ids", "locations"}:
                if isinstance(item, str) and item in valid:
                    found.add(item)
                elif isinstance(item, list):
                    for entry in item:
                        if isinstance(entry, str) and entry in valid:
                            found.add(entry)
            elif isinstance(item, (dict, list)):
                window_location_ids(item, valid, found)
    elif isinstance(value, list):
        for item in value:
            window_location_ids(item, valid, found)


def class_page(
    document: Row, component: str, cursor: str, header: Row
) -> tuple[Callable[[int], Row], int]:
    """Page the complete, ordered membership that Eval published, never a filtered page."""
    inventories = record_object(document.get("window_inventory", {}))
    matches = [
        (rule, draft)
        for rule, inventory in inventories.items()
        for draft in row_iter(record_object(inventory).get("class_drafts"))
        if draft.get("component") == component
    ]
    if not component or len(matches) != 1:
        raise ValueError("Select one component with a complete, reviewable own-state class.")
    rule, draft = matches[0]
    digest = draft["set_digest"]
    covered, excluded = draft["ids"], draft["excluded_ids"]
    if not isinstance(covered, list) or not covered or not isinstance(excluded, list):
        raise ValueError("Missing class members")
    ids = covered + excluded
    windows = record_object(document["windows"])
    sites = {
        row["id"]: {key: site[key] for key in ("path", "caller", "witness")}
        for row in row_iter(windows[rule])
        if isinstance(site := row.get("runtime_site"), dict)
    }
    if not all(sites.get(key) for key in ids):
        raise ValueError("The snapshot lacks a class witness")
    start = 0
    if cursor:
        previous, last = json.loads(cursor)
        if previous != digest or last not in ids:
            raise ValueError("Stale class cursor: restart the proposal")
        start = ids.index(last) + 1

    def render(shown: int) -> Row:
        end = start + shown
        return header | {
            "status": "proposal_only",
            "authorized": False,
            "window_kind": draft["window_kind"],
            "approved_by": "",
            "authored_by": "agent",
            "decided_by": "agent",
            "rationale": "",
            "site": {
                "component": component,
                "cause": draft["cause"],
                "set_digest": digest,
                "sites": [sites[key] for key in covered[start:end]],
                "excluded": [sites[key] for key in ids[max(start, len(covered)) : end]],
            },
            "total": len(ids),
            "excluded_total": len(excluded),
            "truncated": end < len(ids),
            "next_cursor": json.dumps([digest, ids[end - 1]]) if end < len(ids) else None,
        }

    return render, len(ids) - start
