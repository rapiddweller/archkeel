# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Review prompts navigate to evidence without manufacturing a Discovery verdict."""

from pathlib import Path

import pytest
from explorer_support import Browser
from studio_dataset import open_studio, publish, studio, topology
from test_explorer_verdict import Scan
from test_explorer_verdict import broken as broken


@pytest.mark.usefixtures("studio_assets")
def test_questions_link_to_observed_interfaces_in_discovery(tmp_path: Path) -> None:
    data = topology([], 2, part=False)
    snapshot = publish(tmp_path, data, verified=False)
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        page.evaluate("document.getElementById('engineering-review').click()")
        page.evaluate("document.querySelector('[data-review-tab=Questions]').click()")
        page.wait("document.querySelector('.review-index button') !== null", 6)
        assert page.evaluate("document.querySelectorAll('.review-index button').length") == 24
        assert page.evaluate("document.querySelector('.review-focus [data-verdict]') === null")
        page.select_control("select[aria-label='Primary view']", "Interfaces")
        assert page.evaluate("document.querySelectorAll('.review-index button').length") == 3
        assert (
            page.evaluate("document.querySelector('.review-focus h2').innerText")
            == "Excessive public API"
        )
        page.evaluate("document.querySelector('.review-surface button').click()")
        page.wait(
            "document.querySelector('#selection-details "
            '[aria-label="Observed public surface"]\') !== null',
            5,
        )
        assert page.evaluate("!document.querySelector('dialog.engineering-review').open")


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
def test_hotspot_handoff_preserves_the_snapshot_and_dependency_direction(tmp_path: Path) -> None:
    from test_explorer_atlas import atlas_snapshot

    snapshot = atlas_snapshot(tmp_path)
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
