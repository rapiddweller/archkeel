# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Exercise checked story playback with the Studio browser assets."""

from pathlib import Path

import pytest
from studio_dataset import READY, open_story, studio

from archkeel.cli import core_explorer_http
from archkeel.explorer.snapshot.store import SnapshotIdentity, publish_snapshot
from archkeel.explorer_queries import populate, query

pytestmark = pytest.mark.usefixtures("studio_assets")


def _map_reply(items: list[dict[str, str]]) -> dict[str, object]:
    return {
        "snapshot": "story-fixture",
        "parent": "system",
        "view": "components",
        "coverage": None,
        "module_overview": False,
        "module_total": None,
        "items": items,
        "groups": [],
        "scope_chain": [],
        "stubs": [],
        "edges": [],
        "scope_counts": {
            "internal": {"drawn": 0, "underlying": 0, "not_drawn": 0},
            "boundary": {"drawn": 0, "underlying": 0, "not_drawn": 0},
            "external": {"drawn": 0, "underlying": 0, "not_drawn": 0},
            "untargeted": {"drawn": 0, "underlying": 0, "not_drawn": 0},
        },
        "total": len(items),
        "next_cursor": None,
        "group_total": 0,
        "stub_total": 0,
        "edge_total": 0,
        "scope_complete": True,
    }


def _empty_project(path, root, operation, args, **options):
    return _map_reply([]) if operation == "map" else {"artifact": {"kind": "verification"}}


def test_story_lanes_evidence_play_and_reduced_motion(tmp_path: Path, monkeypatch) -> None:
    steps = [
        {
            "node": "app.first",
            "lane": "archkeel.cli.core_output",
            "function": "first",
            "defined_at": {"path": "src/archkeel/cli/core_delivery.py", "line": 116},
            "note": "Start the flow.",
            "status": "proven",
            "external": [
                {
                    "system": "relational_database",
                    "label": "SQLite",
                    "status": "observed_call",
                    "binding": "unknown",
                    "direction": "writes",
                    "direction_evidence": [{"path": "app.py", "line": 1}],
                    "reason": "Static call only.",
                    "evidence": [{"path": "app.py", "line": 1}],
                }
            ],
        },
        {
            "node": "store.save",
            "lane": "store",
            "function": "save",
            "note": "Save the result.",
            "status": "unknown",
            "transition": "process_request",
            "external": [{"system": "redis", "status": "claim", "evidence": []}],
        },
    ]
    story = {"id": "example", "title": "Example", "steps": steps, "chapters": [], "coverage": {}}
    monkeypatch.setattr(
        core_explorer_http, "list_stories", lambda *args: [{"id": "example", "title": "Example"}]
    )
    monkeypatch.setattr(core_explorer_http, "read_story", lambda *args: story)
    monkeypatch.setattr(core_explorer_http, "query", _empty_project)
    with studio(tmp_path, tmp_path / "db", width=390, height=844) as (page, url):
        page.send(
            "Emulation.setEmulatedMedia",
            features=[{"name": "prefers-reduced-motion", "value": "reduce"}],
        )
        page.send("Page.navigate", url=url)
        page.wait("document.querySelector('#story:enabled') !== null")
        open_story(page)
        page.wait("document.querySelector('.story-library button') !== null")
        page.evaluate("document.querySelector('.story-library button').click()")
        page.wait("document.querySelectorAll('.story-node').length === 2")
        assert page.evaluate(
            "[...document.querySelectorAll('.story-lane-headings strong')].map(x=>x.textContent)"
        ) == ["archkeel.cli.core_output", "store"]
        assert page.evaluate(
            """(() => {
              const chunks = (node) => [...node.childNodes]
                .filter(part => part.nodeType === Node.TEXT_NODE);
              const lane = document.querySelector('.story-lane-headings strong.active');
              const file = document.querySelector('.story-step-title');
              const laneParts = chunks(lane);
              const fileParts = chunks(file);
              const fits = (part) => {
                const range = new Range();
                range.selectNodeContents(part);
                return range.getClientRects().length === 1;
              };
              return laneParts.map(part => part.data).join('|') ===
                  'archkeel.|cli.|core_output' &&
                fileParts.map(part => part.data).join('|') ===
                  'core_delivery.|py:116' &&
                [laneParts.at(-1), fileParts.at(-1)].every(fits);
            })()"""
        )
        assert page.evaluate(
            "[...document.querySelectorAll('.story-node strong')].map(x=>x.textContent)"
        ) == ["first", "save"]
        assert page.evaluate("document.querySelectorAll('.story-system').length") == 1
        assert (
            page.evaluate(
                "getComputedStyle(document.querySelectorAll('.story-node')[1]).visibility"
            )
            == "hidden"
        )
        assert page.evaluate("document.querySelectorAll('.story-routes path').length") == 0
        assert "Writes · static" in page.evaluate(
            "document.querySelector('.story-external-rail').innerText"
        )
        assert page.evaluate("document.querySelectorAll('.story-external-routes path').length") == 1
        assert "Writes · static" in page.evaluate(
            "document.querySelector('.story-external-label').textContent"
        )
        assert "SQLite · binding unknown" in page.evaluate(
            "document.querySelector('.story-system').textContent"
        )
        assert page.evaluate(
            "document.documentElement.scrollWidth === document.documentElement.clientWidth"
        )
        page.evaluate("document.getElementById('story-play').click()")
        assert page.evaluate("document.getElementById('story-play').textContent") == "Pause"
        page.evaluate("document.getElementById('story-play').click()")
        assert page.evaluate("document.getElementById('story-play').textContent") == "Play story"
        page.evaluate("document.getElementById('story-next').click()")
        page.wait("document.getElementById('story-position').textContent.includes('2 / 2')")
        assert page.evaluate(
            "document.querySelector('.story-node[aria-current]')"
            ".getBoundingClientRect().bottom <= document.getElementById('details')"
            ".getBoundingClientRect().top + 1"
        )
        assert page.evaluate("document.querySelector('.story-flight') === null")
        assert page.evaluate("document.querySelectorAll('.story-routes path').length") == 1
        assert (
            page.evaluate(
                "getComputedStyle(document.querySelectorAll('.story-node')[1]).visibility"
            )
            == "visible"
        )
        assert "Redis · Claim" in page.evaluate("document.getElementById('details').innerText")
        page.send(
            "Emulation.setEmulatedMedia",
            features=[{"name": "prefers-reduced-motion", "value": "no-preference"}],
        )
        page.evaluate("document.getElementById('story-play').click()")
        page.wait("document.querySelector('.story-flight') !== null")
        assert "1 / 2" in page.evaluate("document.getElementById('story-position').innerText")
        assert (
            page.evaluate(
                "getComputedStyle(document.querySelectorAll('.story-node')[1]).visibility"
            )
            == "hidden"
        )
        assert not page.evaluate(
            "document.querySelector('[data-system=redis]').checkVisibility({visibilityProperty:true})"
        )
        tip = "document.querySelector('.story-flight polygon').getAttribute('transform')"
        mask = "document.querySelector('.story-flight mask path')"
        page.wait(f"Number({mask}.getAttribute('stroke-dashoffset')) < 0.95")
        assert page.evaluate(f"Number({mask}.getAttribute('stroke-dashoffset')) > 0")
        start = page.evaluate(tip)
        page.wait(f"{tip} !== {start!r}")
        page.evaluate("document.getElementById('story-play').click()")
        page.wait("document.querySelector('#story-play').innerText === 'Resume'")
        paused = page.evaluate(tip)
        assert page.evaluate(
            "new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame("
            f"() => resolve({tip} === {paused!r}))))"
        )
        page.evaluate("document.getElementById('story-play').click()")
        page.wait("document.getElementById('story-position').textContent.includes('2 / 2')")
        assert page.evaluate("document.querySelector('.story-flight') === null")
        assert page.evaluate("document.querySelector('#story-play').innerText") == "Play story"
        assert page.evaluate(
            "document.querySelector('[data-system=redis]').checkVisibility({visibilityProperty:true})"
        )
        page.evaluate("document.getElementById('story-back').click()")
        page.evaluate("document.getElementById('story-next').click()")
        page.wait("document.querySelector('.story-flight') !== null")
        page.evaluate("document.getElementById('story-back').click()")
        page.wait("document.querySelector('.story-flight') === null")
        assert page.evaluate("document.querySelector('.story-routes path') === null")
        assert "1 / 2" in page.evaluate("document.getElementById('story-position').innerText")


def test_story_presentation_tracks_checked_evidence(tmp_path: Path, monkeypatch) -> None:
    call = {
        "id": "call:main",
        "kind": "call",
        "source": "app.run",
        "target": "core.main",
        "resolution": "resolved",
        "evidence": [{"path": "src/app.py", "line": 13}],
    }
    resolved = {"node": "core.main", "status": "resolved", "calls": [call]}
    steps = [
        {
            "node": "app.run",
            "status": "recorded",
            "title": "Start",
            "function": "run",
            "defined_at": {"path": "src/app.py", "line": 12},
        },
        resolved | {"transition": "process_request"},
        resolved,
        {"node": "core.save", "status": "proven", "calls": []},
        {"node": "core.end", "status": "claim"},
    ]
    story = {"id": "demo", "title": "Demo", "chapters": [], "coverage": {}, "steps": steps}
    monkeypatch.setattr(core_explorer_http, "read_story", lambda *args: story)
    monkeypatch.setattr(core_explorer_http, "query", _empty_project)
    with studio(tmp_path, tmp_path / "db") as (page, url):
        reduced = {"name": "prefers-reduced-motion", "value": "reduce"}
        page.send("Emulation.setEmulatedMedia", features=[reduced])
        page.send("Page.navigate", url=url + "?story=demo")
        page.wait("document.querySelector('.story-node') !== null")
        toggle = "document.querySelector('#story-present')"
        card = "document.querySelector('.story-caption').innerText"
        page.evaluate(toggle + ".focus()")
        page.press(" ")
        first = page.evaluate(card)
        assert all(text in first for text in ("Start", "run", "src/app.py:12", "Recorded"))
        assert page.evaluate("document.querySelector('#viewport').clientHeight > 300")
        assert not page.evaluate("document.querySelector('#details').checkVisibility()")
        page.press(" ")
        page.wait("document.querySelector('#story-play').innerText === 'Pause'")
        page.press(" ")
        assert page.evaluate("document.querySelector('#story-play').innerText") == "Play story"
        page.press("ArrowRight")
        assert "Boundary" in page.evaluate(card) and "Unknown" in page.evaluate(card)
        assert "No indexed source location" in page.evaluate(card)
        page.evaluate("document.querySelector('#story-next').focus()")
        page.press(" ")
        assert "Resolved" in page.evaluate(card)
        page.press("ArrowRight")
        assert "Unknown" in page.evaluate(card)
        page.press("ArrowRight")
        assert "Claim" in page.evaluate(card)
        page.press("ArrowLeft")
        page.press("Escape")
        assert page.evaluate(toggle + ".innerText") == "Present"
        assert page.evaluate("document.querySelector('#details').checkVisibility()")
        assert page.evaluate("document.querySelector('#story-position').innerText") == "Step 4 / 5"
        badge = page.evaluate("document.querySelector('#details .story-proof').innerText")
        assert badge == "? Unknown"


def test_source_reply_must_match_the_expected_shape(tmp_path: Path, monkeypatch) -> None:
    source = "#" + "x" * 4095
    (tmp_path / "app.py").write_text(source + "!\ndef first():\n")
    topology = {
        "version": 1,
        "components": [],
        "modules": [{"name": "app", "component": None, "path": "app.py"}],
        "edges": [],
    }
    snapshot = tmp_path / "snapshot.sqlite"
    publish_snapshot(
        snapshot,
        SnapshotIdentity("rev", "contract", "tree"),
        lambda db: populate(db, topology, tmp_path),
        "UNKNOWN",
    )
    reference = query(snapshot, tmp_path, "children", {})["items"][0]["source"]
    story = {
        "snapshot": snapshot.stem,
        "id": "example",
        "title": "Example",
        "chapters": [],
        "coverage": {},
        "steps": [
            {
                "node": "app.first",
                "status": "proven",
                "defined_at": {"path": "app.py", "line": 1, "reference": reference},
            }
        ],
    }
    reply_fields = iter(
        [
            {"lines": [42]},
            {"truncated_lines": [3]},
            {"truncated_lines": None},
            {"start": 2},
            {"lines": ["x"] * 33},
            {"truncated_lines": [1, 1]},
            None,
        ]
    )

    def source_reply(path, root, operation, arguments):
        if operation == "overview":
            return query(path, root, operation, arguments)
        assert operation == "source"
        assert arguments["reference"] == reference
        reply = query(path, root, operation, arguments)
        fields = next(reply_fields, {})
        if fields is None:
            del reply["truncated_lines"]
            return reply
        return reply | fields

    monkeypatch.setattr(core_explorer_http, "read_story", lambda *args: story)
    monkeypatch.setattr(core_explorer_http, "query", source_reply)
    with studio(tmp_path, snapshot) as (page, url):
        page.send("Page.navigate", url=url + "?story=example")
        link = "document.querySelector('#details button[title=\"app.py:1\"]')"
        page.wait(link + " !== null")
        invalid = "document.getElementById('notice').textContent === 'Invalid source reply.'"
        for _ in range(6):
            page.evaluate("document.getElementById('notice').replaceChildren()")
            page.evaluate(link + ".click()")
            page.wait(invalid)
            assert page.evaluate("document.querySelector('.story-board') !== null")
        page.evaluate(link + ".click()")
        page.wait(
            "document.querySelector('.source .unknown')?.textContent"
            " === 'Source truncation is unknown.'"
        )
        assert (
            page.evaluate("document.querySelector('.source .marked').textContent")
            == "   1  " + source
        )
        back = (
            "[...document.querySelectorAll('#details button')]"
            ".find(button => button.textContent === 'Back to Story').click()"
        )
        page.evaluate(back)
        page.wait(link + " !== null")
        page.evaluate(link + ".click()")
        page.wait("document.querySelector('.source .marked') !== null")
        assert (
            page.evaluate("document.querySelector('.source .marked').textContent")
            == "   1  [Line truncated]  " + source
        )
        assert page.evaluate("""(() => {
          const pre = document.querySelector('.source pre');
          const marker = pre.querySelector('.marked span');
          return marker.getBoundingClientRect().right
            <= pre.getBoundingClientRect().right;
        })()""")
        assert (
            page.evaluate("document.querySelector('.source .marked + div').textContent")
            == "   2  def first():"
        )
        page.evaluate(back)
        page.wait("document.querySelector('.story-board') !== null")


def test_failed_switch_keeps_previous_view_and_retry_succeeds(tmp_path: Path, monkeypatch) -> None:
    attempts = []

    def stories(*args):
        attempts.append(1)
        if len(attempts) == 1:
            raise ValueError("story storage unavailable")
        return [{"id": "example", "title": "Example"}]

    def query(path, root, operation, args, **options):
        if operation == "overview":
            return {"artifact": {"kind": "verification"}}
        return _map_reply([{"id": "part", "name": "Part", "kind": "component", "parent": "system"}])

    monkeypatch.setattr(core_explorer_http, "list_stories", stories)
    monkeypatch.setattr(core_explorer_http, "query", query)
    with studio(tmp_path, tmp_path / "db") as (page, url):
        page.send("Page.navigate", url=url)
        page.wait(READY)
        open_story(page)
        page.wait("document.querySelector('#story-startup-error button') !== null")
        assert "story storage unavailable" in page.evaluate(
            "document.getElementById('story-startup-error').innerText"
        )
        assert page.evaluate("document.querySelector('.studio-whiteboard').checkVisibility()")
        assert page.evaluate("document.getElementById('mode-explore').ariaPressed") == "true"
        page.evaluate("document.querySelector('#story-startup-error button').click()")
        page.wait("document.querySelector('.story-library button') !== null")
        assert (
            page.evaluate("document.getElementById('story').getAttribute('aria-pressed')") == "true"
        )
        assert page.evaluate("document.getElementById('notice').innerText") == ""


def test_late_story_response_does_not_replace_newer_architecture(
    tmp_path: Path, monkeypatch
) -> None:
    from threading import Event

    entered, release, finished = Event(), Event(), Event()

    def stories(*args):
        entered.set()
        release.wait(5)
        finished.set()
        return [{"id": "example", "title": "Example"}]

    monkeypatch.setattr(core_explorer_http, "list_stories", stories)
    monkeypatch.setattr(core_explorer_http, "query", _empty_project)
    with studio(tmp_path, tmp_path / "db") as (page, url):
        try:
            page.send("Page.navigate", url=url)
            page.wait("document.getElementById('mode-explore').ariaPressed === 'true'")
            open_story(page)
            assert entered.wait(3)
            page.evaluate("document.getElementById('mode-explore').click()")
            release.set()
            assert finished.wait(3)
            page.evaluate("new Promise(resolve => setTimeout(resolve, 100))")
            assert page.evaluate("document.getElementById('mode-explore').ariaPressed") == "true"
            assert page.evaluate("document.querySelector('.story-library') === null")
        finally:
            release.set()


def test_story_draft_uses_current_architecture_selection(tmp_path: Path, monkeypatch) -> None:
    sent = []
    story = {
        "id": "example",
        "title": "Example",
        "chapters": [],
        "coverage": {},
        "steps": [{"node": "app.first", "lane": "app", "function": "first", "status": "claim"}],
    }

    def query(path, root, operation, args, **options):
        if operation == "overview":
            return {"artifact": {"kind": "verification"}}
        return _map_reply(
            [{"id": "part", "name": "Part", "kind": "component", "parent": "system"}]
            if operation == "map"
            else []
        )

    def draft(root, snapshot, prompt, element, story_id, *, confirm):
        sent.append((prompt, element, story_id))
        raise ValueError("captured")

    monkeypatch.setattr(core_explorer_http, "query", query)
    monkeypatch.setattr(
        core_explorer_http, "list_stories", lambda *args: [{"id": "example", "title": "Example"}]
    )
    monkeypatch.setattr(core_explorer_http, "read_story", lambda *args: story)
    monkeypatch.setattr(core_explorer_http, "create_story", draft)
    with studio(tmp_path, tmp_path / "db") as (page, url):
        page.send("Page.navigate", url=url)
        node = "document.querySelector('.react-flow__node[data-id=part]')"
        page.wait(node + " !== null")
        page.select_map_card(node)
        page.wait("document.querySelector('#selection-details h2')?.textContent === 'Part'")
        open_story(page)
        page.wait("document.querySelector('.story-library button') !== null")
        page.evaluate("document.querySelector('.story-library button').click()")
        page.wait("document.querySelector('.story-node') !== null")
        page.evaluate("document.querySelector('#breadcrumbs button').click()")
        page.wait("document.querySelector('.story-library button') !== null")
        assert "Explain flow" in page.evaluate(
            "document.querySelector('#details summary').textContent"
        )
        page.evaluate("document.querySelector('#details summary').click()")
        page.evaluate("document.querySelector('#details textarea').value = 'scoped'")
        page.evaluate("document.querySelector('#details form').requestSubmit()")
        page.wait("document.querySelector('#details [role=status]').textContent === 'captured'")
        page.evaluate("document.getElementById('mode-explore').click()")
        page.wait(node + " !== null && " + READY)
        assert page.evaluate("!" + node + ".classList.contains('selected')")
        open_story(page)
        page.wait("document.querySelector('.story-library button')?.checkVisibility()")
        assert "Draft a story" in page.evaluate(
            "document.querySelector('#details summary').textContent"
        )
        page.evaluate("document.querySelector('#details summary').click()")
        page.evaluate("document.querySelector('#details textarea').value = 'unscoped'")
        page.evaluate("document.querySelector('#details form').requestSubmit()")
        page.wait("document.querySelector('#details [role=status]').textContent === 'captured'")
        assert sent == [("scoped", "part", ""), ("unscoped", "", "")]


def test_review_story_transitions(tmp_path: Path, monkeypatch) -> None:
    steps = [
        {"node": "api.read", "function": "read", "status": "recorded"},
        {"node": "io.read", "function": "read", "status": "resolved", "calls": []},
        {"node": "api.read", "transition": "return", "status": "unknown"},
        {"node": "api.on_error", "note": "If empty, use fallback", "status": "claim"},
    ]
    story = {"id": "review", "title": "Review", "steps": steps, "chapters": [], "coverage": {}}
    monkeypatch.setattr(core_explorer_http, "read_story", lambda *args: story)
    monkeypatch.setattr(core_explorer_http, "query", _empty_project)
    with studio(tmp_path, tmp_path / "db") as (page, url):
        page.send("Page.navigate", url=url + "?story=review")
        page.wait("document.querySelector('.story-node') !== null")
        page.evaluate("document.getElementById('story-transitions').click()")
        rows = "document.querySelectorAll('.transition-step')"
        page.wait(f"{rows}.length === 4")
        assert "Unknown" in page.evaluate(f"{rows}[1].innerText")
        assert "Claim" in page.evaluate(f"{rows}[3].innerText")
        page.evaluate("document.getElementById('story-repeats').click()")
        page.wait(f"{rows}.length === 2")
        assert "return" in page.evaluate(f"{rows}[1].innerText")
        page.evaluate(f"{rows}[1].click()")
        page.wait("document.querySelector('#story-position').innerText.includes('Step 3')")
        assert "api.read" in page.evaluate("document.querySelector('#details').innerText")
        page.evaluate("document.getElementById('story-repeats').click()")
        page.evaluate(
            """(() => {
                const input = document.getElementById('transition-search');
                Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')
                    .set.call(input, 'fallback');
                input.dispatchEvent(new Event('input', {bubbles: true}));
            })()"""
        )
        page.wait(f"{rows}.length === 1")
        page.evaluate(f"{rows}[0].click()")
        page.wait("document.querySelector('#details').innerText.includes('If empty')")
        page.evaluate("document.getElementById('story-overview').click()")
        page.wait("document.querySelector('.story-board.overview') !== null")
        assert page.evaluate(f"{rows}.length") == 0
