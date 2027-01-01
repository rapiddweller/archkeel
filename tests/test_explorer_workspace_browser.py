# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check Studio workspace state across requests and view changes."""

import sqlite3
from pathlib import Path
from typing import Any

import pytest
from studio_dataset import READY, _new_studio_store, flat_snapshot, open_story, open_studio, studio

from archkeel.explorer.http import server as core_explorer_http

pytestmark = pytest.mark.usefixtures("studio_assets")

CURRENT = "document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent"


SHELL = "document.querySelector('.studio-shell')"
SHELL_THEME = SHELL + ".getAttribute('data-theme')"
# The shell sets its own background from its palette; a child reads the inherited tokens.
BACKGROUND = "getComputedStyle(document.querySelector('.studio-shell')).backgroundColor"
PANEL = "getComputedStyle(document.querySelector('#architecture-tree')).backgroundColor"


def test_theme_toggle_keeps_the_selection(tmp_path: Path, native_schema: str) -> None:
    snapshot = flat_snapshot(tmp_path, native_schema, 2, part=False)
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        card = "document.querySelector('[data-id=\"component:flat-0\"] .ak-wb-card-button')"
        page.wait(card + " !== null")
        page.select_map_card(card)
        heading = "document.querySelector('#selection-details h2')?.textContent"
        page.wait(f"{heading} === 'flat-0'")
        dark = page.evaluate("matchMedia('(prefers-color-scheme: dark)').matches")
        initial, other = ("dark", "light") if dark else ("light", "dark")
        assert page.evaluate(SHELL_THEME) == initial
        colors = (page.evaluate(BACKGROUND), page.evaluate(PANEL))
        page.wait("document.getElementById('theme').checkVisibility()")
        page.evaluate("document.getElementById('theme').click()")
        assert page.evaluate(SHELL_THEME) == other
        # The palette follows the attribute: the shell and a child both change.
        assert page.evaluate(BACKGROUND) != colors[0]
        assert page.evaluate(PANEL) != colors[1]
        assert page.evaluate(card + ".getAttribute('aria-pressed')") == "true"
        assert page.evaluate(heading) == "flat-0"
        page.evaluate("document.getElementById('theme').click()")
        assert page.evaluate(SHELL_THEME) == initial
        assert (page.evaluate(BACKGROUND), page.evaluate(PANEL)) == colors


def test_the_theme_is_never_written_to_the_document(tmp_path: Path, native_schema: str) -> None:
    snapshot = flat_snapshot(tmp_path, native_schema, 2, part=False)
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        html = "document.documentElement.getAttribute('data-theme')"
        before = page.evaluate(html)
        initial = page.evaluate(SHELL_THEME)
        page.wait("document.getElementById('theme').checkVisibility()")
        page.evaluate("document.getElementById('theme').click()")
        assert page.evaluate(SHELL_THEME) != initial
        assert page.evaluate(html) == before


@pytest.mark.parametrize(("complete", "truncated"), [(False, False), (True, True), (True, False)])
def test_verification_warns_when_coverage_is_incomplete(
    tmp_path: Path, complete: bool, truncated: bool, native_schema: str
) -> None:
    snapshot = flat_snapshot(tmp_path, native_schema, 2, part=False)
    with sqlite3.connect(snapshot) as db:
        db.execute("UPDATE verification_summary SET complete=?,truncated=?", (complete, truncated))
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        assert page.evaluate("document.getElementById('overview').textContent") == (
            "Verification · snapshot snapshot"
        )
        notice = "document.getElementById('architecture-notice')"
        if complete and not truncated:
            assert page.evaluate(f"{notice}.innerText") == ""
            assert page.evaluate(f"{notice}.querySelector('details') === null")
        else:
            assert page.evaluate(f"{notice}.innerText") == "Incomplete snapshot"
            page.evaluate(f"{notice}.querySelector('summary').click()")
            assert page.evaluate(f"{notice}.querySelector('details').open")
            assert page.evaluate(f"{notice}.querySelector('details span').innerText") == (
                "Snapshot coverage incomplete or unknown; connections may be missing."
            )


def test_story_releases_its_controls_on_return_to_architecture(
    tmp_path: Path, native_schema: str, monkeypatch: pytest.MonkeyPatch
) -> None:
    snapshot = flat_snapshot(tmp_path, native_schema, 2, part=False)
    story = {
        "id": "example",
        "title": "Example",
        "steps": [
            {"node": "app.first", "lane": "app", "function": "first", "status": "claim"},
            {"node": "app.second", "lane": "app", "function": "second", "status": "claim"},
        ],
        "chapters": [],
        "coverage": {},
    }
    monkeypatch.setattr(core_explorer_http, "list_stories", lambda *_: [story])
    monkeypatch.setattr(core_explorer_http, "read_story", lambda *_: story)
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        open_story(page)
        page.wait("document.querySelector('.story-library button')?.checkVisibility()")
        assert page.evaluate("!document.querySelector('.studio-main').checkVisibility()")
        page.evaluate("document.querySelector('.story-library button').click()")
        page.wait("document.querySelector('.story-node')?.checkVisibility()")
        assert page.evaluate("document.getElementById('story-controls').checkVisibility()")
        assert page.evaluate("new URLSearchParams(location.search).get('story')") == "example"

        page.evaluate("document.getElementById('mode-explore').click()")
        page.wait(f"{READY} && document.querySelector('.studio-main').checkVisibility()")
        assert page.evaluate("document.querySelector('.story-node') === null")
        assert page.evaluate("!document.getElementById('story-controls').checkVisibility()")
        assert page.evaluate("!new URLSearchParams(location.search).has('story')")
        assert page.evaluate("""document.querySelector('.studio-whiteboard').dispatchEvent(
            new KeyboardEvent('keydown', {key: 'ArrowRight', bubbles: true, cancelable: true})
        )""")
        open_story(page)
        page.wait("document.querySelector('.story-library button')?.checkVisibility()")


def test_late_map_reply_does_not_replace_a_newer_scope(tmp_path: Path, native_schema: str) -> None:
    snapshot = flat_snapshot(tmp_path, native_schema, 2, part=False)
    with sqlite3.connect(snapshot) as db:
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,path,body) VALUES (?,?,'module',?,?,'{}')",
            [
                (f"module:module_{i}", f"module_{i}", f"component:flat-{i}", f"module_{i}.py")
                for i in range(2)
            ],
        )
    with studio(tmp_path, snapshot) as (page, url):
        page.send(
            "Page.addScriptToEvaluateOnNewDocument",
            source="""const originalFetch = window.fetch;
              window.fetch = async (input, ...options) => {
                const url = new URL(input, location.href);
                const response = await originalFetch(input, ...options);
                if (url.pathname === '/api/v1/map' &&
                    url.searchParams.get('parent') === 'component:flat-0') {
                  const decode = response.json.bind(response);
                  response.json = async () => {
                    const body = await decode();
                    await new Promise(resolve => { window.releaseOldMap = resolve; });
                    window.oldMapParent = body.parent;
                    return body;
                  };
                }
                return response;
              };""",
        )
        open_studio(page, url)
        open_scope = """name => [...document.querySelectorAll('[role=treeitem]')]
            .find(button => button.textContent === name)
            .dispatchEvent(new MouseEvent('dblclick', {bubbles: true}))"""
        page.wait("document.querySelectorAll('[role=treeitem]').length === 3")
        page.evaluate(f"({open_scope})('flat-0')")
        page.wait("typeof window.releaseOldMap === 'function'")
        page.evaluate(f"({open_scope})('flat-1')")
        page.wait(f"{CURRENT} === 'flat-1' && {READY}")
        newer = "document.querySelector('[data-id=\"module:module_1\"]')"
        page.wait(newer + " !== null")
        page.evaluate("window.releaseOldMap()")
        page.wait("window.oldMapParent === 'component:flat-0'")
        page.evaluate("new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))")
        assert page.evaluate(CURRENT) == "flat-1"
        assert page.evaluate(f"{READY} && {newer} !== null")
        assert page.evaluate("document.querySelector('[data-id=\"module:module_0\"]') === null")


def test_map_http_failure_shows_retry_and_recovers(tmp_path: Path, native_schema: str) -> None:
    snapshot = flat_snapshot(tmp_path, native_schema, 2, part=False)
    with studio(tmp_path, snapshot) as (page, url):
        page.send(
            "Page.addScriptToEvaluateOnNewDocument",
            source="""const originalFetch = window.fetch;
              let failed = false;
              window.fetch = (input, ...options) => {
                if (!failed && new URL(input, location.href).pathname === '/api/v1/map') {
                  failed = true;
                  return Promise.resolve(new Response('Map unavailable', {status: 503}));
                }
                return originalFetch(input, ...options);
              };""",
        )
        page.send("Page.navigate", url=url)
        notice = "document.getElementById('architecture-notice')"
        retry = notice + ".querySelector('button')"
        page.wait(retry + "?.textContent === 'Retry'")
        assert page.evaluate(notice + ".dataset.scopeState") == "partial"
        assert page.evaluate(notice + ".innerText") == "Map unavailable Retry"
        assert page.evaluate("document.querySelectorAll('.ak-wb-card').length === 0")
        page.evaluate(retry + ".click()")
        page.wait(f"{READY} && document.querySelectorAll('.ak-wb-card').length === 2")
        assert page.evaluate(CURRENT) == "System"
        assert page.evaluate(retry + " === null")


def test_the_architecture_tree_follows_the_keyboard_model(
    tmp_path: Path, native_schema: str
) -> None:
    """Arrow keys move and fold, Home and End jump, Enter opens the scope."""
    snapshot = tmp_path / "snapshot.sqlite"
    with sqlite3.connect(snapshot) as db:
        _new_studio_store(db, native_schema, tmp_path, verified=True)
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,body) VALUES (?,?,'component',?,'{}')",
            [
                (f"component:{name}", name, parent)
                for name, parent in (
                    ("a", "system"),
                    ("b", "component:a"),
                    ("c", "component:a"),
                    ("d", "system"),
                )
            ],
        )
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        item = '[role=treeitem][data-component-id="component:%s"]'
        page.wait(f"document.querySelector('{item % 'a'}') !== null")
        page.evaluate("document.getElementById('tree-toggle').click()")
        page.wait("document.getElementById('architecture-tree').checkVisibility()")
        focused = "document.activeElement.dataset.componentId"
        expanded = f"document.querySelector('{item % 'a'}').ariaExpanded"
        page.evaluate(f"document.querySelector('{item % 'a'}').focus()")
        if page.evaluate(expanded) == "true":
            page.press("ArrowLeft")
        assert page.evaluate(expanded) == "false"
        page.press("ArrowRight")
        assert page.evaluate(expanded) == "true"
        assert page.evaluate(focused) == "component:a"
        # Lazy Explore tree loading fetches component:a's children asynchronously on expand (#3342).
        page.wait(f"document.querySelector('{item % 'b'}') !== null")
        page.press("ArrowRight")
        assert page.evaluate(focused) == "component:b"
        page.press("ArrowDown")
        assert page.evaluate(focused) == "component:c"
        page.press("ArrowUp")
        assert page.evaluate(focused) == "component:b"
        page.press("ArrowLeft")
        assert page.evaluate(focused) == "component:a"
        page.press("End")
        assert page.evaluate(focused) == "component:d"
        page.press("Home")
        assert page.evaluate(focused) == "system"
        page.press("ArrowDown")
        assert page.evaluate(focused) == "component:a"
        page.press("ArrowLeft")
        assert page.evaluate(expanded) == "false"
        page.press("Enter")
        page.wait(f"{READY} && {CURRENT} === 'a'")


PROVENANCE = "document.getElementById('provenance').textContent.replace(/\\s+/g, ' ').trim()"


def _identity(**fields: Any) -> dict[str, Any]:
    """The `identity` of the overview reply, with the names of the Data owner (AD-3418)."""
    return {
        "git_head": None,
        "dirty": None,
        "parts": [],
        "contract_digest": None,
        "contract_revision": None,
    } | fields


def _with_identity(monkeypatch: pytest.MonkeyPatch, identity: dict[str, Any]) -> None:
    real = core_explorer_http.query

    def reply(path: Path, root: Path, operation: str, args: dict[str, Any], **options: Any):
        result = real(path, root, operation, args, **options)
        if operation == "overview":
            result["identity"] = identity
        return result

    monkeypatch.setattr(core_explorer_http, "query", reply)


def _header(tmp_path: Path, native_schema: str) -> str:
    snapshot = flat_snapshot(tmp_path, native_schema, 2, part=False)
    with sqlite3.connect(snapshot) as db:
        db.execute("UPDATE snapshot_meta SET contract_digest=NULL")
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        return str(page.evaluate(PROVENANCE))


def test_the_header_says_when_the_overview_publishes_no_identity(
    tmp_path: Path, native_schema: str
) -> None:
    assert (
        _header(tmp_path, native_schema)
        == "source commit not published · contract digest not published"
    )


def test_the_header_says_when_the_identity_states_nothing(
    tmp_path: Path, native_schema: str, monkeypatch: pytest.MonkeyPatch
) -> None:
    # The parts disagree, or the frame states no value: the Data owner publishes null.
    _with_identity(
        monkeypatch,
        _identity(parts=[{"part": "a", "git_head": None, "dirty": None, "source_digest": None}]),
    )
    assert (
        _header(tmp_path, native_schema)
        == "source commit not published · contract digest not published"
    )


def test_the_header_shows_the_identity_that_the_overview_publishes(
    tmp_path: Path, native_schema: str, monkeypatch: pytest.MonkeyPatch
) -> None:
    head = "0123456789abcdef0123456789abcdef01234567"
    part = {"part": "core", "git_head": head, "dirty": True, "source_digest": "f" * 64}
    _with_identity(
        monkeypatch,
        _identity(git_head=head, dirty=True, parts=[part], contract_digest="sha256:" + "ab12" * 16),
    )
    assert (
        _header(tmp_path, native_schema)
        == "source commit 01234567 (dirty) · contract digest ab12ab12"
    )


def test_a_clean_source_shows_no_dirty_mark(
    tmp_path: Path, native_schema: str, monkeypatch: pytest.MonkeyPatch
) -> None:
    _with_identity(monkeypatch, _identity(git_head="a" * 40, dirty=False))
    assert (
        _header(tmp_path, native_schema) == "source commit aaaaaaaa · contract digest not published"
    )


@pytest.mark.parametrize(
    ("toggle", "panel", "delta"),
    [("tree-toggle", "architecture-tree", 96), ("inspector-toggle", "selection-details", -96)],
)
def test_drawer_resizes_at_its_inside_edge_and_resets(
    tmp_path: Path, native_schema: str, toggle: str, panel: str, delta: int
) -> None:
    snapshot = flat_snapshot(tmp_path, native_schema, 2, part=False)
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        show = f"document.getElementById('{toggle}').click()"
        page.evaluate(show)
        drawer = f"document.getElementById('{panel}')"
        handle = drawer + ".querySelector('[role=separator]')"
        page.wait(handle + "?.checkVisibility()", timeout=5)
        width = drawer + ".offsetWidth"
        initial = page.evaluate(width)
        x, y = page.evaluate(
            f"(() => {{const r = {handle}.getBoundingClientRect(); "
            "return [r.left + r.width / 2, r.top + r.height / 2]})()"
        )
        page.send("Input.dispatchMouseEvent", type="mouseMoved", x=x, y=y)
        page.send(
            "Input.dispatchMouseEvent",
            type="mousePressed",
            x=x,
            y=y,
            button="left",
            buttons=1,
            clickCount=1,
        )
        page.send(
            "Input.dispatchMouseEvent",
            type="mouseMoved",
            x=x + delta,
            y=y,
            button="left",
            buttons=1,
        )
        page.send(
            "Input.dispatchMouseEvent",
            type="mouseReleased",
            x=x + delta,
            y=y,
            button="left",
            clickCount=1,
        )
        page.wait(f"{width} === {initial + abs(delta)}", timeout=5)
        page.evaluate(show)
        page.wait(f"!{drawer}.checkVisibility()", timeout=5)
        page.evaluate(show)
        page.wait(f"{handle}.ariaValueNow === String({initial + abs(delta)})", timeout=5)
        page.evaluate(handle + ".focus()")
        page.press("ArrowRight" if delta > 0 else "ArrowLeft")
        page.wait(f"{width} === {initial + abs(delta) + 24}", timeout=5)
        page.press("Enter")
        page.wait(f"{width} === {initial}", timeout=5)
