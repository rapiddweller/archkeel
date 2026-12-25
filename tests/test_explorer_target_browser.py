# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Studio presents a Target, a Discovery and a Verification without inventing source checks."""

import re
from pathlib import Path

import pytest
from studio_dataset import (
    as_artifact,
    as_target,
    flat_snapshot,
    layered_snapshot,
    open_scope,
    open_studio,
    studio,
)

from archkeel.explorer.http import server as core_explorer_http

pytestmark = pytest.mark.usefixtures("studio_assets")

REVISION = "sha256:21c9d1b186e4bbff358e0742da65f83498d5aecf764f60cdb2977fe29a8a010f"
FACETS = "[...document.querySelectorAll('#map-facets option')].map(option => option.value)"


def test_target_shows_its_revision_and_no_source_checks(
    tmp_path: Path, native_schema: str, monkeypatch: pytest.MonkeyPatch
) -> None:
    import sqlite3

    snapshot = layered_snapshot(tmp_path, native_schema, ["Edge", "Core"], 2, part=False)
    with sqlite3.connect(snapshot) as db:
        db.execute("""UPDATE element SET body=json_set(body, '$.is_planned',json('true'),
                    '$.planned',json_array('edge-0:serve')) WHERE id='component:edge-0'""")
    monkeypatch.setattr(core_explorer_http, "query", as_target(REVISION))
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        assert page.evaluate("document.getElementById('artifact-banner').textContent") == (
            "Target · contract revision 21c9d1b1 · not verified"
        )
        assert page.evaluate("document.getElementById('verification').hidden") is True
        assert page.evaluate("document.getElementById('rule-verdicts')") is None
        assert page.evaluate(FACETS) == []
        text = page.evaluate("document.body.innerText")
        assert not re.search(r"\b(?:PASS|FAIL|UNKNOWN)\b|coverage|findings|windows", text, re.I)
        page.wait("document.querySelectorAll('[data-component-id^=\"component:\"]').length === 4")
        assert page.evaluate(
            """fetch('/api/v1/map?parent=system&view=components').then(r => r.json())
                .then(r => r.items.filter(n => n.is_planned).map(n => n.id))"""
        ) == ["component:edge-0"]
        page.evaluate("document.querySelector('[data-component-id=\"component:edge-0\"]').click()")
        assert (
            page.evaluate(
                "document.querySelector('[data-component-id=\"component:edge-0\"]').ariaSelected"
            )
            == "true"
        )
        # Authoring: the Edit and Changes tabs bind to the one Contract Writer.
        assert page.evaluate(
            "['studio-tab-edit', 'studio-tab-changes']"
            ".map(id => document.getElementById(id) !== null)"
        ) == [True, True]
        assert not re.search(r"Explain flow", page.evaluate("document.body.innerText"))
        assert page.evaluate("document.getElementById('story').hidden")


def test_target_mode_and_views_give_the_reason_for_refusal(
    tmp_path: Path, native_schema: str, monkeypatch: pytest.MonkeyPatch
) -> None:
    snapshot = flat_snapshot(tmp_path, native_schema, 2, part=False)
    monkeypatch.setattr(core_explorer_http, "query", as_target(REVISION))
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        explore = "document.getElementById('mode-explore')"
        assert page.evaluate(f"[{explore}.disabled, {explore}.title]") == [
            True,
            "No measured scan is loaded. Start Studio on a project to measure it.",
        ]
        assert page.evaluate("document.getElementById('mode-design').ariaPressed") == "true"
        views = page.evaluate(
            """[...document.querySelectorAll('[aria-label="UML diagrams"] button')].map(b =>
                [b.textContent, b.disabled, b.title, b.ariaPressed])"""
        )
        assert views == [
            ["System", False, "", "true"],
            ["Components", True, "This Target has no component with children.", "false"],
            ["Internal", True, "Select a component with children.", "false"],
            ["Interface", True, "Select a component that declares public names.", "false"],
        ]


def test_target_never_prints_a_zero_for_a_count_that_was_not_measured(
    tmp_path: Path, native_schema: str, monkeypatch: pytest.MonkeyPatch
) -> None:
    snapshot = layered_snapshot(tmp_path, native_schema, ["Edge", "Core"], 2, part=False)
    monkeypatch.setattr(core_explorer_http, "query", as_target(REVISION))
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        page.evaluate("document.querySelector('[data-component-id=\"component:edge-0\"]').click()")
        details = page.evaluate("document.getElementById('selection-details').innerText")
        footer = page.evaluate("document.querySelector('.studio-footer').innerText")
        assert "No verification" in footer
        assert not re.search(r"No call sites|calls have a resolved|indexed files|coverage", details)
        whiteboard = page.evaluate("document.querySelector('.studio-whiteboard').innerText")
        assert "0 calls" not in whiteboard
        assert page.evaluate("!document.querySelector('.studio-whiteboard .ak-wb')")


def test_an_empty_target_says_that_no_component_is_declared(
    tmp_path: Path, native_schema: str, monkeypatch: pytest.MonkeyPatch
) -> None:
    snapshot = flat_snapshot(tmp_path, native_schema, 0, part=False)
    monkeypatch.setattr(core_explorer_http, "query", as_target(REVISION))
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        page.wait(
            "document.querySelector('.studio-canvas-note')?.checkVisibility() && "
            "/no .*components/i.test(document.querySelector('.studio-canvas-note').innerText)"
        )
        assert not page.evaluate("""document.querySelector('[data-component-id^="component:"]')""")
        assert page.evaluate("document.getElementById('artifact-banner').hidden") is False


def test_discovery_offers_no_declared_facet_and_no_verdict_link(
    tmp_path: Path, native_schema: str, monkeypatch: pytest.MonkeyPatch
) -> None:
    snapshot = flat_snapshot(tmp_path, native_schema, 4, verified=False)
    monkeypatch.setattr(core_explorer_http, "query", as_artifact("discovery"))
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        page.wait("!!document.querySelector('.ak-wb[data-artifact=discovery] .react-flow')")
        assert page.evaluate("document.getElementById('artifact-banner').hidden")
        assert page.evaluate("document.getElementById('mode-explore').ariaPressed") == "true"
        design = "document.getElementById('mode-design')"
        assert page.evaluate(f"[{design}.disabled, {design}.title]") == [
            True,
            "Design needs a verified contract. "
            "Explore shows why there is no verdict and what to do.",
        ]
        assert page.evaluate("document.getElementById('studio-tab-contract') === null")
        assert page.evaluate("document.getElementById('verification').hidden") is True
        assert page.evaluate("document.getElementById('rule-verdicts')") is None
        # No relationships were published for this discovery. Do not offer empty filters.
        assert page.evaluate(FACETS) == []
        assert page.evaluate("document.getElementById('map-facets') === null")
        assert page.evaluate("document.getElementById('explore-declared-interfaces') === null")
        page.evaluate("document.querySelector('#inspector-toggle[aria-pressed=false]')?.click()")
        page.wait(
            "document.querySelector('#selection-details').innerText.includes("
            "'Not every collector records limitations')"
        )


def test_search_opens_a_scope_and_details_toggle_changes_visibility(
    tmp_path: Path, native_schema: str
) -> None:
    snapshot = layered_snapshot(tmp_path, native_schema, ["Edge", "Core"], 2)
    with studio(tmp_path, snapshot, width=700) as (page, url):
        open_studio(page, url)
        page.evaluate(
            "document.querySelector('#search').value = 'edge-0'; "
            "document.querySelector('#search-form').requestSubmit()"
        )
        result = "document.querySelector('.studio-search-results li button')"
        page.wait(result + "?.textContent === 'edge-0'")
        page.evaluate(
            """document.querySelector(
                '.studio-search-results button[aria-label="Open edge-0"]').click()"""
        )
        page.wait(
            "document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent === 'edge-0'"
        )
        visible = "document.querySelector('#selection-details').checkVisibility()"
        assert not page.evaluate(visible)
        page.evaluate("document.querySelector('#inspector-toggle').click()")
        page.wait(visible)
        assert (
            page.evaluate(
                "document.querySelector('#inspector-toggle').getAttribute('aria-pressed')"
            )
            == "true"
        )
        page.evaluate("document.querySelector('#inspector-toggle').click()")
        page.wait("!" + visible)
        page.evaluate("document.querySelector('#scope-breadcrumbs button').click()")
        page.wait(
            "document.querySelector('#scope-breadcrumbs [aria-current]')?.textContent === 'System'"
        )


@pytest.mark.parametrize("artifact", [None, "verification"])
def test_a_snapshot_without_an_artifact_is_a_verification(
    tmp_path: Path, native_schema: str, monkeypatch: pytest.MonkeyPatch, artifact: str | None
) -> None:
    snapshot = layered_snapshot(tmp_path, native_schema, ["Edge", "Core"], 2)
    monkeypatch.setattr(core_explorer_http, "query", as_artifact(artifact))
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        page.wait("!!document.querySelector('.ak-wb[data-artifact=verification] .react-flow')")
        assert page.evaluate("document.getElementById('artifact-banner').hidden")
        assert page.evaluate("document.getElementById('verification').hidden") is False
        assert page.evaluate("document.getElementById('rule-verdicts')") is None
        open_scope(page, "part:main", "main")
        assert page.evaluate(FACETS) == ["structure", "declared"]
        assert page.evaluate("document.querySelector('#map-facets select').value") == "declared"


def test_artifact_client_rejects_invalid_replies(tmp_path: Path, native_schema: str) -> None:
    snapshot = layered_snapshot(tmp_path, native_schema, ["Edge", "Core"], 2)
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        result = page.evaluate("""(async () => {
          const { fetchArtifact } = await import('/api/studio-api.js');
          const original = window.fetch;
          const replies = [
            {snapshot: 'legacy', coverage: {total: {}, parts: []}, items: [], next_cursor: null},
            {artifact: {kind: 'verification'}}, {artifact: {kind: 'discovery'}},
            {artifact: {kind: 'target', contract_revision: 'abc'}},
            {}, {snapshot: 'target', coverage: null, items: [], next_cursor: null,
              layers: [], declared_rules: [], declarations: []},
            null, {artifact: null}, {artifact: {kind: 'other'}},
            {artifact: {kind: 'target', contract_revision: 4}},
          ];
          try {
            const results = [];
            for (const reply of replies) {
              window.fetch = async () => ({ok: true, json: async () => reply});
              try { results.push(await fetchArtifact()); }
              catch { results.push('invalid'); }
            }
            return results;
          } finally { window.fetch = original; }
        })()""")
        assert result == [
            {"kind": "verification"},
            {"kind": "verification"},
            {"kind": "discovery"},
            {"kind": "target", "contract_revision": "abc"},
            "invalid",
            "invalid",
            "invalid",
            "invalid",
            "invalid",
            "invalid",
        ]


def test_evidence_client_checks_identity_and_pagination(tmp_path: Path, native_schema: str) -> None:
    snapshot = layered_snapshot(tmp_path, native_schema, ["Edge", "Core"], 2)
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        result = page.evaluate("""(async () => {
          const { fetchEvidence } = await import('/api/studio-api.js');
          const original = window.fetch;
          const edge = {id: 'edge', source: 'a', target: 'b', kind: 'import', resolution: 'local'};
          const valid = {relation: edge, items: [], total: 0, evidence_total: 0,
            evidence_truncated: false, next_cursor: null};
          const replies = [valid, {...valid, relation: {...edge, id: 'other'}},
            {...valid, items: undefined}, {...valid, next_cursor: ''},
            {...valid, total: -1}, {...valid, evidence_total: -1},
            {...valid, relation: {...edge, source: 3}},
            {...valid, total: 1, evidence_total: 1}, {...valid, next_cursor: '30'}];
          try {
            const results = [];
            for (const reply of replies) {
              window.fetch = async () => ({ok: true, json: async () => reply});
              try { results.push(await fetchEvidence('edge', 30)); }
              catch { results.push('invalid'); }
            }
            return results;
          } finally { window.fetch = original; }
        })()""")
        assert result[0]["items"] == []
        assert result[1:] == ["invalid"] * 8


def test_relations_client_checks_request_and_page(tmp_path: Path, native_schema: str) -> None:
    snapshot = layered_snapshot(tmp_path, native_schema, ["Edge", "Core"], 2)
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        result = page.evaluate("""(async () => {
          const { fetchRelations } = await import('/api/studio-api.js');
          const original = window.fetch;
          const edge = {id: 'edge', source: 'a', target: 'b', kind: 'call', resolution: 'resolved'};
          const replies = [
            {items: [], next_cursor: null}, {items: [edge], next_cursor: null},
            {items: [{...edge, source: 'other'}], next_cursor: null},
            {items: [{...edge, kind: 'import'}], next_cursor: null},
            {items: [edge], next_cursor: 'wrong'}, {items: null, next_cursor: null},
          ];
          try {
            const results = [];
            for (const reply of replies) {
              window.fetch = async () => ({ok: true, json: async () => reply});
              try {
                results.push(await fetchRelations({
                  element: 'a', direction: 'out', kind: 'call', limit: 1,
                }));
              }
              catch { results.push('invalid'); }
            }
            return results;
          } finally { window.fetch = original; }
        })()""")
        assert result[0]["items"] == []
        assert result[1]["items"][0]["id"] == "edge"
        assert result[2:] == ["invalid"] * 4
