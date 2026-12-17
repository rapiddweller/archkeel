# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Name the CLI commands and checks, including those refused on this release."""

from enum import StrEnum


class Command(StrEnum):
    """Each registered command, including commands that this line still refuses."""

    VALIDATE = "validate"
    REPORT = "report"
    RULES = "rules"
    SKILL = "skill"
    CHECK = "check"
    EXPLORE = "explore"
    INIT = "init"
    STUDIO = "studio"


class CheckKind(StrEnum):
    """The kinds of check that a run states as active."""

    LOCK = "accepted lock authentication"
    RATCHETS = "measurement ratchets"
    GUARDRAILS = "architecture guardrails"
    SELECTED_CHANGES = "selected changes and empty declaration"
    GIT = "Git order and accepted policy checks"
    HOST = "host publication order"
