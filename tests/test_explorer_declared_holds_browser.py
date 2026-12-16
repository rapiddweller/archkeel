# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A marker-6 Target shows its declared holds in the browser, as the real core publishes them."""

from __future__ import annotations

from pathlib import Path

from studio_dataset import READY, marker_6_documents, open_studio, publish_target_tree, studio


def test_a_marker_6_target_lists_what_the_build_holds_back(
    tmp_path: Path, core_binary: Path
) -> None:
    snapshot = publish_target_tree(tmp_path, marker_6_documents(), core_binary)
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        page.wait(f"{READY} && document.querySelector('details[data-holds]') !== null")
        text = page.evaluate("document.querySelector('details[data-holds]').textContent")
        assert "held until X9 obligation" in text, text
        assert "held until S8 signature conformity" in text, text
        assert "provides.calls.fetch" in text, text
