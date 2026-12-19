# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Review prompts navigate to evidence without manufacturing a Discovery verdict."""

import json
import sqlite3
from pathlib import Path

import pytest
from core_support import ROOT
from explorer_support import Browser
from studio_dataset import flat_snapshot, open_studio, studio
from test_explorer_storyboard_browser import _empty_project
from test_explorer_verdict import Scan
from test_explorer_verdict import broken as broken

from archkeel.explorer.http import server as core_explorer_http


@pytest.mark.usefixtures("studio_assets")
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


@pytest.mark.usefixtures("studio_assets")
def test_inspect_the_report_story_transitions(tmp_path: Path, monkeypatch) -> None:
    # Order and notes come from the saved report story. Fixed statuses keep the test free of a scan.
    spec = json.loads((ROOT / ".archkeel/stories/report-html.story.json").read_text())
    unknown = {"status": "unknown", "reason": "Definition or call evidence is unavailable."}
    steps = [
        {"node": s["node"], "note": s["note"], "transition": s.get("transition", "call")} | unknown
        for s in spec["steps"]
    ]
    steps[0] |= {"status": "recorded", "reason": "The definition is present in the snapshot."}
    steps[5]["reason"] = "The snapshot does not record this subprocess boundary."
    call = {
        "id": "call:deliver",
        "kind": "call",
        "source": steps[17]["node"],
        "target": steps[18]["node"],
        "resolution": "resolved",
        "expression": "_deliver",
        "evidence": [{"path": "src/archkeel/cli/core_only.py", "line": 40, "role": "call"}],
    }
    resolved = {"status": "resolved", "reason": "The snapshot records a resolved call."}
    steps[18] |= resolved | {"calls": [call]}
    story = {"id": "report-html", "title": "Report", "steps": steps, "chapters": [], "coverage": {}}
    monkeypatch.setattr(core_explorer_http, "read_story", lambda *args: story)
    monkeypatch.setattr(core_explorer_http, "query", _empty_project)
    inspector = "document.querySelector('.transition-inspector')"

    def row(kind: str) -> str:
        return page.evaluate(f"{inspector}.querySelector('[data-evidence={kind}] dd').innerText")

    def at(step: int) -> None:
        page.wait(f"document.querySelector('#story-position').innerText.startsWith('Step {step} ')")

    with studio(tmp_path, tmp_path / "db") as (page, url):
        page.send("Page.navigate", url=url + "?story=report-html")
        page.wait("document.querySelector('.story-node') !== null")
        page.evaluate("document.getElementById('story-transitions').click()")
        rows = "document.querySelectorAll('.transition-step')"
        page.wait(f"{rows}.length === 21")
        page.evaluate(f"{rows}[3].click()")
        page.wait(f"{inspector}?.querySelector('[data-order=repeated]') != null")
        order = page.evaluate(f"{inspector}.innerText")
        assert "steps 4, 15, 17" in order and "continues to 3 different names" in order
        assert all(f"Step {n} ·" in order for n in (5, 16, 18))
        assert "exchange · next of this step" in order
        assert row("checked") == "None" and "Send the scan request" in row("claim")
        assert row("missing") == "Definition or call evidence is unavailable."
        assert row("runtime").startswith("None.")
        buttons = f"[...{inspector}.querySelectorAll('button')]"
        page.evaluate(f"{buttons}.find(b => b.innerText.startsWith('Step 16')).click()")
        at(16)
        assert row("checked") == "None" and "Check the frame protocol" in row("claim")
        assert page.evaluate(f"{inspector}.querySelector('[data-order]')") is None
        page.evaluate(f"{rows}[5].click()")
        at(6)
        assert row("checked") == "None" and "subprocess boundary" in row("missing")
        page.evaluate(f"{rows}[18].click()")
        at(19)
        assert row("checked") == "_deliver · src/archkeel/cli/core_only.py:40"
        assert row("missing") == "None" and row("runtime").startswith("None.")
        page.evaluate(f"{rows}[0].click()")
        at(1)
        assert row("checked").startswith("Not applicable") and row("missing") == "None"


@pytest.mark.usefixtures("studio_assets")
def test_a_repeated_destination_keeps_each_continuation(tmp_path: Path, monkeypatch) -> None:
    # In the saved story, main continues to query at step 2 and again at step 6.
    spec = json.loads((ROOT / ".archkeel/stories/query-studio-over-mcp.story.json").read_text())
    steps = [
        {"node": s["node"], "transition": s.get("transition", "call"), "status": "unknown"}
        for s in spec["steps"]
    ]
    story = {"id": "mcp", "title": "MCP", "steps": steps, "chapters": [], "coverage": {}}
    monkeypatch.setattr(core_explorer_http, "read_story", lambda *args: story)
    monkeypatch.setattr(core_explorer_http, "query", _empty_project)
    inspector = "document.querySelector('.transition-inspector')"
    with studio(tmp_path, tmp_path / "db") as (page, url):
        page.send("Page.navigate", url=url + "?story=mcp")
        page.wait("document.querySelector('.story-node') !== null")
        page.evaluate("document.getElementById('story-transitions').click()")
        rows = "document.querySelectorAll('.transition-step')"
        page.wait(f"{rows}.length === 7")
        page.evaluate(f"{rows}[4].click()")
        page.wait(f"{inspector}?.querySelector('[aria-current=step]') != null")
        links = page.evaluate(f"[...{inspector}.querySelectorAll('li')].map(li => li.innerText)")
        assert [link.split(" ·")[0] for link in links] == ["Step 2", "Step 4", "Step 6"]
        assert "different names" in page.evaluate(f"{inspector}.innerText")
        page.evaluate(f"{inspector}.querySelector('[aria-current=step]').click()")
        page.wait("document.querySelector('#story-position').innerText.startsWith('Step 6 ')")


@pytest.mark.usefixtures("studio_assets")
def test_coupling_opens_the_module_outside_the_current_scope(
    tmp_path: Path, native_schema: str
) -> None:
    snapshot = flat_snapshot(tmp_path, native_schema, 0, part=False, verified=False)
    with sqlite3.connect(snapshot) as db:
        db.execute(
            "INSERT INTO element(id,name,kind,parent,body) "
            "VALUES ('component:io','IO','component','system','{}')"
        )
        db.execute(
            "INSERT INTO element(id,name,kind,parent,path,body) "
            "VALUES ('module:reader','reader','module','component:io','reader.py',?)",
            (
                json.dumps(
                    {"import_targets": {"count": 30, "level": "critical", "lower_bound": False}}
                ),
            ),
        )
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        page.evaluate("document.getElementById('engineering-review').click()")
        page.evaluate("document.querySelector('[data-hotspot-view=coupling]').click()")
        action = "document.querySelector('.hotspot-actions button')"
        page.wait(f"{action}?.innerText.includes('Inspect in Explore')", 6)
        page.evaluate(f"{action}.click()")
        page.wait("document.querySelector('#selection-details')?.innerText.includes('reader')", 6)
        assert not page.evaluate("document.querySelector('.engineering-review').open")


@pytest.mark.usefixtures("studio_assets")
def test_discovery_surface_opens_the_selected_unowned_module(
    tmp_path: Path, native_schema: str
) -> None:
    snapshot = flat_snapshot(tmp_path, native_schema, 0, part=False, verified=False)
    with sqlite3.connect(snapshot) as db:
        db.executemany(
            "INSERT INTO element(id,name,kind,parent,path,body) "
            "VALUES (?,?,'module','system',?,'{}')",
            [(f"module:{name}", name, f"src/{name}/main.py") for name in ("alpha", "beta")],
        )
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        page.evaluate("document.getElementById('engineering-review').click()")
        page.evaluate("document.querySelector('[data-hotspot-view=surface]').click()")
        page.wait("document.querySelector('.hotspot-message .review-surface') !== null", 6)
        assert page.evaluate("document.querySelectorAll('.review-surface option').length") == 2
        page.select_control("select[aria-label='Observed surface']", "module:beta")
        page.evaluate("document.querySelector('.hotspot-message .review-surface button').click()")
        page.wait(
            "document.querySelector('#selection-details [aria-label=\"Observed public surface\"]')"
            " && document.querySelector('#selection-details').innerText.includes('beta')",
            5,
        )


@pytest.mark.usefixtures("studio_assets")
def test_questions_link_to_observed_interfaces_in_discovery(
    tmp_path: Path, native_schema: str
) -> None:
    snapshot = flat_snapshot(tmp_path, native_schema, 2, part=False, verified=False)
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        page.evaluate("document.getElementById('engineering-review').click()")
        page.evaluate("document.querySelector('[data-hotspot-view=surface]').click()")
        page.wait("document.querySelector('.hotspot-list .review-surface') !== null", 6)
        assert page.evaluate("""(() => {
            const label = document.createRange();
            const button = document.querySelector('.hotspot-list .review-surface button');
            label.selectNodeContents(button);
            return label.getClientRects().length === 1;
        })()""")
        page.evaluate("document.querySelector('[data-review-tab=Questions]').click()")
        page.wait("document.querySelector('.review-index button') !== null", 6)
        assert page.evaluate("document.querySelectorAll('.review-index button').length") == 24
        assert "Evidence needed:" in page.evaluate(
            "document.querySelector('.review-focus').innerText"
        )
        assert page.evaluate("document.querySelector('.review-focus [data-verdict]') === null")
        page.select_control("select[aria-label='Primary view']", "Interfaces")
        assert page.evaluate("document.querySelectorAll('.review-index button').length") == 3
        assert (
            page.evaluate("document.querySelector('.review-focus h2').innerText")
            == "Excessive public API"
        )
        page.evaluate("document.querySelector('.review-focus .review-surface button').click()")
        page.wait(
            "document.querySelector('#selection-details "
            '[aria-label="Observed public surface"]\') !== null',
            5,
        )
        assert page.evaluate("!document.querySelector('dialog.engineering-review').open")


@pytest.mark.usefixtures("studio_assets")
def test_observations_page_without_verdicts_and_open_published_source(
    tmp_path: Path, native_schema: str
) -> None:
    snapshot = flat_snapshot(tmp_path, native_schema, 2, part=False, verified=False)
    with studio(tmp_path, snapshot) as (page, url):
        page.send(
            "Page.addScriptToEvaluateOnNewDocument",
            source="""{
              const request = window.fetch;
              window.observationRequests = [];
              window.fetch = (input, ...args) => {
                const {pathname, searchParams} = new URL(input, location.href);
                const snapshot = searchParams.get('snapshot');
                if (pathname === '/api/v1/source' && searchParams.get('reference') === 'source:E') {
                  window.sourceSnapshot = snapshot;
                  return Promise.resolve(Response.json({
                    path: 'example.py', line: 1, start: 1, lines: ['getattr(obj, name)']
                  }));
                }
                if (pathname !== '/api/v1/engineering_review'
                    || searchParams.get('view') !== 'contract') return request(input, ...args);
                const reply = value => Promise.resolve(Response.json(value));
                const base = {snapshot, view: 'contract', untrusted: true,
                  documents_available: true, verification_evidence_present: true,
                  freshness: 'fresh',
                  truncated: false, next_cursor: null, total: 1};
                if (searchParams.get('section') !== 'engineering') return reply({
                  ...base, items: [{kind: 'rule', rule: 'BINDING', status: 'FAIL'}]
                });
                const cursor = searchParams.get('cursor');
                window.observationRequests.push(cursor);
                const inventory = {rule: 'getattr', complete: false};
                if (searchParams.get('rule') === 'unavailable') return reply({
                  ...base, total: 0, items: [],
                  engineering_unavailable: {kind: 'reply_refused', reason: 'Missing input.',
                    gap_ids: []}
                });
                if (cursor === 'next') return reply({
                  ...base, total: 2, items: [{...inventory, kind: 'engineering observation',
                    locations: [{path: 'example.py', line: 1}], source_references: ['source:E']}]
                });
                return reply({
                  ...base, total: 2, truncated: true, next_cursor: 'next',
                  items: [{...inventory, kind: 'engineering coverage'}]
                });
              };
            }""",
        )
        open_studio(page, url)
        page.evaluate("document.getElementById('engineering-review').click()")
        page.evaluate("document.querySelector('[data-review-tab=Contract]').click()")
        review = "document.querySelector('.contract-basis')"
        page.wait(f"{review}?.innerText.includes('Binding rule decision FAIL')")
        page.evaluate("document.querySelector('[data-review-tab=Observations]').click()")
        page.wait(f"{review}?.innerText.includes('Measurement incomplete')")
        assert page.evaluate("window.observationRequests") == [None]
        assert "Showing 1 of 2 published rows" in page.evaluate(f"{review}.innerText")
        assert "FAIL" not in page.evaluate(f"{review}.innerText")
        page.evaluate(f"{review}.querySelector(':scope > button').click()")
        source = f"{review}.querySelector('[aria-label=\"Open source at example.py:1\"]')"
        page.wait(f"{source} !== null")
        page.evaluate(f"{source}.click()")
        page.wait(f"{review}.querySelector('.marked')?.textContent.includes('getattr(obj, name)')")
        assert page.evaluate("window.sourceSnapshot") == snapshot.stem
        assert page.evaluate("window.observationRequests") == [None, "next"]
        page.evaluate(f"""{review}.querySelector('[name=rule]').value = 'unavailable';
            {review}.querySelector('form').requestSubmit();""")
        page.wait(
            f"{review}?.innerText.includes('Engineering measurement unavailable: Missing input.')"
        )
        assert "No published rows for this selection" in page.evaluate(f"{review}.innerText")


@pytest.mark.usefixtures("studio_assets")
def test_first_verification_error_can_be_retried(broken: Scan) -> None:
    with studio(broken.root, broken.snapshot) as (page, url):
        page.send(
            "Page.addScriptToEvaluateOnNewDocument",
            source="""{
              const request = window.fetch;
              window.fetch = (...args) => {
                if (String(args[0]).includes('/verification?') && !window.retried) {
                  window.retried = true;
                  return Promise.resolve(new Response('Check failed', {status: 400}));
                }
                return request(...args);
              };
            }""",
        )
        open_studio(page, url)
        page.evaluate("document.getElementById('engineering-review').click()")
        page.evaluate("document.querySelector('[data-review-tab=Questions]').click()")
        page.wait("document.querySelector('.review-index button') !== null", 6)
        retry = "document.querySelector('.review-focus [role=alert] button')"
        page.wait(f"{retry} !== null", 5)
        page.evaluate(f"{retry}.click()")
        page.wait("document.querySelector('.review-rules') !== null", 5)
        assert page.evaluate(f"{retry} === null")


@pytest.mark.usefixtures("studio_assets")
def test_cycle_question_keeps_the_finding_through_to_the_inspector(broken: Scan) -> None:
    with studio(broken.root, broken.snapshot) as (page, url):
        open_studio(page, url)
        page.evaluate("document.getElementById('engineering-review').click()")
        page.evaluate("document.querySelector('[data-review-tab=Questions]').click()")
        page.wait("document.querySelector('.review-index button') !== null", 6)
        page.evaluate(
            "[...document.querySelectorAll('.review-index button')]"
            ".find(b => b.textContent.startsWith('Q16')).click()"
        )
        rule = "document.querySelector('.review-rules [data-verdict=FAIL]')"
        page.wait(f"{rule} !== null", 8)
        assert "COMPONENT-NO-CYCLES" in page.evaluate(f"{rule}.parentElement.innerText")
        assert "COMPONENT-NO-CYCLES" in _inspect_first_finding(page, ".review-focus")


@pytest.mark.usefixtures("studio_assets")
def test_review_finds_checks_beyond_the_first_verification_page(broken: Scan) -> None:
    with studio(broken.root, broken.snapshot) as (page, url):
        page.send(
            "Page.addScriptToEvaluateOnNewDocument",
            source="""{
              const request = window.fetch;
              window.fetch = (input, ...args) => {
                if (String(input).includes('/verification?')) {
                  const link = new URL(input, location.href);
                  link.searchParams.set('limit', '1');
                  return request(link, ...args);
                }
                return request(input, ...args);
              };
            }""",
        )
        open_studio(page, url)
        page.evaluate("document.getElementById('engineering-review').click()")
        page.evaluate("document.querySelector('[data-review-tab=Questions]').click()")
        page.wait("document.querySelector('.review-index button') !== null", 6)
        page.evaluate(
            "[...document.querySelectorAll('.review-index button')]"
            ".find(b => b.textContent.startsWith('Q16')).click()"
        )
        page.wait(
            "document.querySelector('.review-rules')?.innerText.includes('COMPONENT-NO-CYCLES')",
            8,
        )


@pytest.mark.usefixtures("studio_assets")
def test_hotspot_handoff_preserves_the_snapshot_and_dependency_direction(
    tmp_path: Path, native_schema: str
) -> None:
    from test_explorer_atlas import atlas_snapshot

    snapshot = atlas_snapshot(tmp_path, native_schema)
    with studio(tmp_path, snapshot) as (page, url):
        page.send(
            "Page.addScriptToEvaluateOnNewDocument",
            source="""Object.defineProperty(navigator, 'clipboard', {value: {
              writeText: async text => {window.copied = JSON.parse(text)}
            }})""",
        )
        open_studio(page, url)
        page.evaluate("document.getElementById('engineering-review').click()")
        page.wait("document.querySelector('.review-hotspots') !== null", 5)
        page.evaluate("document.querySelector('[data-hotspot-view=dependencies]').click()")
        page.wait("document.querySelector('.hotspot-actions .review-primary') !== null", 6)
        assert "flat-1 → flat-0" in page.evaluate(
            "document.querySelector('.hotspot-list button').innerText"
        )
        page.evaluate("document.querySelector('.hotspot-heading .mcp-copy button').click()")
        page.wait("!!window.copied", 5)
        assert page.evaluate("window.copied") == {
            "name": "engineering_review",
            "arguments": {"snapshot": snapshot.stem, "view": "dependencies", "limit": 8},
        }
        page.evaluate("document.querySelector('.hotspot-actions .review-primary').click()")
        page.wait(
            "document.querySelector('.inspector-review-endpoints"
            "[data-consumer=flat-1][data-provider=flat-0]') !== null",
            timeout=10,
        )


@pytest.mark.usefixtures("studio_assets")
@pytest.mark.parametrize("failure", ["error", "pending"])
def test_hotspot_selection_uses_the_finding_page_when_verification_is_unavailable(
    broken: Scan, failure: str
) -> None:
    with studio(broken.root, broken.snapshot) as (page, url):
        response = (
            "Promise.resolve(new Response('Check failed', {status: 400}))"
            if failure == "error"
            else "new Promise(() => {})"
        )
        page.send(
            "Page.addScriptToEvaluateOnNewDocument",
            source=f"""{{
              const request = window.fetch;
              window.fetch = (...args) => {{
                if (String(args[0]).includes('/verification?')) {{
                  window.verificationRequested = true;
                  return {response};
                }}
                return request(...args);
              }};
            }}""",
        )
        open_studio(page, url)
        page.wait("!!window.verificationRequested", 5)
        page.evaluate("document.getElementById('engineering-review').click()")
        action = "document.querySelector('.hotspot-actions .review-primary')"
        page.wait(f"{action} !== null", 8)
        page.wait("document.querySelector('.hotspot-scope').innerText.includes('FAIL ')", 5)
        page.evaluate(f"{action}.click()")
        _inspect_first_finding(page, ".review-rule-detail")


def _inspect_first_finding(page: Browser, container: str) -> str:
    group = f"document.querySelector('{container} .verification-grouped-head [aria-expanded]')"
    page.wait(f"{group} !== null", 8)
    page.evaluate(f"{group}.click()")
    detail = f"document.querySelector('{container} .verification-canonical-item button')"
    page.wait(f"{detail} !== null", 8)
    identity = page.evaluate(f"{detail}.querySelector('code').textContent")
    page.evaluate(f"{detail}.click()")
    focus = """document.querySelector('[aria-label="Selected finding"]')"""
    page.wait(f"{focus} !== null", 8)
    shown = page.evaluate(f"{focus}.innerText")
    assert isinstance(shown, str) and identity and identity in shown
    return shown
