# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""CLI end-to-end checks for optional `archkeel.toml` resolution and strict refusals."""

from __future__ import annotations

import json
import subprocess
from pathlib import Path

import pytest

from archkeel.cli import core_only

GIT = ["git", "-c", "user.email=test@example.invalid", "-c", "user.name=Test"]


def _commit(root: Path) -> None:
    for step in (["init", "-q"], ["add", "-A"], ["commit", "-qm", "init"]):
        subprocess.run(
            ["git", *step] if step[0] != "commit" else [*GIT, *step], cwd=root, check=True
        )


def _write_python_project(root: Path, *, with_toml: bool, with_scan: bool) -> None:
    (root / "docs").mkdir(parents=True, exist_ok=True)
    (root / "docs" / "target.md").write_text("# Target\n", encoding="utf-8")
    (root / "src" / "app" / "core").mkdir(parents=True, exist_ok=True)
    (root / "src" / "app" / "__init__.py").write_text("", encoding="utf-8")
    (root / "src" / "app" / "core" / "__init__.py").write_text("", encoding="utf-8")
    (root / "src" / "app" / "core" / "mod.py").write_text(
        "def run() -> int:\n    return 1\n", encoding="utf-8"
    )
    (root / "pyproject.toml").write_text(
        '[project]\nname = "app"\nversion = "0.1.0"\n', encoding="utf-8"
    )
    contract: dict[str, object] = {
        "schema": "archkeel-contract-6",
        "id": "app",
        "responsibilities": ["Own app."],
        "rules": [
            {
                "id": "REQUIRES",
                "kind": "complete_requires",
                "rationale": "Only granted imports.",
                "provenance": ["docs/target.md"],
                "decided_by": "architect",
            },
            {
                "id": "CYCLES",
                "kind": "no_component_cycles",
                "rationale": "No cycles.",
                "provenance": ["docs/target.md"],
                "decided_by": "architect",
            },
        ],
    }
    if with_scan:
        contract["scan"] = {"language": "python", "roots": ["src"], "namespace": "app"}
    (root / ".archkeel.json").write_text(json.dumps(contract), encoding="utf-8")
    (root / "src" / "app" / "core" / ".archkeel.json").write_text(
        json.dumps(
            {
                "schema": "archkeel-contract-6",
                "id": "core",
                "responsibilities": ["Own core."],
            }
        ),
        encoding="utf-8",
    )
    if with_toml:
        (root / "archkeel.toml").write_text(
            '[scan]\nlanguage = "python"\nroots = ["src"]\nnamespace = "app"\n',
            encoding="utf-8",
        )
    _commit(root)


def _run_cli(
    argv: list[str],
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> tuple[int, dict[str, object]]:
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    code = core_only.run(argv)
    out = capsys.readouterr().out
    return code, json.loads(out)


def test_validate_without_archkeel_toml_matches_explicit_toml(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    _write_python_project(tmp_path, with_toml=True, with_scan=True)
    code_explicit, doc_explicit = _run_cli(
        ["validate", "--root", str(tmp_path), "--json"], release_core, monkeypatch, capsys
    )
    assert code_explicit == 0, doc_explicit

    (tmp_path / "archkeel.toml").unlink()
    code_optional, doc_optional = _run_cli(
        ["validate", "--root", str(tmp_path), "--json"], release_core, monkeypatch, capsys
    )
    assert code_optional == 0, doc_optional
    assert doc_optional["status"] == doc_explicit["status"] == "PASS"
    assert (
        doc_optional["frame"]["self_test"]["collect"]["request"]["scope"]  # type: ignore[index]
        == doc_explicit["frame"]["self_test"]["collect"]["request"]["scope"]  # type: ignore[index]
    )


def test_validate_without_archkeel_toml_from_manifest_and_multipart_system(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    single = tmp_path / "single"
    _write_python_project(single, with_toml=False, with_scan=False)
    code, doc = _run_cli(
        ["validate", "--root", str(single), "--json"], release_core, monkeypatch, capsys
    )
    assert code == 0, doc
    assert doc["status"] == "PASS"

    multi = tmp_path / "multi"
    (multi / "docs").mkdir(parents=True)
    (multi / "docs" / "target.md").write_text("# Target\n", encoding="utf-8")
    (multi / ".archkeel.json").write_text(
        json.dumps(
            {
                "schema": "archkeel-contract-6",
                "id": "shop",
                "responsibilities": ["Hold parts."],
                "rules": [
                    {
                        "id": "REQUIRES",
                        "kind": "complete_requires",
                        "rationale": "Granted only.",
                        "provenance": ["docs/target.md"],
                        "decided_by": "architect",
                    },
                    {
                        "id": "CYCLES",
                        "kind": "no_component_cycles",
                        "rationale": "Acyclic.",
                        "provenance": ["docs/target.md"],
                        "decided_by": "architect",
                    },
                ],
            }
        ),
        encoding="utf-8",
    )
    for part, pkg, code_body, extra in [
        ("alpha", "a", "def run() -> int:\n    return 1\n", {"modules": ["a.x"]}),
        (
            "beta",
            "b",
            "import a.x\n\ndef go() -> int:\n    return a.x.run()\n",
            {
                "requires": [
                    {
                        "component": "alpha",
                        "rationale": "Call alpha.",
                        "through": [],
                        "modules": ["a.x"],
                    }
                ]
            },
        ),
    ]:
        (multi / part / pkg).mkdir(parents=True)
        (multi / part / "pyproject.toml").write_text(
            f'[project]\nname = "{pkg}"\n', encoding="utf-8"
        )
        (multi / part / pkg / "__init__.py").write_text("", encoding="utf-8")
        mod = "x.py" if pkg == "a" else "y.py"
        (multi / part / pkg / mod).write_text(code_body, encoding="utf-8")
        node = {
            "schema": "archkeel-contract-6",
            "id": part,
            "responsibilities": [f"Own {part}."],
            **extra,
        }
        (multi / part / ".archkeel.json").write_text(json.dumps(node), encoding="utf-8")
    _commit(multi)

    sys_code, sys_doc = _run_cli(
        ["validate", "--root", str(multi), "--system", "--json"], release_core, monkeypatch, capsys
    )
    assert sys_code == 0, sys_doc
    assert sys_doc["status"] == "PASS"


def test_explicit_missing_invalid_or_ambiguous_config_is_strictly_refused(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    _write_python_project(tmp_path, with_toml=False, with_scan=False)

    # 1. Explicit missing --config MUST refuse (never fall back to manifest defaults).
    code_missing, doc_missing = _run_cli(
        ["validate", "--root", str(tmp_path), "--config", "missing.toml", "--json"],
        release_core,
        monkeypatch,
        capsys,
    )
    assert code_missing == 2, doc_missing
    assert "missing.toml" in str(doc_missing["refusal"])

    # 2. Invalid archkeel.toml MUST refuse (never fall back to defaults).
    (tmp_path / "archkeel.toml").write_text("[scan\nbroken = [\n", encoding="utf-8")
    code_invalid, doc_invalid = _run_cli(
        ["validate", "--root", str(tmp_path), "--json"], release_core, monkeypatch, capsys
    )
    assert code_invalid == 2, doc_invalid
    assert "invalid archkeel.toml" in str(doc_invalid["refusal"])

    # 3. Ambiguous multi-language project without archkeel.toml or scan MUST refuse.
    (tmp_path / "archkeel.toml").unlink()
    (tmp_path / "Cargo.toml").write_text(
        '[package]\nname = "app"\nversion = "0.1.0"\n', encoding="utf-8"
    )
    code_ambig, doc_ambig = _run_cli(
        ["validate", "--root", str(tmp_path), "--json"], release_core, monkeypatch, capsys
    )
    assert code_ambig == 2, doc_ambig
    assert "ambiguous project layout" in str(doc_ambig["refusal"])


def test_zero_toml_run_omits_phantom_config_path_while_present_toml_reports_it(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    _write_python_project(tmp_path, with_toml=True, with_scan=True)
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)

    # Positive control: existing archkeel.toml is reported in both JSON and text.
    code_json, doc_with = _run_cli(
        ["validate", "--root", str(tmp_path), "--json"], release_core, monkeypatch, capsys
    )
    assert code_json == 0, doc_with
    assert doc_with["config"] == str((tmp_path / "archkeel.toml").resolve())
    assert core_only.run(["validate", "--root", str(tmp_path), "--text"]) == 0
    text_with = capsys.readouterr().out
    assert "archkeel.toml" in text_with.splitlines()[0], text_with

    # Negative control: without archkeel.toml, no phantom archkeel.toml path appears anywhere.
    (tmp_path / "archkeel.toml").unlink()
    code_no_toml, doc_without = _run_cli(
        ["validate", "--root", str(tmp_path), "--json"], release_core, monkeypatch, capsys
    )
    assert code_no_toml == 0, doc_without
    assert doc_without["config"] is None
    assert core_only.run(["validate", "--root", str(tmp_path), "--text"]) == 0
    text_without = capsys.readouterr().out
    assert " · root " in text_without.splitlines()[0], text_without
    assert "archkeel.toml" not in text_without, text_without
