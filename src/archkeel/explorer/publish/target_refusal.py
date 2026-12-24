# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The refusal of a contract tree by the Core: the target store publication has no verdict."""

from typing import TypedDict

from ...exchange.core_json import CoreError


class Issue(TypedDict):
    """One contract issue returned by the Core when refusing a target tree."""

    kind: str
    path: str
    component_id: str | None
    message: str


class TargetRefused(CoreError):
    """The Core refused the contract tree, without a verification verdict."""

    def __init__(self, issues: tuple[Issue, ...]) -> None:
        Exception.__init__(self, "the Core refused the contract tree", issues)

    @property
    def issues(self) -> tuple[Issue, ...]:
        """The issues reported by the Core when refusing the contract tree."""
        value = self.args[1] if len(self.args) > 1 else ()
        return value if isinstance(value, tuple) else ()
