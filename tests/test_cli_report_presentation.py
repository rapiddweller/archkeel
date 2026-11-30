# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The CLI presents the verdict in text, JSON and HTML."""

import json
from pathlib import Path

import pytest
from core_support import run
from rust_repository import repository
from test_cli_report_output import project

from archkeel.cli import core_only


def test_report_output_prints_one_line_and_json_stays_available(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """#1317: with --output the default is one line; --json prints the object; --text, the text."""
    root = project(tmp_path / "p", release_core, "rust", "PASS")
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    target = tmp_path / "report.html"
    base = ["report", "--root", str(root), "--output", str(target)]
    code = core_only.run(base)
    out = capsys.readouterr().out
    assert code == 0 and out.count("\n") == 1 and target.read_bytes()
    assert out.startswith("report: PASS -> exit 0 (") and f"report written to {target}" in out
    assert core_only.run([*base, "--json"]) == 0
    assert json.loads(capsys.readouterr().out)["frame"]
    assert core_only.run([*base, "--text"]) == 0
    assert f"Report written to {target}" in capsys.readouterr().out


@pytest.mark.heavy
def test_compact_report_has_evidence_locations_and_an_honest_tool_identity(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    root = project(tmp_path / "project", release_core, "rust", "FAIL")
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    target = tmp_path / "report.html"
    code, found = run("report", "--root", str(root), "--output", str(target))
    assert code == 1 and found["status"] == "FAIL"
    document = target.read_text()
    # AD-496: one block for each violated place, with the path down to its file and line.
    violations = document.split('id="violations">Violations</h2>', 1)[1].split(
        "<h2>Counts</h2>", 1
    )[0]
    assert "<pre>" not in violations and 'class="rp-dos"' in violations
    assert "crates/app/Cargo.toml" in violations and "Evidence path" in violations
    assert "Core code digest" in document and found["core"]["code_digest"] in document
    assert "&quot;version&quot;" not in document and "0.0.0" not in document


@pytest.mark.heavy
def test_a_real_rust_pass_writes_one_pass_heading_with_exit_zero(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    root = repository(tmp_path / "project", release_core)
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    target = tmp_path / "report.html"
    code, found = run("report", "--root", str(root), "--output", str(target))
    assert (code, found["status"], found["exit_code"]) == (0, "PASS", 0)
    assert target.read_text().count("<h1>Verdict: PASS</h1>") == 1
    assert all(row[1] == "PASS" for row in found["frame"]["rules"].values())


@pytest.mark.heavy
def test_tool_identity_does_not_claim_the_crate_version_is_the_package_version(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    root = repository(tmp_path / "project", release_core)
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    target = tmp_path / "report.html"
    code, found = run("report", "--root", str(root), "--output", str(target))
    assert code == 0
    footer = target.read_text().split("<footer", 1)[1]
    assert "version" not in footer and "0.0.0" not in footer
    assert "Core code digest" in footer and found["core"]["code_digest"] in footer
