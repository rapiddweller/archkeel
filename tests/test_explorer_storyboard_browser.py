# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Exercise checked story playback with the Studio browser assets."""

from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from explorer_support import browser
from studio_dataset import READY

from archkeel.cli import core_explorer_http
from archkeel.explorer_queries import populate, query
from archkeel.explorer_store import SnapshotIdentity, publish_snapshot


def _map_reply(items: list[dict[str, str]]) -> dict[str, object]:
    return {
        "snapshot": "story-fixture",
        "parent": "system",
        "view": "components",
        "coverage": {},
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
    monkeypatch.setattr(
        core_explorer_http,
        "query",
        lambda *args, **options: (
            _map_reply([]) if args[2] == "map" else {"artifact": {"kind": "verification"}}
        ),
    )
    with core_explorer_http._ExplorerServer(tmp_path / "db", tmp_path, None, 0) as server:
        with ThreadPoolExecutor() as pool:
            running = pool.submit(server.serve_forever)
            try:
                with browser(tmp_path / "profile", width=390, height=844) as page:
                    page.send(
                        "Emulation.setEmulatedMedia",
                        features=[{"name": "prefers-reduced-motion", "value": "reduce"}],
                    )
                    page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                    page.wait("document.querySelector('#story:enabled') !== null")
                    page.evaluate("document.getElementById('story').click()")
                    page.wait("document.querySelector('.story-library button') !== null")
                    page.evaluate("document.querySelector('.story-library button').click()")
                    page.wait("document.querySelectorAll('.story-node').length === 2")
                    assert page.evaluate(
                        "[...document.querySelectorAll('.story-lane-headings strong')]"
                        ".map(x=>x.textContent)"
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
                    assert (
                        page.evaluate("document.querySelectorAll('.story-routes path').length") == 0
                    )
                    assert "Writes · static" in page.evaluate(
                        "document.querySelector('.story-external-rail').innerText"
                    )
                    assert (
                        page.evaluate(
                            "document.querySelectorAll('.story-external-routes path').length"
                        )
                        == 1
                    )
                    assert "Writes · static" in page.evaluate(
                        "document.querySelector('.story-external-label').textContent"
                    )
                    assert "SQLite · binding unknown" in page.evaluate(
                        "document.querySelector('.story-system').textContent"
                    )
                    assert page.evaluate(
                        "document.documentElement.scrollWidth === "
                        "document.documentElement.clientWidth"
                    )
                    page.evaluate("document.getElementById('story-play').click()")
                    assert (
                        page.evaluate("document.getElementById('story-play').textContent")
                        == "Pause"
                    )
                    page.evaluate("document.getElementById('story-play').click()")
                    assert (
                        page.evaluate("document.getElementById('story-play').textContent")
                        == "Play story"
                    )
                    page.evaluate("document.getElementById('story-next').click()")
                    page.wait(
                        "document.getElementById('story-position').textContent.includes('2 / 2')"
                    )
                    assert page.evaluate(
                        "document.querySelector('.story-node[aria-current]')"
                        ".getBoundingClientRect().bottom <= document.getElementById('details')"
                        ".getBoundingClientRect().top + 1"
                    )
                    assert page.evaluate("document.querySelectorAll('animateMotion').length") == 0
                    assert (
                        page.evaluate("document.querySelectorAll('.story-routes path').length") == 1
                    )
                    assert (
                        page.evaluate(
                            "getComputedStyle(document.querySelectorAll('.story-node')[1]).visibility"
                        )
                        == "visible"
                    )
                    assert "redis · Claim" in page.evaluate(
                        "document.getElementById('details').innerText"
                    )
                    page.send(
                        "Emulation.setEmulatedMedia",
                        features=[{"name": "prefers-reduced-motion", "value": "no-preference"}],
                    )
                    page.evaluate("document.getElementById('story-play').click()")
                    page.wait(
                        "document.getElementById('story-position').textContent.includes('2 / 2')"
                        " && "
                        "document.getElementById('story-play').textContent === 'Play story'"
                    )
                    assert page.evaluate("document.querySelectorAll('animateMotion').length") == 1
            finally:
                server.shutdown()
                running.result(timeout=5)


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
    with core_explorer_http._ExplorerServer(snapshot, tmp_path, None, 0) as server:
        with ThreadPoolExecutor() as pool:
            running = pool.submit(server.serve_forever)
            try:
                with browser(tmp_path / "profile") as page:
                    page.send(
                        "Page.navigate", url=f"http://127.0.0.1:{server.server_port}/?story=example"
                    )
                    link = "document.querySelector('#details button[title=\"app.py:1\"]')"
                    page.wait(link + " !== null")
                    invalid = (
                        "document.getElementById('notice').textContent === 'Invalid source reply.'"
                    )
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
            finally:
                server.shutdown()
                running.result(timeout=5)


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
    with core_explorer_http._ExplorerServer(tmp_path / "db", tmp_path, None, 0) as server:
        with ThreadPoolExecutor() as pool:
            running = pool.submit(server.serve_forever)
            try:
                with browser(tmp_path / "profile") as page:
                    page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                    page.wait(READY)
                    page.evaluate("document.getElementById('story').click()")
                    page.wait("document.querySelector('#story-startup-error button') !== null")
                    assert "story storage unavailable" in page.evaluate(
                        "document.getElementById('story-startup-error').innerText"
                    )
                    assert page.evaluate(
                        "document.querySelector('.studio-whiteboard').checkVisibility()"
                    )
                    assert (
                        page.evaluate("document.getElementById('map').getAttribute('aria-pressed')")
                        == "true"
                    )
                    page.evaluate("document.querySelector('#story-startup-error button').click()")
                    page.wait("document.querySelector('.story-library button') !== null")
                    assert (
                        page.evaluate(
                            "document.getElementById('story').getAttribute('aria-pressed')"
                        )
                        == "true"
                    )
                    assert page.evaluate("document.getElementById('notice').innerText") == ""
            finally:
                server.shutdown()
                running.result(timeout=5)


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
    monkeypatch.setattr(
        core_explorer_http,
        "query",
        lambda *args, **options: (
            _map_reply([]) if args[2] == "map" else {"artifact": {"kind": "verification"}}
        ),
    )
    with core_explorer_http._ExplorerServer(tmp_path / "db", tmp_path, None, 0) as server:
        with ThreadPoolExecutor() as pool:
            running = pool.submit(server.serve_forever)
            try:
                with browser(tmp_path / "profile") as page:
                    page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                    page.wait(
                        "document.getElementById('map').getAttribute('aria-pressed') === 'true'"
                    )
                    page.evaluate("document.getElementById('story').click()")
                    assert entered.wait(3)
                    page.evaluate("document.getElementById('map').click()")
                    release.set()
                    assert finished.wait(3)
                    page.evaluate("new Promise(resolve => setTimeout(resolve, 100))")
                    assert (
                        page.evaluate("document.getElementById('map').getAttribute('aria-pressed')")
                        == "true"
                    )
                    assert page.evaluate("document.querySelector('.story-library') === null")
            finally:
                release.set()
                server.shutdown()
                running.result(timeout=5)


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
    monkeypatch.setattr(core_explorer_http, "_create_story", draft)
    with core_explorer_http._ExplorerServer(tmp_path / "db", tmp_path, None, 0) as server:
        with ThreadPoolExecutor() as pool:
            running = pool.submit(server.serve_forever)
            try:
                with browser(tmp_path / "profile") as page:
                    page.send("Page.navigate", url=f"http://127.0.0.1:{server.server_port}/")
                    node = "document.querySelector('.react-flow__node[data-id=part]')"
                    page.wait(node + " !== null")
                    page.evaluate("document.getElementById('inspector-toggle').click()")
                    page.evaluate(node + ".click()")
                    page.wait(
                        "document.querySelector('#selection-details h2')?.textContent === 'Part'"
                    )
                    page.evaluate("document.getElementById('story').click()")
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
                    page.wait(
                        "document.querySelector('#details [role=status]').textContent"
                        " === 'captured'"
                    )
                    page.evaluate("document.getElementById('map').click()")
                    page.wait(node + " !== null && " + READY)
                    assert page.evaluate("!" + node + ".classList.contains('selected')")
                    page.evaluate("document.getElementById('story').click()")
                    page.wait("document.querySelector('.story-library button')?.checkVisibility()")
                    assert "Draft a story" in page.evaluate(
                        "document.querySelector('#details summary').textContent"
                    )
                    page.evaluate("document.querySelector('#details summary').click()")
                    page.evaluate("document.querySelector('#details textarea').value = 'unscoped'")
                    page.evaluate("document.querySelector('#details form').requestSubmit()")
                    page.wait(
                        "document.querySelector('#details [role=status]').textContent"
                        " === 'captured'"
                    )
                    assert sent == [("scoped", "part", ""), ("unscoped", "", "")]
            finally:
                server.shutdown()
                running.result(timeout=5)
