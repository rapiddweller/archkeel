# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The map keeps its card text readable and its frames apart when the system is large."""

from pathlib import Path

import pytest
from studio_dataset import open_studio, publish, studio, topology

pytestmark = pytest.mark.usefixtures("studio_assets")

# The smallest effective size of a card name, in pixels on the screen. A name is the base size
# times the zoom of the view.
READABLE_PX = 10

PROBE = """(() => {
  const scale = new DOMMatrix(getComputedStyle(
    document.querySelector('.studio-whiteboard .react-flow__viewport')).transform).a;
  const names = [...document.querySelectorAll('.studio-whiteboard .ak-wb-name')];
  const frames = [...document.querySelectorAll('.studio-whiteboard .react-flow__node-scopeGroup')]
    .map(node => ({ id: node.dataset.id, ...node.getBoundingClientRect().toJSON() }));
  const overlaps = [];
  for (let i = 0; i < frames.length; i++) for (let j = i + 1; j < frames.length; j++) {
    const a = frames[i], b = frames[j];
    const w = Math.min(a.right, b.right) - Math.max(a.left, b.left);
    const h = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
    if (w > 2 && h > 2) overlaps.push([a.id, b.id]);
  }
  return {
    scale, cards: names.length, frames: frames.length, overlaps,
    smallest: Math.min(...names.map(n => parseFloat(getComputedStyle(n).fontSize) * scale)),
  };
})()"""


def test_a_large_system_map_keeps_card_text_readable_and_frames_apart(tmp_path: Path) -> None:
    snapshot = publish(tmp_path, topology(["Top", "Mid", "Low"], 12))
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        part = "document.querySelector('[data-id=\"part:main\"] .ak-wb-card-button')"
        page.wait(part + " !== null")
        page.evaluate(part + ".focus()")
        page.press("Enter")
        page.wait("document.querySelectorAll('.studio-whiteboard .ak-wb-name').length > 20")
        page.wait("new Promise(resolve => setTimeout(() => resolve(true), 1500))")
        view = page.evaluate(PROBE)
        print("VIEW", view, flush=True)
        assert view["frames"] >= 3 and view["cards"] >= 3, view
        assert view["overlaps"] == [], view
        assert view["smallest"] >= READABLE_PX, view
