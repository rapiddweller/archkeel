# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Browser E2E test for #2643: an unused required grant is no missing port in Studio."""

from __future__ import annotations

from pathlib import Path

import pytest
from test_studio_review_requires_cause_browser import _finding_texts

pytestmark = pytest.mark.usefixtures("studio_assets")


def test_studio_finding_list_names_an_unused_required_grant(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """The grant is required and the code never uses it: no port is missing."""
    runner = "def run() -> None:\n    pass\n"
    by_kind = _finding_texts(tmp_path, release_core, monkeypatch, runner, obligation=True)
    assert set(by_kind) == {"unused_required_grant"}
    text = by_kind["unused_required_grant"]
    assert "required dependency grant has no observed use" in text
    assert "Use it, or drop `obligation`." in text
    assert "port" not in text
