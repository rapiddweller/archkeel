# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Read the stored relationship fields used by story checks."""

import json
from typing import TypedDict, TypeGuard


class StoryLocation(TypedDict):
    """A source location referenced by a story."""

    path: str
    line: int
    reference: str


class _Evidence(TypedDict, total=False):
    reference: str | None
    role: str | None


class _Relation(TypedDict, total=False):
    resolution: str | None
    expression: str | None
    target: str | None
    target_name: str | None
    evidence: list[_Evidence]


def _is_relation(value: object) -> TypeGuard[_Relation]:
    if not isinstance(value, dict) or not all(
        value.get(key) is None or isinstance(value[key], str)
        for key in ("resolution", "expression", "target", "target_name")
    ):
        return False
    evidence = value.get("evidence", [])
    return isinstance(evidence, list) and all(
        isinstance(site, dict)
        and all(
            site.get(key) is None or isinstance(site[key], str) for key in ("reference", "role")
        )
        for site in evidence
    )


def read_story_relation(body: str) -> _Relation:
    """Read a stored relation used by a story."""
    value: object = json.loads(body)
    if not _is_relation(value):
        raise ValueError("invalid story relation in snapshot")
    return value
