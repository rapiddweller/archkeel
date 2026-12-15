# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Review user-supplied test and documentation excerpts next to a measured definition."""

import json
from pathlib import Path

import pytest
from explorer_support import Browser
from studio_dataset import open_studio, publish, studio, topology
from test_studio_source_compare_browser import _choose


def _report(page: Browser, path: str, statuses: list[str]) -> None:
    mutants = [
        {
            "id": str(i),
            "mutatorName": "BooleanLiteral",
            "status": status,
            "location": {
                "start": {"line": i + 1, "column": 1},
                "end": {"line": i + 1, "column": 5},
            },
        }
        for i, status in enumerate(statuses)
    ]
    report = {
        "schemaVersion": "1.0",
        "thresholds": {"high": 80, "low": 60},
        "files": {
            path: {"language": "typescript", "source": "true\ntrue\ntrue", "mutants": mutants}
        },
    }
    page.evaluate(
        """(() => {
        const input = document.querySelector('.review-evidence input[type=file]');
        const files = new DataTransfer();
        files.items.add(new File([REPORT_TEXT], 'report.json', {type:'application/json'}));
        input.files = files.files;
        input.dispatchEvent(new Event('change', {bubbles:true}));
        })()""".replace("REPORT_TEXT", json.dumps(json.dumps(report)))
    )


@pytest.mark.usefixtures("studio_assets")
def test_review_local_evidence_matches_only_the_selected_path(tmp_path: Path) -> None:
    data = topology([], 1, part=False)
    (tmp_path / "api.ts").write_text('export const operation = "findings";\n')
    data["modules"].append({"name": "api", "component": "flat-0", "path": "api.ts"})
    (tmp_path / "store.ts").write_text('export const operation = "save";\n')
    data["modules"].append({"name": "store", "component": "flat-0", "path": "store.ts"})
    snapshot = publish(tmp_path, data, verified=False)
    with studio(tmp_path, snapshot) as (page, url):
        open_studio(page, url)
        page.evaluate("document.querySelector('#engineering-review').click()")
        page.evaluate("""document.querySelector('[data-review-tab="Tests & docs"]').click()""")
        pane = "document.querySelector('.review-evidence .source-compare-pane')"
        _choose(page, pane, "api")
        page.wait(f"{pane}.querySelector('pre')?.textContent.includes('findings')", 5)
        body = "document.querySelector('.review-evidence').innerText"
        assert "No report" in page.evaluate(body)
        for label, excerpt in [
            ("Test assertion", 'expect(operation).toBe("findings")'),
            ("Documentation claim", "The operation is never called."),
        ]:
            field = f"""document.querySelector('textarea[aria-label="{label}"]')"""
            page.evaluate(f"{field}.focus()")
            page.send("Input.insertText", text=excerpt)
            assert page.evaluate(f"{field}.value") == excerpt
        _report(page, "other/api.ts", ["Survived"])
        page.wait(f"{body}.includes('No exact path')", 5)
        _report(page, "api.ts", ["NoCoverage", "Survived", "Killed"])
        page.wait(f"{body}.includes('Survived') && {body}.includes('No coverage')", 5)
        assert "Killed" in page.evaluate(body)
        assert "unverified" in page.evaluate(body)
        _report(page, "api.ts", ["Other"])
        page.wait(f"{body}.includes('Invalid')", 5)
        assert "Survived" not in page.evaluate(body)
        _choose(page, pane, "store")
        page.wait(f"{pane}.querySelector('pre')?.textContent.includes('save')", 5)
        assert page.evaluate(
            "[...document.querySelectorAll('.review-evidence textarea')].every(e=>e.value === '')"
        )
        assert "No report" in page.evaluate(body)
        page.evaluate("""document.querySelector('[data-review-tab="Compare"]').click()""")
        page.evaluate("""document.querySelector('[data-review-tab="Tests & docs"]').click()""")
        page.wait("document.querySelector('.review-evidence textarea')?.disabled", 5)
        assert not page.evaluate(f"{pane}.querySelector('pre') != null")
