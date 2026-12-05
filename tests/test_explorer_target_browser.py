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
    open_scope,
    open_studio,
    publish,
    studio,
    topology,
)

from archkeel.cli import core_explorer_http

REVISION = "sha256:21c9d1b186e4bbff358e0742da65f83498d5aecf764f60cdb2977fe29a8a010f"
FACETS = (
    "[...document.querySelectorAll('#map-facets button')]"
    ".map(b => [b.dataset.facet, b.disabled, b.title])"
)


def test_target_shows_its_revision_and_no_source_checks(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    data = topology(["Edge", "Core"], 2, part=False, planned=False)
    data["components"][0].update(is_planned=True, planned=["edge-0:serve"])
    snapshot = publish(tmp_path, data)
    monkeypatch.setattr(core_explorer_http, "query", as_target(REVISION))
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        assert page.evaluate("document.getElementById('artifact-banner').textContent") == (
            "Target architecture - contract revision 21c9d1b1 - no source verification"
        )
        assert page.evaluate(
            "['native-report', 'rule-verdicts'].map(id => document.getElementById(id).hidden)"
        ) == [True, True]
        facets = {name: (disabled, title) for name, disabled, title in page.evaluate(FACETS)}
        for name in ("imports", "calls", "diff"):
            assert facets[name][0] and facets[name][1].startswith("Not offered"), name
        assert not facets["declared"][0] and not facets["structure"][0]
        text = page.evaluate("document.body.innerText")
        assert not re.search(r"\b(?:PASS|FAIL|UNKNOWN)\b|coverage|findings|windows", text, re.I)
        page.wait("document.querySelectorAll('.flow-component').length === 4")
        assert page.evaluate(
            "[...document.querySelectorAll('.flow-component.planned .uml-name')]"
            ".map(n => n.textContent)"
        ) == ["edge-0"]
        assert page.evaluate(
            "[...document.querySelectorAll('.flow-component.planned .uml-stereotype')]"
            ".every(n => n.textContent.endsWith('planned'))"
        )
        assert page.evaluate(
            "!document.querySelector('.flow-component .uml-stereotype')"
            ".textContent.includes('unknown')"
        )
        page.evaluate("document.querySelector('.flow-component.planned').click()")
        page.evaluate("document.getElementById('inspector-toggle').click()")
        page.wait("document.getElementById('details').innerText.includes('Planned public surface')")
        assert not re.search(r"Explain flow", page.evaluate("document.body.innerText"))
        assert page.evaluate("document.getElementById('story').hidden")


def test_target_never_prints_a_zero_for_a_count_that_was_not_measured(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    snapshot = publish(tmp_path, topology(["Edge", "Core"], 2, part=False))
    monkeypatch.setattr(core_explorer_http, "query", as_target(REVISION))
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        page.wait("document.querySelectorAll('.flow-component').length === 4")
        page.evaluate(
            "document.querySelector('.react-flow__node[data-id=\"component:edge-0\"]').click()"
        )
        page.wait("document.querySelector('#details h2')?.textContent === 'edge-0'")
        page.wait("!!document.querySelector('#details .meta[title^=\"not measured\"]')")
        details = page.evaluate("document.getElementById('details').innerText")
        assert "Calls: —" in details
        assert not re.search(r"No call sites|calls have a resolved|indexed files|coverage", details)
        assert page.evaluate("document.querySelector('.map-call-count')") is None


def test_an_empty_target_says_that_no_component_is_declared(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    empty = topology([], 0, part=False)
    empty["components"] = []
    snapshot = publish(tmp_path, empty)
    monkeypatch.setattr(core_explorer_http, "query", as_target(REVISION))
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        assert page.evaluate("document.querySelector('.map-empty').textContent") == (
            "No components declared yet"
        )
        assert page.evaluate("document.getElementById('artifact-banner').hidden") is False


def test_discovery_offers_no_declared_facet_and_no_verdict_link(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    snapshot = publish(tmp_path, topology([], 4, requires=False), verified=False)
    monkeypatch.setattr(core_explorer_http, "query", as_artifact("discovery"))
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        assert page.evaluate("document.getElementById('artifact-banner').hidden")
        assert page.evaluate(
            "['native-report', 'rule-verdicts'].map(id => document.getElementById(id).hidden)"
        ) == [True, True]
        facets = {name: disabled for name, disabled, _ in page.evaluate(FACETS)}
        assert facets["declared"] and facets["interfaces"] and facets["diff"]
        assert not facets["imports"] and not facets["calls"]


@pytest.mark.parametrize("artifact", [None, "verification"])
def test_a_snapshot_without_an_artifact_is_a_verification(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, artifact: str | None
) -> None:
    snapshot = publish(tmp_path, topology(["Edge", "Core"], 2))
    monkeypatch.setattr(core_explorer_http, "query", as_artifact(artifact))
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        assert page.evaluate("document.getElementById('artifact-banner').hidden")
        assert page.evaluate("document.getElementById('rule-verdicts').hidden") is False
        open_scope(page, "part:main", "main")
        facets = {name: disabled for name, disabled, _ in page.evaluate(FACETS)}
        assert not facets["declared"] and not facets["diff"]


def test_artifact_client_rejects_invalid_replies(tmp_path: Path) -> None:
    snapshot = publish(tmp_path, topology(["Edge", "Core"], 2))
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        result = page.evaluate("""(async () => {
          const { fetchArtifact } = await import('/studio-api.js');
          const original = window.fetch;
          const replies = [
            {}, {artifact: {kind: 'verification'}}, {artifact: {kind: 'discovery'}},
            {artifact: {kind: 'target', contract_revision: 'abc'}},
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
            "invalid", "invalid", "invalid", "invalid",
    ]


def test_evidence_client_checks_identity_and_pagination(tmp_path: Path) -> None:
    snapshot = publish(tmp_path, topology(["Edge", "Core"], 2))
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        result = page.evaluate("""(async () => {
          const { fetchEvidence } = await import('/studio-api.js');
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


def test_relations_client_checks_request_and_page(tmp_path: Path) -> None:
    snapshot = publish(tmp_path, topology(["Edge", "Core"], 2))
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        result = page.evaluate("""(async () => {
          const { fetchRelations } = await import('/studio-api.js');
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
              try { results.push(await fetchRelations({element: 'a', direction: 'out', kind: 'call', limit: 1})); }
              catch { results.push('invalid'); }
            }
            return results;
          } finally { window.fetch = original; }
        })()""")
        assert result[0]["items"] == []
        assert result[1]["items"][0]["id"] == "edge"
        assert result[2:] == ["invalid"] * 4


def test_rules_and_aggregate_clients_reject_invalid_pages(tmp_path: Path) -> None:
    snapshot = publish(tmp_path, topology(["Edge", "Core"], 2))
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        result = page.evaluate("""(async () => {
          const { fetchRules, fetchAggregateRelations } = await import('/studio-api.js');
          const original = window.fetch;
          const rules = {items: [], next_cursor: null, freshness: 'stale',
            verdict: {label: 'UNKNOWN'}};
          const aggregate = {items: [], next_cursor: null, total: null, count: null, origin_counts: []};
          const cases = [
            [rules, () => fetchRules('')],
            [{...rules, freshness: 'fresh-ish'}, () => fetchRules('')],
            [{...rules, items: null}, () => fetchRules('')],
            [aggregate, () => fetchAggregateRelations('id', 20)],
            [{...aggregate, origin_counts: null}, () => fetchAggregateRelations('id', 20)],
            [{...aggregate, total: -1}, () => fetchAggregateRelations('id', 20)],
          ];
          try {
            const results = [];
            for (const [reply, call] of cases) {
              window.fetch = async () => ({ok: true, json: async () => reply});
              try { results.push(await call()); } catch { results.push('invalid'); }
            }
            return results;
          } finally { window.fetch = original; }
        })()""")
        assert result[0]["freshness"] == "stale"
        assert result[1:3] == ["invalid", "invalid"]
        assert result[3]["total"] is None
        assert result[4:] == ["invalid", "invalid"]


def test_search_and_children_validate_items(tmp_path: Path) -> None:
    snapshot = publish(tmp_path, topology(["Edge", "Core"], 2))
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        result = page.evaluate("""(async () => {
          const { fetchSearch, fetchChildren } = await import('/studio-api.js');
          const original = window.fetch;
          const item = {id: 'item', name: 'Item', kind: 'class'};
          const replies = [{items: [], next_cursor: null}, {items: [item], next_cursor: null},
            {items: [{...item, name: null}], next_cursor: null},
            {items: [{...item, property_names: [5]}], next_cursor: null},
            {next_cursor: null}, {items: [], next_cursor: ''}];
          try {
            const results = [];
            for (const reply of replies) {
              window.fetch = async () => ({ok: true, json: async () => reply});
              for (const call of [() => fetchSearch({text: 'x', limit: 12}),
                                  () => fetchChildren('parent', 24)]) {
                try { results.push(await call()); } catch { results.push('invalid'); }
              }
            }
            return results;
          } finally { window.fetch = original; }
        })()""")
        assert result[0]["items"] == result[1]["items"] == []
        assert result[2]["items"][0]["id"] == result[3]["items"][0]["id"] == "item"
        assert result[4:] == ["invalid"] * 8
