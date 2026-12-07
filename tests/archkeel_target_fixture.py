# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The owner target fixture stays marker-5 until the Contract owner migrates it (S1)."""

import pytest

ARCHKEEL_TARGET_IS_MARKER_5 = pytest.mark.skip(
    reason="fixtures/archkeel-target is still marker-5; the Contract owner migrates it to marker-6"
)
