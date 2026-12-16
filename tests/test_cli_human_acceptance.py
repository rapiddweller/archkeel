# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Human-usability CLI acceptance tests: truncation indicators, --all, and plain text."""

from __future__ import annotations

import json
import re
import shutil
import subprocess
from pathlib import Path

import pytest
from test_cli_verdict_view import RESULT
from verification_literals import result, unknown

from archkeel.cli import core_only
from archkeel.cli.core_verdict_view import Style, render
from archkeel.exchange import core_contract
from archkeel.exchange.words import fix_for, plain

ANSI_ESCAPE = re.compile(r"\x1b\[")
REPO_ROOT = Path(__file__).resolve().parents[1]


def test_unknown_holds_truncate_explicitly_and_expand_with_show_all() -> None:
    holds = [{"kind": "other", "reason": f"missing site {n}", "gap_ids": []} for n in range(6)]
    data = {
        **RESULT,
        "unknown": [
            unknown(
                "CONSTRUCT-NO-ANY",
                "no_receipt",
                "incomplete scope",
                holds=holds,
                guidance="Make it a door.",
            )
        ],
    }
    summary_text = render(data, Style.PLAIN, show_all=False)
    for n in range(3):
        assert f"hold: missing site {n}" in summary_text
    assert "hold: missing site 3" not in summary_text
    assert "... and 3 more holds; run with --all" in summary_text
    assert "guidance: Make it a door." in summary_text

    full_text = render(data, Style.PLAIN, show_all=True)
    for n in range(6):
        assert f"hold: missing site {n}" in full_text
    assert "more holds" not in full_text


def test_unknown_four_holds_uses_singular_hold_indicator() -> None:
    holds = [{"kind": "other", "reason": f"hold {n}", "gap_ids": []} for n in range(4)]
    data = {**RESULT, "unknown": [unknown("R1", "no_receipt", "missing", holds=holds)]}
    summary_text = render(data, Style.PLAIN, show_all=False)
    assert "... and 1 more hold; run with --all" in summary_text
    assert "more holds" not in summary_text


def test_windows_site_line_keeps_indentation_and_missing_packages_expand_with_all() -> None:
    data = result(
        "FAIL",
        {"FAIL": 1},
        findings_count=0,
        gaps_count=8,
        window_rules=[{"rule": "WINDOWS-ACCEPTED", "windows": 1, "open": 1, "patterns": []}],
        windows=[
            {
                "rule": "WINDOWS-ACCEPTED",
                "id": "W-1",
                "cause": "escaped_write",
                "diagnosis": "runtime_selection",
                "action": "Make it a door.",
                "locations": [{"path": "shop/store/repo.py", "line": 24, "column": 8}],
                "approval": None,
                "open": True,
            }
        ],
        missing_packages={
            "count": 8,
            "packages": [{"name": f"pkg{n}", "count": 1} for n in range(8)],
            "guidance": "Install missing packages.",
        },
        gaps=[{"id": "G1", "source": "collection", "kind": "source_resolution_gap", "reason": "x"}],
    )
    summary_text = render(data, Style.PLAIN, show_all=False)
    assert "\n    shop/store/repo.py:24:8 [Diagnosis: runtime_selection]:" in summary_text
    assert "pkg4 and 3 more (--all lists them)" in summary_text
    assert "pkg7" not in summary_text

    full_text = render(data, Style.PLAIN, show_all=True)
    for n in range(8):
        assert f"pkg{n}" in full_text
    assert "more (--all lists them)" not in full_text


def test_plain_does_not_corrupt_scan_root_not_a_directory_or_file() -> None:
    raw = "collect: unsupported: config: scan root is not a directory or file: shop"
    cleaned = plain(raw)
    assert cleaned == "config: scan root is not a directory or file: shop"
    assert "a part of the path" not in cleaned
    assert fix_for("collection_refused", cleaned) == (
        "create that folder, or correct `roots` under [scan]."
    )
    assert plain("Not a directory (os error 20)") == "a part of the path is not a folder"


def test_contract_read_tree_marks_long_issue_truncation(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    issues = [
        {"kind": "invalid_node", "path": ".archkeel.json", "message": "x" * 120} for _ in range(4)
    ]
    monkeypatch.setattr(core_contract, "confirm", lambda _: None)
    monkeypatch.setattr(
        core_contract,
        "exchange",
        lambda *_a, **_k: (json.dumps({"outcome": "refused", "issues": issues}).encode(), 0),
    )
    with pytest.raises(core_contract.RevisionUnavailable) as exc:
        core_contract._read_revision(tmp_path, Path("core"))
    message = str(exc.value)
    assert "chars total; 4 issues)" in message and "..." in message


def test_studio_target_refusal_prints_structured_header_and_fix(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    (tmp_path / ".archkeel.json").write_text("{ broken", encoding="utf-8")
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    code = core_only.run(["studio", "--root", str(tmp_path), "--target", "--no-open", "--text"])
    out = capsys.readouterr().out
    assert code == 2
    assert out.splitlines()[0].startswith("studio: REFUSED -> exit 2")
    assert "Problem: " in out and "Fix: " in out


def test_real_fixture_f_architecture_window_rules_truncate_and_expand_with_all(
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    monkeypatch.setenv("NO_COLOR", "1")
    base_args = [
        "validate",
        "--root",
        str(REPO_ROOT / "fixtures/F-architecture"),
        "--system",
        "--config",
        "shop/archkeel.toml",
        "--text",
    ]
    assert core_only.run(base_args) == 1
    summary_out = capsys.readouterr().out
    assert not ANSI_ESCAPE.search(summary_out)

    def any_holds(output: str) -> list[str]:
        group = output.split("[UNKNOWN] CONSTRUCT-NO-ANY ", 1)[1].split("guidance:", 1)[0]
        return [line.strip() for line in group.splitlines() if line.strip().startswith("hold:")]

    assert "and 17 more window rules; use --all or --json" in summary_out
    assert "DEP-RENDER-NO-CLI" in summary_out
    assert "TESTS-CONSTRUCT-NO-ANY: windows" not in summary_out

    assert core_only.run([*base_args, "--all"]) == 1
    full_out = capsys.readouterr().out
    assert not ANSI_ESCAPE.search(full_out)
    assert "more window rules" not in full_out
    shown, all_holds = any_holds(summary_out), any_holds(full_out)
    assert len(shown) == 3 and shown == all_holds[:3]
    assert len(all_holds) > len(shown)
    assert f"and {len(all_holds) - len(shown)} more holds; run with --all" in summary_out
    assert "more holds" not in full_out
    assert "TESTS-CONSTRUCT-NO-ANY: windows" in full_out


def test_real_cli_init_edit_and_validate_lifecycle(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    monkeypatch.setattr(core_contract, "locate_core", lambda: release_core)
    monkeypatch.setenv("NO_COLOR", "1")

    cargo = tmp_path / "cargo_app"
    for name in ("corepkg", "apipkg"):
        (cargo / f"crates/{name}/src").mkdir(parents=True)
        (cargo / f"crates/{name}/Cargo.toml").write_text(
            f'[package]\nname = "{name}"\nversion = "0.1.0"\nedition = "2021"\n'
        )
        (cargo / f"crates/{name}/src/lib.rs").write_text("pub fn ok() -> i32 { 1 }\n")
    (cargo / "Cargo.toml").write_text(
        '[workspace]\nmembers = ["crates/corepkg", "crates/apipkg"]\nresolver = "2"\n'
    )
    subprocess.run(["git", "init", "-q"], cwd=cargo, check=True)
    subprocess.run(["git", "add", "-A"], cwd=cargo, check=True)
    subprocess.run(
        ["git", "-c", "user.name=T", "-c", "user.email=t@e.com", "commit", "-qm", "init"],
        cwd=cargo,
        check=True,
    )

    assert core_only.run(["init", "--root", str(cargo)]) == 0
    assert "Drafted 4 files" in capsys.readouterr().out
    assert core_only.run(["init", "--root", str(cargo)]) == 2
    assert "init: REFUSED -> exit 2" in capsys.readouterr().out

    assert core_contract.run(["revision", "--root", str(cargo)]) == 0
    rev = json.loads(capsys.readouterr().out)["revision"]
    stale = core_contract.run(
        [
            "edit",
            "--root",
            str(cargo),
            "--expected-revision",
            "sha256:bad",
            "--edit",
            '{"op":"add_responsibility","component":"corepkg","text":"A"}',
        ]
    )
    assert stale == 1
    assert json.loads(capsys.readouterr().out)["cause"] == "stale"

    applied = core_contract.run(
        [
            "edit",
            "--root",
            str(cargo),
            "--expected-revision",
            rev,
            "--edit",
            '{"op":"add_responsibility","component":"corepkg","text":"Serve core."}',
        ]
    )
    assert applied == 0
    assert json.loads(capsys.readouterr().out)["outcome"] == "applied"

    # Clean PASS fixture
    assert (
        core_only.run(["validate", "--root", str(REPO_ROOT / "fixtures/H-typescript"), "--text"])
        == 0
    )
    assert "ArchKeel verification: [PASS]" in capsys.readouterr().out

    # Planted FAIL fixture
    h_viol = tmp_path / "h_viol"
    shutil.copytree(REPO_ROOT / "fixtures/H-typescript", h_viol)
    order = h_viol / "src/domain/order.ts"
    order.write_text(order.read_text() + '\nimport { local } from "../data/local";\n')
    subprocess.run(["git", "init", "-q"], cwd=h_viol, check=True)
    subprocess.run(["git", "add", "-A"], cwd=h_viol, check=True)
    subprocess.run(
        ["git", "-c", "user.name=T", "-c", "user.email=t@e.com", "commit", "-qm", "v"],
        cwd=h_viol,
        check=True,
    )
    assert core_only.run(["validate", "--root", str(h_viol), "--text"]) == 1
    assert "ArchKeel verification: [FAIL]" in capsys.readouterr().out


def test_windows_orders_site_owning_rules_first_and_bounds_summary_rules() -> None:
    many_rules = [
        {"rule": f"A-RULE-{n:02d}", "windows": 1, "open": 1, "patterns": []} for n in range(25)
    ]
    many_rules.append({"rule": "WINDOWS-ACCEPTED", "windows": 1, "open": 1, "patterns": []})
    data = result(
        "FAIL",
        {"FAIL": 1},
        findings_count=0,
        gaps_count=0,
        window_rules=many_rules,
        windows=[
            {
                "rule": "WINDOWS-ACCEPTED",
                "id": "W-1",
                "cause": "escaped_write",
                "diagnosis": "runtime_selection",
                "action": "Make it a door.",
                "locations": [{"path": "shop/repo.py", "line": 12, "column": 4}],
                "approval": None,
                "open": True,
            }
        ],
    )
    summary_text = render(data, Style.PLAIN, show_all=False)
    assert "Windows (1)" in summary_text
    assert "WINDOWS-ACCEPTED: windows: 1, open: 1" in summary_text
    assert "shop/repo.py:12:4" in summary_text
    assert "and 6 more window rules; use --all or --json" in summary_text

    full_text = render(data, Style.PLAIN, show_all=True)
    assert "A-RULE-24: windows: 1, open: 1" in full_text
    assert "more window rules" not in full_text


def test_refusal_fixes_cover_existing_init_files_and_missing_config() -> None:
    existing_fix = fix_for("io_error", "demo holds .archkeel.json already; init replaces none")
    assert existing_fix is not None and "--out FOLDER" in existing_fix
    cfg_fix = fix_for("collection_refused", "config: cannot read archkeel.toml")
    assert cfg_fix is not None
    assert "archkeel init" in cfg_fix and "archkeel studio --discovery" in cfg_fix
