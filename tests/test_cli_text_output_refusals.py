# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Text output for contract/configuration refusals, CI summary and hygiene gaps."""

from __future__ import annotations

import json
import re
import subprocess
from collections.abc import Callable
from pathlib import Path

import pytest
from contract_projects import project as contract_project
from contract_tree import node
from test_cli_core_only_boundary import frame
from test_cli_text_output import _run, environment  # noqa: F401
from verification_literals import finding, gap, result

from archkeel.cli import core_only
from archkeel.exchange.core_frame import Status


def _scan(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
    mutate: Callable[[Path], None],
) -> list[str]:
    root = contract_project(
        tmp_path / "p",
        "python",
        {"src/app/__init__.py": "", "src/app/a/__init__.py": "", "src/app/b/__init__.py": ""},
        nodes={"src/app/a": node("a"), "src/app/b": node("b")},
    )
    mutate(root)
    monkeypatch.undo()
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    core_only.run(["validate", "--root", str(root), "--text"])
    return capsys.readouterr().out.splitlines()


def _edit_node(root: Path, change: Callable[[dict], object]) -> None:
    path = root / "src/app/a/.archkeel.json"
    document = json.loads(path.read_text())
    change(document)
    path.write_text(json.dumps(document))


def _refusal(lines: list[str]) -> tuple[str, str]:
    """The Problem and the Fix line of a refused contract, after the header."""
    assert lines[0] == "validate: REFUSED -> exit 2" or lines[0].startswith(
        "validate: REFUSED -> exit 2 "
    ), lines[0]
    return lines[1], lines[2]


def test_validate_refuses_ownership_outside_the_contract_folder(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    root = contract_project(
        tmp_path,
        "python",
        {"src/app/a/service.py": "x = 1", "src/app/b/service.py": "y = 1"},
        nodes={"src/app/a": node("a", owns=["src/app/b/service.py"])},
    )
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    assert core_only.run(["validate", "--root", str(root), "--text"]) == 2
    lines = capsys.readouterr().out.splitlines()
    assert lines[0].startswith("validate: REFUSED -> exit 2")
    assert lines[1] == (
        'Problem: contract: directory contract: "src/app/a/.archkeel.json": '
        'SM22 ownership path "src/app/b/service.py" lies outside the contract folder "src/app/a". '
        'Place the contract in "src/app/b/service.py" for a directory or in "src/app/b" for a file.'
    )


def test_a_broken_root_names_its_file_the_place_and_the_fix(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """#1324, v6: file, what the core read, what to write; the error is the second line."""
    lines = _scan(
        tmp_path,
        release_core,
        monkeypatch,
        capsys,
        lambda root: (root / ".archkeel.json").write_text("{ broken"),
    )
    problem, fix = _refusal(lines)
    assert problem.startswith(
        'Problem: contract: directory contract: ".archkeel.json": invalid JSON: '
    )
    assert problem.endswith("at line 1 column 3")
    assert fix.startswith("Fix: edit .archkeel.json: fix the JSON syntax at line 1, column 3")


def test_a_grant_that_is_no_object_names_its_node_and_the_shape(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    lines = _scan(
        tmp_path,
        release_core,
        monkeypatch,
        capsys,
        lambda r: _edit_node(r, lambda d: d.update(requires=["X"])),
    )
    problem, fix = _refusal(lines)
    assert "src/app/a/.archkeel.json" in problem and "expected struct Grant" in problem
    assert fix.startswith("Fix: edit src/app/a/.archkeel.json: write a grant object there")
    assert '"component": "model"' in fix


def test_a_grant_of_a_missing_component_refuses_the_contract_and_runs_no_rule(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """A grant names a component id: no label exists in v6, so the `use the label` hint is gone."""
    grant = {"component": "nope", "rationale": "Read it.", "through": []}
    lines = _scan(
        tmp_path,
        release_core,
        monkeypatch,
        capsys,
        lambda r: _edit_node(r, lambda d: d.update(requires=[grant])),
    )
    problem, fix = _refusal(lines)
    assert 'SM2 component "a" requires "nope", which no node declares' in problem
    assert fix.startswith("Fix: edit src/app/a/.archkeel.json: name the id of a component")


def test_a_missing_root_node_names_the_setting_that_points_at_it(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    lines = _scan(
        tmp_path, release_core, monkeypatch, capsys, lambda root: (root / ".archkeel.json").unlink()
    )
    problem, fix = _refusal(lines)
    assert "the core cannot read the contract .archkeel.json" in problem
    # The refusal is read in the user's repository, which has no ArchKeel docs folder.
    assert (
        "https://github.com/rapiddweller/archkeel/blob/main/docs/migration-4-to-5.md"
        "#7-migrate-a-4x-contract-architecture-contractjson" in problem
    )
    assert fix.startswith("Fix: check that the root node `.archkeel.json` exists")


@pytest.mark.parametrize(
    ("make", "expected"),
    [
        # AD-776: the shell reads a relative --config from the current folder and names the path.
        (lambda path: None, "other.toml is no file"),
        (lambda path: path.mkdir(), "archkeel.toml is a folder"),
    ],
    ids=["missing", "folder"],
)
def test_a_configuration_error_says_missing_or_not_a_file(
    make: Callable[[Path], None],
    expected: str,
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """#1324: `cannot read archkeel.toml` is split into its causes, each with the way forward."""
    # AD-638: a missing `archkeel.toml` is drafted, so the missing file here is another name.
    name = "other.toml" if expected.startswith("other") else "archkeel.toml"
    (tmp_path / "archkeel.toml").unlink()
    make(tmp_path / name)
    (tmp_path / "README").write_text("x")
    for step in (["init", "-q"], ["add", "-A"], ["commit", "-qm", "x"]):
        subprocess.run(
            ["git", "-c", "user.email=a@b", "-c", "user.name=n", *step], cwd=tmp_path, check=True
        )
    monkeypatch.undo()
    monkeypatch.chdir(tmp_path)
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    core_only.run(["validate", "--text", "--config", name])
    text = capsys.readouterr().out
    assert text.splitlines()[0] == "validate: REFUSED -> exit 2"
    assert expected in text and name in text
    assert "archkeel init" in text or "--config" in text


def test_the_summary_is_text_in_a_pipe(
    capsys: pytest.CaptureFixture[str],
) -> None:
    """#1355: `--summary` is the CI path, also when stdout is no terminal, capped at 15 lines."""
    document = json.loads(frame(Status.FAIL))
    row = document["details"]["R1"][0]
    document["details"]["R1"] = [dict(row, source=f"app.m{n}") for n in range(40)]
    document["violations"] = {"R1": 40}
    document["verification"] = result(
        "FAIL",
        {"FAIL": 1},
        rules=document["verification"]["rules"],
        findings_count=40,
        findings=[finding("R1", f"app.m{n}", "app.b") for n in range(40)],
    )
    done, text = _run(document, ["validate", "--summary"], capsys)
    lines = text.splitlines()
    assert done == 1 and not text.startswith("{")
    assert len(lines) <= 15
    assert lines[0].startswith("validate: FAIL -> exit 1 (")
    assert "Findings (proven violations): 40" in text
    assert "--all or --json" in lines[-1]


def test_the_summary_does_not_truncate_short_pass_output(
    capsys: pytest.CaptureFixture[str],
) -> None:
    document = json.loads(frame(Status.PASS))
    document["verification"] = result("PASS", {"PASS": 1}, rules=document["verification"]["rules"])
    done, text = _run(document, ["validate", "--summary"], capsys)
    lines = text.splitlines()
    assert done == 0 and len(lines) <= 15
    assert "omitted" not in text


@pytest.mark.parametrize(
    "kind",
    ["collection_refused", "request_mismatch", "invalid_input", "io_error",
     "core_binary_not_found", "not_on_this_development_line", "core_error", "internal_error"],
)  # fmt: skip
def test_each_refusal_kind_has_plain_words_and_its_own_fix(
    kind: str, capsys: pytest.CaptureFixture[str]
) -> None:
    """#1353: no OS error code, no `development line`, and a fix for the kind."""
    from archkeel.exchange.core_frame import RefusalKind

    message = "cannot open x [Errno 2] No such file or directory: 'x' (os error 2)"
    core_only._refused(core_only.Command.VALIDATE, RefusalKind(kind), message, False)
    lines = capsys.readouterr().out.splitlines()
    assert lines[0] == "validate: REFUSED -> exit 2"
    assert not re.search(r"Errno|os error|development line|No such file", "\n".join(lines))
    assert "file or folder not found" in lines[1] and lines[2].startswith("Fix: ")
    FIXED.setdefault(lines[2], kind)
    assert FIXED[lines[2]] == kind, f"{kind} shares its fix with {FIXED[lines[2]]}"


FIXED: dict[str, str] = {}


def _hygiene_gaps(kinds: list[str]) -> dict:
    """A run whose one rule passes and whose named parts are contract-hygiene rows."""
    document = json.loads(frame(Status.PASS))
    document["status"] = "UNKNOWN"
    rows = {
        f"hygiene:{kind}:{n}": f"contract hygiene {kind}: C{n} is open"
        for n, kind in enumerate(kinds)
    }
    document["unsupported"]["rules"] = rows
    document["gaps"] = [
        {
            "kind": kind,
            "subject": f"hygiene:{kind}:{n}",
            "reason": f"contract hygiene {kind}: C{n} is open",
        }
        for n, kind in enumerate(kinds)
    ]
    document["verification"] = result(
        "UNKNOWN",
        {"PASS": 1},
        rules=document["verification"]["rules"],
        gaps_count=len(kinds),
        gaps=[
            gap(
                f"hygiene:{kind}:{n}",
                kind,
                f"contract hygiene {kind}: C{n} is open",
                source="contract",
            )
            for n, kind in enumerate(kinds)
        ],
    )
    return document


def test_a_draft_with_missing_rationales_lists_each_open_decision_and_stays_unknown(
    capsys: pytest.CaptureFixture[str],
) -> None:
    """K13: every rule passes; the missing draft content holds the run, and each gap is named."""
    kinds = ["rationale.placeholder", "rationale.placeholder", "responsibility.missing"]
    done, text = _run(_hygiene_gaps(kinds), ["validate", "--text"], capsys)
    assert done == 3 and text.splitlines()[0].startswith("validate: UNKNOWN -> exit 3 (")
    assert "ArchKeel verification: [UNKNOWN]" in text and "coverage gaps: 3" in text
    assert text.count("a rationale that is still a placeholder (contract)") == 2
    assert text.count("a component without a written responsibility (contract)") == 1


def test_a_gap_of_another_kind_is_listed_under_its_own_name(
    capsys: pytest.CaptureFixture[str],
) -> None:
    done, text = _run(
        _hygiene_gaps(["responsibility.missing", "reference.provenance"]),
        ["validate", "--text"],
        capsys,
    )
    assert done == 3 and "contract draft" not in text
    assert "coverage gaps: 2" in text and "a component without a written responsibility" in text


def test_a_rule_without_a_row_is_named_and_the_run_is_not_a_pass(
    capsys: pytest.CaptureFixture[str],
) -> None:
    """#1507: an unported rule has no row and no UNKNOWN row; the text never says "all pass"."""
    document = json.loads(frame(Status.PASS))
    document["status"] = "UNKNOWN"
    reason = "unsupported: rule kind SymbolPlacement: the slice of its family ports it"
    document["unsupported"]["rules"] = {"PROTOCOLS-IN-SERVICE": reason}
    document["gaps"] = [
        {"kind": "rule_kind_not_ported", "subject": "PROTOCOLS-IN-SERVICE", "reason": reason}
    ]
    document["verification"] = result(
        "UNKNOWN",
        {"PASS": 1},
        rules=document["verification"]["rules"],
        gaps_count=1,
        gaps=[gap("PROTOCOLS-IN-SERVICE", "rule_kind_not_ported", reason, source="contract")],
    )
    done, text = _run(document, ["validate", "--text"], capsys)
    assert done == 3 and "all 1 rules pass" not in text.splitlines()[0]
    assert "ArchKeel verification: [UNKNOWN]" in text
    assert "PROTOCOLS-IN-SERVICE" in text and "rule kind that the core does not decide yet" in text


def test_system_invalid_contract_refusal_unwraps_core_envelope_and_provenance_keeps_ad_name(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    root = contract_project(
        tmp_path / "sys",
        "python",
        {"src/app/__init__.py": "", "src/app/a/__init__.py": ""},
        nodes={"src/app/a": node("a")},
    )
    monkeypatch.undo()
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)

    # 1. Invalid provenance path named `AD-001` must stay visible in --text, never stripped to `:`.
    doc = json.loads((root / ".archkeel.json").read_text(encoding="utf-8"))
    doc["rules"] = [
        {
            "id": "CYCLES",
            "kind": "no_component_cycles",
            "rationale": "No cycles.",
            "provenance": ["AD-001"],
            "decided_by": "architect",
        }
    ]
    (root / ".archkeel.json").write_text(json.dumps(doc), encoding="utf-8")
    assert core_only.run(["validate", "--root", str(root), "--text"]) == 3
    prov_text = capsys.readouterr().out
    assert "provenance files AD-001:" in prov_text, prov_text
    assert "provenance files :" not in prov_text, prov_text

    # 2. `--system` refusal on invalid contract stays human-readable with no JSON envelope.
    (root / ".archkeel.json").write_text("{ broken", encoding="utf-8")
    assert core_only.run(["validate", "--root", str(root), "--system", "--json"]) == 2
    refused_json = json.loads(capsys.readouterr().out)
    message = refused_json["refusal"]["message"]
    assert "archkeel-core-refusal-1" not in message, message
    assert (
        message.startswith("system: ")
        and "directory contract:" in message
        and "invalid JSON" in message
    ), message
    assert core_only.run(["validate", "--root", str(root), "--system", "--text"]) == 2
    refused_text = capsys.readouterr().out
    assert "archkeel-core-refusal-1" not in refused_text, refused_text
    assert "invalid JSON" in refused_text, refused_text
