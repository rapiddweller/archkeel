# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check grouping, edge routing and readable zoom in large Explorer layouts."""

import subprocess
import time
from collections.abc import Iterator
from pathlib import Path

import pytest
from explorer_support import (
    Browser,
    browser,
    serve,
    shell_layer_components,
    shell_layer_frames,
    write_pages,
)

PAGES = {"system": (None, "docs/architecture/architecture-system.json")}
CORE = "PART%3Acore"
# The click on a view and the ready layout: 3 s before issue 1488, 0.1 s after it on a laptop.
BUDGET_SECONDS = 2.0
# The readable floor of `fit` in flow/canvas.js (READABLE_SCALE).
READABLE_ZOOM = 85
STATE = "document.getElementById('flow').dataset.layoutState"
VISIBLE_CARDS = """(() => {
  const canvas = document.querySelector('#flow .flow-canvas').getBoundingClientRect();
  return [...document.querySelectorAll('#flow svg [data-uml-id] .card')].filter((card) => {
    const box = card.getBoundingClientRect();
    return box.left >= canvas.left && box.right <= canvas.right
      && box.top >= canvas.top && box.bottom <= canvas.bottom;
  }).length;
})()"""


def test_layer_rank_orders_the_shared_elk_layout() -> None:
    script = """
global.window = global;
global.ELK = require('./native/report/assets/explorer/elkjs-0.12.0.bundled.js');
require('./native/report/assets/explorer/report-placement.js');
(async () => {
  const nodes = [2, 0, 1].map(rank => ({id: `LAYER:${rank}`, layerRank: rank}));
  const result = await ArchkeelReportPlacement.layoutAtlas({
    componentOverview: true, parentId: null, nodes,
    edges: [{id: 'import', layoutId: 'import',
      source: 'LAYER:2', target: 'LAYER:0', label: 'import'}],
    components: [],
    cardWidth: 200, cardHeights: {'LAYER:0': 150, 'LAYER:1': 150, 'LAYER:2': 150},
  });
  const positions = [0, 1, 2].map(rank => result.positions[`component:LAYER:${rank}`].y);
  if (!(positions[0] > positions[1] && positions[1] > positions[2])) process.exit(1);
})().catch(error => { console.error(error); process.exit(1); });
"""
    result = subprocess.run(
        ["node", "-e", script], cwd=Path(__file__).resolve().parents[1], check=False
    )
    assert result.returncode == 0


def test_scope_layout_accepts_other_names_and_no_layer_order() -> None:
    script = """
global.window = global;
global.ELK = require('./native/report/assets/explorer/elkjs-0.12.0.bundled.js');
require('./native/report/assets/explorer/report-placement.js');
(async () => {
  for (const ranks of [[0, 1], [0, 1, 2, 3, 4], []]) {
    const nodes = ranks.length
      ? ranks.map(rank => ({id: `area-${rank}`, layerRank: rank, width: 140, height: 50}))
      : ['observed-a', 'observed-b', 'observed-c'].map(id => ({id, width: 140, height: 50}));
    const {graph, expected} = ArchkeelReportPlacement.buildScopeGraph(
      nodes, [], ranks.length > 0, 'groups', 'root');
    const layout = await ArchkeelReportPlacement.layout(graph);
    const decoded = ArchkeelReportPlacement.decodeLayout(layout, expected);
    if (Object.keys(decoded.positions).length !== nodes.length) process.exit(1);
    if (ranks.length > 1 && !ranks.slice(1).every((rank) =>
      decoded.positions[`node:area-${rank - 1}`].y > decoded.positions[`node:area-${rank}`].y))
      process.exit(1);
  }
})().catch(error => { console.error(error); process.exit(1); });
"""
    result = subprocess.run(
        ["node", "-e", script], cwd=Path(__file__).resolve().parents[1], check=False
    )
    assert result.returncode == 0

@pytest.fixture(scope="module")
def site(release_core: Path, tmp_path_factory: pytest.TempPathFactory) -> Iterator[str]:
    folder = tmp_path_factory.mktemp("site")
    write_pages(release_core, folder, PAGES)
    with serve(folder) as base:
        yield base


@pytest.fixture(scope="module")
def page(tmp_path_factory: pytest.TempPathFactory) -> Iterator[Browser]:
    with browser(tmp_path_factory.mktemp("profile")) as driven:
        yield driven


def choose(page: Browser, content: str) -> float:
    """Click the Components or Modules choice; the seconds until the layout is ready."""
    started = time.monotonic()
    page.evaluate(
        "document.querySelector("
        f"'#flow .atlas-content-choice button[data-content=\"{content}\"]').click()"
    )
    page.wait(f"{STATE} === 'ready' || {STATE} === 'error'", timeout=30)
    elapsed = time.monotonic() - started
    assert page.evaluate(STATE) == "ready"
    page.settle()
    return elapsed


def test_a_modules_view_over_one_screen_shows_only_modules_that_share_no_prefix(
    site: str, page: Browser
) -> None:
    # AD-794: above the limit a level is grouped by its structure, never by ranges of names; what
    # stays over the limit are modules that share no directory and no file prefix.
    page.open(f"{site}/system.html")
    assert page.evaluate("ArchkeelFlow.reportScene.atlas.module_box_limit") == 30
    over = page.evaluate(
        "(() => { const R = ArchkeelFlow.reportScene, A = R.atlas;"
        " const prefix = (n) => n.module.path.split('/').at(-1).split('.')[0].split('_')[0];"
        " return A.levels.map((l) => [l.parent_id, R.atlasModuleScene(l, 'diagram').nodes])"
        ".filter(([, nodes]) => nodes.length > A.module_box_limit)"
        ".map(([id, nodes]) => {"
        " const loose = nodes.filter((n) => n.kind === 'module').map(prefix);"
        " return [id, loose.length, new Set(loose).size]; }); })()"
    )
    assert all(loose == distinct for _, loose, distinct in over), over
    assert not page.evaluate(
        "ArchkeelFlow.reportScene.atlas.components.filter((c) => / to /.test(c.label)).length"
    )


def test_a_module_box_carries_the_language_of_its_part(site: str, page: Browser) -> None:
    # The Language perspective said "No tagged objects on this diagram" on a module level.
    page.open(f"{site}/system.html?scope=SHELL-ENTRY&content=modules")
    found = page.evaluate(
        "(() => { const flow = document.getElementById('flow');"
        " const boxes = [...flow.querySelectorAll('svg [data-uml-kind=\"module\"]')];"
        " return { boxes: boxes.length,"
        " tagged: boxes.map((g) => g.querySelector('.ak-tag')?.dataset.language || null),"
        " chips: [...flow.querySelectorAll('.ak-chip')].map((c) => c.textContent.trim()),"
        " empty: flow.textContent.includes('No tagged objects on this diagram') }; })()"
    )
    assert found["boxes"] > 0
    assert found["tagged"] == ["python"] * found["boxes"], found
    assert found["chips"] == [f"python{found['boxes']}"] or found["chips"] == [
        f"python {found['boxes']}"
    ], found
    assert not found["empty"]


def test_two_stacked_boxes_get_a_direct_edge(site: str, page: Browser) -> None:
    # A tall canvas makes the layout wrap the two parts of the system into two rows.
    page.open(f"{site}/system.html")
    shell, core, points = page.evaluate(
        """(async () => {
          document.querySelector('#flow .flow-canvas').style.height = '3000px';
          const card = { 'PART:shell': 178, 'PART:core': 178 };
          const result = await ArchkeelReportLayout.layoutAtlas({
            componentOverview: true, parentId: null,
            nodes: [{ id: 'PART:shell' }, { id: 'PART:core' }],
            edges: [{ id: 'e', layoutId: 'interface:x', source: 'PART:shell',
              target: 'PART:core', label: 'Core frame protocol' }],
            components: [], cardWidth: 200, cardHeights: card });
          document.querySelector('#flow .flow-canvas').style.height = '';
          const box = (id) => { const p = result.positions[`component:${id}`];
            return [p.x, p.x + 200, p.y, p.y + card[id]]; };
          return [box('PART:shell'), box('PART:core'),
            result.routes.get('edge:interface:x').points];
        })()"""
    )
    assert shell[3] <= core[2] and shell[0] < core[1] and core[0] < shell[1], "not stacked"
    assert len(points) - 2 <= 2, points


def test_the_first_view_after_opening_a_level_link_is_readable(site: str, page: Browser) -> None:
    page.open(f"{site}/system.html")
    page.evaluate("ArchkeelFlow.openComponent('PART:core')")
    page.settle()
    page.evaluate("new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)))")
    zoom = page.evaluate("document.querySelector('#flow .flow-zoom-value').textContent")
    assert int(zoom.rstrip("%")) >= READABLE_ZOOM
    assert page.evaluate(VISIBLE_CARDS) > 0


FIRST_VIEW = """(() => {
  const flow = document.getElementById('flow');
  const canvas = flow.querySelector('.flow-canvas').getBoundingClientRect();
  const inside = (r) => r.left >= canvas.left && r.right <= canvas.right
    && r.top >= canvas.top && r.bottom <= canvas.bottom;
  const cards = [...flow.querySelectorAll('svg [data-uml-id] .card')];
  const labels = [...flow.querySelectorAll('svg .atlas-edge-label')];
  const first = cards.map((c) => c.getBoundingClientRect())
    .sort((a, b) => a.left + a.top - b.left - b.top)[0];
  const hint = flow.querySelector('.rp-scroll-hint');
  return { zoom: parseInt(flow.querySelector('.flow-zoom-value').textContent, 10),
    cards: cards.length, cardsIn: cards.filter((c) => inside(c.getBoundingClientRect())).length,
    labels: labels.length, labelsIn: labels.filter((l) => inside(l.getBoundingClientRect())).length,
    firstIn: Boolean(first && inside(first)), overflow: flow.dataset.overflow,
    hint: hint && !hint.hidden ? hint.textContent : null };
})()"""


def test_a_double_click_fits_the_opened_level(site: str, page: Browser) -> None:
    page.open(f"{site}/system.html")
    page.evaluate("""(() => {
      const shell = document.querySelector('#flow svg [data-uml-id="PART:shell"]');
      shell.dispatchEvent(new MouseEvent('click', {bubbles: true}));
      shell.dispatchEvent(new MouseEvent('dblclick', {bubbles: true}));
    })()""")
    page.settle()
    assert page.state()["scope"] == "PART:shell"
    view = page.evaluate(FIRST_VIEW)
    assert view["cards"] and view["labels"], view
    assert (view["cardsIn"], view["labelsIn"]) == (view["cards"], view["labels"]), view
    assert view["overflow"] == "", view


LONG_TITLE = "Python extension module pydantic_core._pydantic_core (PyO3 binding, maturin)"
LABEL_OVERLAPS = """(() => {
  const flow = document.getElementById('flow');
  const boxes = [...flow.querySelectorAll('svg [data-uml-id] .card')]
    .map((c) => c.getBoundingClientRect());
  const canvas = flow.querySelector('.flow-canvas').getBoundingClientRect();
  return [...flow.querySelectorAll('svg .atlas-edge-label')].map((label) => {
    const r = label.getBoundingClientRect();
    return { text: label.textContent,
      overlaps: boxes.filter((b) => r.left < b.right && r.right > b.left && r.top < b.bottom
        && r.bottom > b.top).length,
      inside: r.left >= canvas.left && r.right <= canvas.right }; });
})()"""


def test_every_chip_line_stays_inside_its_box(site: str, page: Browser) -> None:
    # Issue 1694: "12 open gaps · 1 unused permission inside" ran past the right edge of its box.
    for query in ("", f"scope={CORE}", "scope=PART%3Ashell"):
        page.open(f"{site}/system.html?{query}")
        chips = page.evaluate(
            "[...document.querySelectorAll('#flow svg [data-uml-id]')].flatMap((g) => {"
            " const card = g.querySelector('.card')?.getBoundingClientRect();"
            " return [...g.querySelectorAll('.atlas-finding-chip, .atlas-deviation-chip')]"
            ".map((c) => { const r = c.getBoundingClientRect();"
            " return { text: c.textContent, inside: r.left >= card.left && r.right <= card.right"
            " && r.bottom <= card.bottom, box: g.dataset.umlId }; }); })"
        )
        assert all(chip["inside"] for chip in chips), [c for c in chips if not c["inside"]]
        assert not any(" · " in chip["text"] for chip in chips), chips


def test_a_layer_of_one_component_draws_no_frame_around_that_component(
    site: str, page: Browser, tmp_path: Path
) -> None:
    # A layer with one component uses its component frame; a layer with several keeps a frame.
    frames = shell_layer_frames(site, page, tmp_path)
    assert frames, page.state()

    def inside(inner: str, outer: str) -> bool:
        (a, b, c, d), (e, f, g, h) = frames[inner]["box"], frames[outer]["box"]
        return e <= a and f <= b and c <= g and d <= h

    layers = shell_layer_components()
    single_layers = [layer for layer, members in layers.items() if len(members) == 1]
    assert single_layers
    for single in single_layers:
        assert f"LAYER:PART:shell:{single}" not in frames
        assert layers[single][0] in frames
    assert len(layers["frame"]) > 1
    assert "LAYER:PART:shell:frame" in frames
    assert inside("SHELL-ENTRY", "LAYER:PART:shell:entry")
    assert inside("SHELL-EXPLORER-MCP", "LAYER:PART:shell:entry")
    assert inside("SHELL-JSON", "LAYER:PART:shell:foundation")
    assert inside("SHELL-GAPS", "LAYER:PART:shell:present")
    nested = [
        (inner, outer)
        for inner in frames
        for outer in frames
        if inner != outer
        and frames[inner]["label"] in single_layers
        and frames[inner]["label"] == frames[outer]["label"]
        and inside(inner, outer)
    ]
    assert not nested, nested
