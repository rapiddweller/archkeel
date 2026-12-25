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


def test_findings_group_by_rule_component_and_cause_with_counts_and_rationale() -> None:
    grouped_result = {
        **RESULT,
        "findings_count": 25,
        "findings": [
            {
                "id": f"VIO-{n}",
                "rule": "REQUIRES",
                "status": "FAIL",
                "source_component": "app",
                "target_component": "store",
                "source": f"app.m{n}",
                "target": "app.store.repo",
                "observed_binding": "app.store.repo:save",
                "contract_declaration": "app/.archkeel.json#requires",
                "cause": "undeclared component dependency",
                "rationale": "App must not import store directly.",
                "evidence": [],
                "locations": [{"path": f"src/app/m{n}.py", "line": n + 1, "column": 1}],
                "origin": "observed",
                "guidance": None,
                "from_declared_reach": False,
            }
            for n in range(25)
        ],
    }
    summary_text = render(grouped_result, Style.PLAIN, show_all=False)
    assert "25 x REQUIRES  app -> store: undeclared component dependency (20 shown)" in summary_text
    assert summary_text.count("rationale: App must not import store directly.") == 1
    assert "observed: app.store.repo:save" in summary_text
    assert "declaration: app/.archkeel.json#requires" in summary_text
    assert "evidence: " not in summary_text

    full_text = render(grouped_result, Style.PLAIN, show_all=True)
    assert "25 x REQUIRES  app -> store: undeclared component dependency\n" in full_text
    assert "(20 shown)" not in full_text


def test_a_denied_member_names_the_member_and_the_grant_to_edit() -> None:
    row = {
        "id": "VIO-1",
        "rule": "REQUIRES",
        "status": "FAIL",
        "source_component": "app",
        "target_component": "store",
        "source": "app.main",
        "target": "app.store.repo:uses:Repo.drop",
        "cause": "dependency member access not granted",
        "requires_cause": {"kind": "denied_member", "type_name": "Repo", "member": "drop"},
        "guidance": (
            "Add the member `drop` of the type `Repo` to `uses` in the grant `requires.store` "
            "of the component `app`."
        ),
        "evidence": [],
        "locations": [{"path": "src/app/main.py", "line": 3, "column": 1}],
        "origin": "observed",
    }
    text = render({**RESULT, "findings_count": 1, "findings": [row]}, Style.PLAIN, show_all=False)
    assert "reason: dependency member access not granted" in text
    assert "guidance: Add the member `drop` of the type `Repo` to `uses` in the grant" in text
    assert "missing dependency port" not in text


def test_an_unused_required_grant_does_not_ask_for_a_port() -> None:
    row = {
        "id": "VIO-2",
        "rule": "REQUIRES",
        "status": "FAIL",
        "source_component": "app",
        "target_component": "store",
        "source": "app",
        "target": None,
        "cause": "required dependency grant has no observed use",
        "requires_cause": {"kind": "unused_required_grant"},
        "guidance": (
            "The grant `requires.store` of the component `app` is required, but no use was "
            "observed. Use it, or drop `obligation`."
        ),
        "evidence": [],
        "locations": [],
        "origin": "observed",
    }
    text = render({**RESULT, "findings_count": 1, "findings": [row]}, Style.PLAIN, show_all=False)
    assert "reason: required dependency grant has no observed use" in text
    assert "Use it, or drop `obligation`." in text
    assert "missing dependency port" not in text
    assert "Add a port" not in text


def test_a_held_rule_names_the_places_of_its_gaps() -> None:
    places = [{"path": "src/view.ts", "line": 16, "column": 9}]
    gaps = [
        {"id": f"GAP-{n}", "reason": f"Browser member {n}", "locations": places} for n in range(5)
    ]
    gaps += [{"id": "GAP-other", "reason": "another gap", "locations": places}]
    held = {"kind": "other", "reason": "5 gaps", "gap_ids": [f"GAP-{n}" for n in range(5)]}
    row = {"rule": "CYCLES", "why": "no_receipt", "missing": "5 gaps", "holds": [held]}
    result = {"status": "UNKNOWN", "unknown": [row], "gaps": gaps}

    def section(show_all: bool) -> str:
        return render(result, show_all=show_all).split("Coverage gaps")[0]

    assert "at src/view.ts:16:9: Browser member 0" in section(False)
    assert "Browser member 3" not in section(False)
    assert "Browser member 4" in section(True)
    assert "another gap" not in section(True)


def test_unknown_uses_core_words_and_omits_duplicate_single_hold() -> None:
    data = {
        **RESULT,
        "findings": [],
        "findings_count": 0,
        "gaps": [],
        "gaps_count": 0,
        "unknown": [
            {
                "rule": "R-NO-PROOF",
                "why": "no_receipt",
                "missing": "incomplete scope: missing receipt",
                "holds": [{"kind": "other", "reason": "incomplete scope: missing receipt"}],
            },
            {
                "rule": "R-UNDECIDED",
                "why": "undecided",
                "missing": "open decision",
                "holds": [],
            },
        ],
    }
    text = render(data, Style.PLAIN)
    assert "R-NO-PROOF  (the core has no proof for the rule)" in text
    assert "R-UNDECIDED  (some assessments are not decided)" in text
    assert "hold: incomplete scope: missing receipt" not in text


def test_guidance_footer_reflects_state_style_and_flags() -> None:
    clean_pass = {
        "kind": "current",
        "mode": "verification",
        "status": "PASS",
        "scope": "complete",
        "revision": {"git_head": "a" * 40, "dirty": False, "contract_revision": "b" * 64},
        "counts": {"PASS": 1, "CONDITIONAL_PASS": 0, "UNKNOWN": 0, "FAIL": 0},
        "findings_count": 0,
        "gaps_count": 0,
        "findings": [],
        "gaps": [],
        "unknown": [],
        "premises": [],
    }
    assert "Guidance:" not in render(clean_pass, Style.PLAIN)
    assert "Guidance:" in render(RESULT, Style.PLAIN, show_all=False)
    assert "--all or --json" in render(RESULT, Style.PLAIN, show_all=False)
    assert "--all or --json" not in render(RESULT, Style.PLAIN, show_all=True)
    assert "--json" in render(RESULT, Style.PLAIN, show_all=True)
    assert "Guidance:" not in render(RESULT, Style.MARKDOWN)
    draft_unknown = {
        **clean_pass,
        "status": "UNKNOWN",
        "gaps_count": 1,
        "gaps": [
            {
                "id": "hygiene:responsibility.missing:0",
                "source": "contract",
                "kind": "responsibility.missing",
                "rule": None,
                "reason": "TODO",
            }
        ],
    }
    assert "archkeel contract edit --help" in render(draft_unknown, Style.PLAIN)


@pytest.mark.parametrize("style", [Style.PLAIN, Style.MARKDOWN])
def test_cycle_heading_cites_the_displayed_path(style: Style) -> None:
    finding = {
        "rule": "CYCLES",
        "cause": "dependency cycle",
        "source": "a -> c",
        "target": "a",
        "locations": [{"path": "b.ts", "line": 10}],
        "path": [
            {"from": "a", "to": "c", "locations": [{"path": "a.ts", "line": 27}]},
            {"from": "c", "to": "a", "locations": [{"path": "c.ts", "line": 14}]},
        ],
    }
    text = render({**RESULT, "findings": [finding]}, style, show_all=True)
    assert any("CYCLES" in line and "a.ts:27" in line for line in text.splitlines()), text


def test_unlocated_path_does_not_borrow_a_group_location() -> None:
    finding = {
        "rule": "CYCLES",
        "source": "a -> c",
        "target": "a",
        "locations": [{"path": "b.ts", "line": 10}],
        "path": [{"from": "a", "to": "c"}, {"from": "c", "to": "a"}],
    }
    text = render({**RESULT, "findings": [finding]}, show_all=True)
    assert "no source location" in text and "b.ts:10" not in text
