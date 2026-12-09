# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The summary of the published verification result: one renderer, three styles.

The core counts and groups (`verification` in the frame). The renderer reads it and decides nothing.
"""

from __future__ import annotations

import json
import re
from pathlib import Path

import pytest
from core_support import run
from test_native_interface_boundary import scan

from archkeel.cli import core_only
from archkeel.cli.core_verdict_view import Style, render, terminal_style

ESCAPE = re.compile(r"\x1b\[")
RESULT = {
    "kind": "current",
    "mode": "verification",
    "status": "FAIL",
    "scope": "complete",
    "revision": {"git_head": "a" * 40, "dirty": False, "contract_revision": "b" * 64},
    "counts": {"PASS": 2, "CONDITIONAL_PASS": 1, "UNKNOWN": 1, "FAIL": 1},
    "findings_count": 1,
    "gaps_count": 1,
    "findings": [
        {
            "id": "VIO-1",
            "rule": "INTERFACE",
            "status": "FAIL",
            "source_component": "client",
            "target_component": "service",
            "source": "app.client",
            "target": "app.service.impl:Secret",
            "cause": "missing provider publication",
            "evidence": ["EVD-1"],
            "locations": [{"path": "src/client.ts", "line": 3, "column": 1, "end_line": 3}],
            "origin": "observed",
            "guidance": "Publish the module or stop importing it.",
            "from_declared_reach": False,
        }
    ],
    "gaps": [
        {
            "id": "G-1",
            "source": "collection",
            "kind": "source_resolution_gap",
            "rule": None,
            "reason": "Unresolved module: ./gone",
            "action": None,
        }
    ],
    "unknown": [
        {
            "rule": "REQUIRES",
            "why": "scope_incomplete",
            "missing": "incomplete scope: 1 import is not resolved",
            "holds": [],
        }
    ],
    "premises": [
        {
            "rule": "WINDOWS",
            "kind": "approved_window",
            "subject": "P-WINDOW",
            "premise_id": "P-WINDOW",
            "decided_by": "architect",
            "authored_by": "agent",
            "approved_by": "architect",
        }
    ],
}


@pytest.mark.parametrize("style", list(Style))
def test_every_state_and_every_part_of_a_result_prints(style: Style) -> None:
    text = render(RESULT, style)
    for needle in (
        "FAIL",
        "CONDITIONAL PASS",
        "UNKNOWN",
        "PASS",
        "INTERFACE",
        "client -> service",
        "src/client.ts:3:1",
        "missing provider publication",
        "EVD-1",
        "Publish the module",
        "incomplete scope: 1 import is not resolved",
        "P-WINDOW",
        "decided by architect",
        "a name or import that the scan cannot resolve",
        "Findings (proven violations): 1",
        "coverage gaps: 1",
        "a" * 40,
        "b" * 64,
    ):
        assert needle in text, (needle, text)


def test_plain_has_no_escape_code_and_ansi_keeps_the_text_label() -> None:
    assert not ESCAPE.search(render(RESULT, Style.PLAIN))
    assert not ESCAPE.search(render(RESULT, Style.MARKDOWN))
    coloured = render(RESULT, Style.ANSI)
    assert ESCAPE.search(coloured)
    # Colour only adds: the plain text of the labels is still there.
    assert "[FAIL]" in coloured and "[UNKNOWN]" in coloured


class _Stream:
    def __init__(self, tty: bool) -> None:
        self.tty = tty

    def isatty(self) -> bool:
        return self.tty


@pytest.mark.parametrize(
    ("tty", "environment", "flag", "expected"),
    [
        (True, {}, False, Style.ANSI),
        (False, {}, False, Style.PLAIN),
        (True, {"NO_COLOR": "1"}, False, Style.PLAIN),
        (True, {}, True, Style.PLAIN),
    ],
)
def test_the_style_follows_the_terminal_no_color_and_the_flag(
    tty: bool, environment: dict[str, str], flag: bool, expected: Style
) -> None:
    assert terminal_style(_Stream(tty), environment, no_color=flag) is expected  # type: ignore[arg-type]


def test_a_long_list_is_cut_and_names_how_to_see_it_all() -> None:
    many = {**RESULT, "findings": RESULT["findings"] * 30, "findings_count": 30}  # type: ignore[operator]
    assert "and 10 more findings; use --all or --json" in render(many)
    assert "more findings" not in render(many, show_all=True)


def test_the_real_core_result_prints_and_the_json_is_the_frame(
    release_core: Path,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    scan(release_core.parent, tmp_path, 'import { Secret } from "./impl";')
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    summary_file = tmp_path / "step-summary.md"
    monkeypatch.setenv("GITHUB_STEP_SUMMARY", str(summary_file))
    monkeypatch.delenv("NO_COLOR", raising=False)
    code = core_only.run(["validate", "--root", str(tmp_path), "--text"])
    out = capsys.readouterr().out
    assert code == 1
    assert "ArchKeel verification: [FAIL]" in out
    assert "Findings (proven violations): 1" in out
    assert "INTERFACE" in out and "client -> service" in out and "src/client/client.ts" in out
    assert not ESCAPE.search(out)  # the captured stream is no terminal
    markdown = summary_file.read_text()
    assert "## ArchKeel verification: **[FAIL]**" in markdown
    assert "INTERFACE" in markdown and "src/client/client.ts" in markdown
    # The JSON output carries the same result that the text read; the exit code is the same.
    jcode, envelope = run("validate", "--root", str(tmp_path))
    assert jcode == code
    assert envelope["frame"]["verification"]["counts"]["FAIL"] == 1
    assert json.dumps(envelope["frame"]["verification"]["status"]) == '"FAIL"'


def test_the_rationale_of_a_rule_is_published_per_rule_and_per_finding_and_never_invented(
    release_core: Path, tmp_path: Path
) -> None:
    from test_native_interface_boundary import run_core

    scan(release_core.parent, tmp_path, 'import { Secret } from "./impl";')
    frame = run_core(release_core.parent, tmp_path)
    published = frame["verification"]
    stated = frame["rule_rationales"]
    assert stated["INTERFACE"] == "The fixture states this rule."
    by_rule = {row["id"]: row["rationale"] for row in published["rules"]}
    assert by_rule["INTERFACE"] == stated["INTERFACE"]
    # A rule that the core states no rationale for reads null: the text is never made up.
    assert all(by_rule[rule] == stated.get(rule) for rule in by_rule)
    assert any(by_rule[rule] is None for rule in by_rule) or set(by_rule) <= set(stated)
    assert published["findings"] and all(
        row["rationale"] == stated[row["rule"]] for row in published["findings"]
    )
