# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Name the CLI commands."""

from enum import StrEnum


class Command(StrEnum):
    """Each registered command."""

    VALIDATE = "validate"
    REPORT = "report"
    RULES = "rules"
    SKILL = "skill"
    EXPLORE = "explore"
    INIT = "init"
    STUDIO = "studio"
