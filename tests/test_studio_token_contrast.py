# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The colour tokens of Studio keep their text readable in both themes (WCAG 2.1 AA).

Status words and labels need a contrast of 4.5:1; the focus ring needs 3:1 against each surface it
sits on. This replaces the check that the retired HTML report made on the same token file.
Not claimed: colour-vision simulation of language badges (the badges are retired).
"""

from __future__ import annotations

import re
from pathlib import Path

import pytest

TEXT_COLORS = """e => {
    const ctx = document.createElement('canvas').getContext('2d');
    let node = e;
    while (getComputedStyle(node).backgroundColor === 'rgba(0, 0, 0, 0)')
        node = node.parentElement;
    return [getComputedStyle(e).color, getComputedStyle(node).backgroundColor]
        .map(color => { ctx.fillStyle = color; return ctx.fillStyle; });
}"""

TOKENS = Path(__file__).parents[1] / "src/archkeel/cli/assets/explorer-tokens.css"
TEXT = (
    ("--ink", "--surface-0"),
    ("--ink", "--surface-1"),
    ("--ink", "--surface-2"),
    ("--ink-muted", "--surface-1"),
    ("--ink-muted", "--surface-2"),
    ("--pass", "--surface-1"),
    ("--fail", "--surface-1"),
    ("--unknown", "--surface-1"),
    ("--accent-text", "--surface-1"),
    ("--pass-text", "--pass-subtle"),
    ("--fail-text", "--fail-subtle"),
    ("--unknown-text", "--unknown-subtle"),
    ("--fail-text", "--surface-1"),
    ("--unknown-text", "--surface-1"),
)
FOCUS = (("--focus", "--surface-0"), ("--focus", "--surface-1"), ("--focus", "--surface-2"))


def _theme(theme: str) -> dict[str, str]:
    source = TOKENS.read_text(encoding="utf-8")
    pattern = (
        r':root,\[data-theme="dark"\]\{([^}]*)\}'
        if theme == "dark"
        else r'\[data-theme="light"\]\{([^}]*)\}'
    )
    block = re.search(pattern, source)
    assert block, f"missing {theme} tokens"
    return dict(re.findall(r"(--[^:]+):([^;]+)", block.group(1)))


def _luminance(color: str) -> float:
    def linear(channel: float) -> float:
        return channel / 12.92 if channel <= 0.04045 else ((channel + 0.055) / 1.055) ** 2.4

    red, green, blue = (linear(int(color[i : i + 2], 16) / 255) for i in (1, 3, 5))
    return 0.2126 * red + 0.7152 * green + 0.0722 * blue


def _ratio(first: str, second: str) -> float:
    high, low = sorted((_luminance(first), _luminance(second)), reverse=True)
    return (high + 0.05) / (low + 0.05)


@pytest.mark.parametrize("theme", ["dark", "light"])
def test_status_words_and_labels_meet_aa_and_the_focus_ring_meets_three_to_one(theme: str) -> None:
    tokens = _theme(theme)
    weak = [
        (a, b, round(_ratio(tokens[a], tokens[b]), 2))
        for a, b in TEXT
        if _ratio(tokens[a], tokens[b]) < 4.5
    ]
    ring = [
        (a, b, round(_ratio(tokens[a], tokens[b]), 2))
        for a, b in FOCUS
        if _ratio(tokens[a], tokens[b]) < 3
    ]
    assert not weak and not ring, (weak, ring)


def test_a_pair_below_the_bound_is_detected() -> None:
    assert _ratio("#777777", "#808080") < 4.5
