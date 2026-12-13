# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Show external systems that the story author claims."""

from typing import NotRequired, TypedDict

from .explorer_story_evidence import StoryLocation
from .explorer_story_spec import ExternalClaim


class ExternalRow(TypedDict):
    """An external system claim in a story."""

    system: str
    label: str
    status: str
    evidence: list[StoryLocation]
    reason: str
    binding: NotRequired[str]
    direction: NotRequired[str]


def external_claim_rows(claimed: list[ExternalClaim]) -> list[ExternalRow]:
    """Project external system claims for a story."""
    return [
        ExternalRow(
            system=item["system"],
            direction=item["direction"],
            label=item["system"],
            status="claim",
            evidence=[],
            reason="Author claim; service use is not verified.",
        )
        for item in claimed
    ]
