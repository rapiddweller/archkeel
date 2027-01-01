# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The refusal of a contract tree by the Core: the target store publication has no verdict."""

from typing import TypedDict

from ...exchange.core_json import CoreError, as_object, as_text


class Issue(TypedDict):
    """One contract issue returned by the Core when refusing a target tree."""

    kind: str
    path: str
    component_id: str | None
    message: str


def parse_refusal_issues(raw_issues: object) -> tuple[Issue, ...]:
    """Decode structured refusal issues returned by `archkeel-core scan --store`."""
    if not isinstance(raw_issues, list):
        raise CoreError("the Core refused the contract tree without structured issues")
    issues: list[Issue] = []
    for item in raw_issues:
        row = as_object(item, "issue")
        kind = as_text(row.get("kind"), "kind")
        message = as_text(row.get("message"), "message")
        if not kind:
            raise CoreError("empty kind")
        if not message:
            raise CoreError("empty message")
        cid = row.get("component_id")
        issues.append(
            {
                "kind": kind,
                "path": as_text(row.get("path"), "issue.path"),
                "component_id": as_text(cid, "issue.component_id") if cid is not None else None,
                "message": message,
            }
        )
    return tuple(issues)


class TargetRefused(CoreError):
    """The Core refused the contract tree, without a verification verdict."""

    def __init__(self, issues: tuple[Issue, ...]) -> None:
        Exception.__init__(self, "the Core refused the contract tree", issues)

    @property
    def issues(self) -> tuple[Issue, ...]:
        """The issues reported by the Core when refusing the contract tree."""
        value = self.args[1] if len(self.args) > 1 else ()
        return value if isinstance(value, tuple) else ()
