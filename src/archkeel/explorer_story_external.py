# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Show external systems that the story author claims."""

from typing import NotRequired, TypedDict

from .explorer_story_evidence import _Location
from .explorer_story_spec import _ExternalClaim


class _ExternalRow(TypedDict):
    system: str
    label: str
    status: str
    evidence: list[_Location]
    reason: str
    binding: NotRequired[str]
    direction: NotRequired[str]


def _external(claimed: list[_ExternalClaim]) -> list[_ExternalRow]:
    return [
        _ExternalRow(
            system=item["system"],
            direction=item["direction"],
            label=item["system"],
            status="claim",
            evidence=[],
            reason="Author claim; service use is not verified.",
        )
        for item in claimed
    ]
