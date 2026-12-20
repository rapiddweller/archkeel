# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Owner Python Scope and member-access controls modeled on DATAMIMIC CE layout."""

from __future__ import annotations

import contextlib
import io
import json
import subprocess
from pathlib import Path
from typing import Any

import pytest

from archkeel.cli import core_only, init_discovery
from archkeel.cli.init_discovery import NODE

GIT = ["git", "-c", "user.email=t@example.invalid", "-c", "user.name=Test"]


def _commit(repo: Path) -> Path:
    for step in (["init", "-q"], ["add", "-A"], ["commit", "-qm", "init"]):
        subprocess.run(
            ["git", *step] if step[0] != "commit" else [*GIT, *step],
            cwd=repo,
            check=True,
        )
    return repo


def _write(root: Path, files: dict[str, str]) -> Path:
    for rel, text in files.items():
        target = root / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text, encoding="utf-8")
    return root


def _cli(binary: Path, monkeypatch: pytest.MonkeyPatch, *argv: str) -> tuple[int, dict[str, Any]]:
    monkeypatch.setattr(core_only, "locate_core", lambda: binary)
    monkeypatch.setattr(init_discovery, "locate_core", lambda: binary)
    out = io.StringIO()
    with contextlib.redirect_stdout(out), contextlib.redirect_stderr(io.StringIO()):
        code = core_only.run([*argv, "--json"])
    return code, json.loads(out.getvalue())


def _rule_status(doc: dict[str, Any], rule_id: str) -> str:
    return str(doc["frame"]["rules"][rule_id][1])


def _datamimic_like_tree(root: Path, *, extra_files: dict[str, str] | None = None) -> Path:
    files: dict[str, str] = {
        "pyproject.toml": (
            '[project]\nname = "datamimic-ce"\nversion = "0.1.0"\nrequires-python = ">=3.11"\n'
            '[tool.setuptools.packages.find]\nwhere = ["."]\ninclude = ["datamimic_ce*"]\n'
            'exclude = ["tests_ce"]\nnamespaces = true\n'
        ),
        "datamimic_ce/__init__.py": "",
        "datamimic_ce/engine/__init__.py": "",
        "datamimic_ce/engine/test_result_exporter.py": (
            "from datamimic_ce.interfaces.data_mimic_test import TestRunner\n\n"
            "def export_summary(runner: TestRunner) -> str:\n"
            "    return runner.summary()\n"
        ),
        "datamimic_ce/interfaces/__init__.py": "",
        "datamimic_ce/interfaces/data_mimic_test.py": (
            "import json\n\n"
            "class TestRunner:\n"
            "    label: str = 'ce'\n\n"
            "    def summary(self) -> str:\n"
            "        return json.dumps({'label': self.label, 'count': len(self.label)})\n\n"
            "    def internal_reset(self) -> None:\n"
            "        pass\n"
        ),
        "datamimic_ce/interfaces/_secret.py": "def hidden_hook() -> int:\n    return 7\n",
        "tests_ce/conftest.py": (
            "import sys\nfrom pathlib import Path\n"
            "sys.path.insert(0, str(Path(__file__).resolve().parents[1]))\n"
        ),
    }
    if extra_files:
        files.update(extra_files)
    _write(root, files)
    return _commit(root)


def _write_datamimic_contract(root: Path, *, exclude: list[str], members: list[str]) -> None:
    root_node: dict[str, Any] = {
        "schema": "archkeel-contract-6",
        "id": "datamimic-ce",
        "responsibilities": ["Generate synthetic test data."],
        "rules": [
            {
                "id": "REQUIRES-COMPLETE",
                "kind": "complete_requires",
                "rationale": "Every cross-component dependency and member use must be declared.",
                "provenance": ["docs/architecture.md"],
                "decided_by": "architect",
            },
            {
                "id": "INTERFACE-BOUNDARY",
                "kind": "interface_boundary",
                "rationale": "Only published component surfaces may be imported.",
                "provenance": ["docs/architecture.md"],
                "decided_by": "architect",
            },
        ],
    }
    if exclude:
        root_node["scan"] = {"exclude": exclude}

    engine_node = {
        "schema": "archkeel-contract-6",
        "id": "engine",
        "responsibilities": ["Export execution diagnostics."],
        "requires": [
            {
                "component": "interfaces",
                "rationale": "Exporters summarize TestRunner execution results.",
                "through": [],
                "uses": [{"type": "TestRunner", "members": members}],
            }
        ],
    }
    interfaces_node = {
        "schema": "archkeel-contract-6",
        "id": "interfaces",
        "responsibilities": ["Expose test execution runner interface."],
        "types": [
            {
                "kind": "opaque",
                "name": "TestRunner",
                "binding": "datamimic_ce.interfaces.data_mimic_test:TestRunner",
                "methods": [{"name": "summary"}, {"name": "internal_reset"}],
            }
        ],
    }
    _write(
        root,
        {
            "docs/architecture.md": "# Architecture\n",
            "archkeel.toml": (
                '[scan]\nlanguage = "python"\n'
                'roots = ["datamimic_ce"]\nnamespace = "datamimic_ce"\n'
            ),
            NODE: json.dumps(root_node, indent=2),
            f"datamimic_ce/engine/{NODE}": json.dumps(engine_node, indent=2),
            f"datamimic_ce/interfaces/{NODE}": json.dumps(interfaces_node, indent=2),
        },
    )
    _commit(root)


def test_init_keeps_production_test_named_modules_and_omits_exclude_test_sources(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    repo = _datamimic_like_tree(tmp_path / "dm")
    code, init_doc = _cli(release_core, monkeypatch, "init", "--root", str(repo))
    assert code == 0, init_doc
    config_text = (repo / "archkeel.toml").read_text(encoding="utf-8")
    assert "exclude_test_sources = true" not in config_text

    # Add explicit `scan.exclude = ["tests_ce"]`; test-named production files stay selected.
    root_node = json.loads((repo / NODE).read_text(encoding="utf-8"))
    root_node["scan"] = {"exclude": ["tests_ce"]}
    (repo / NODE).write_text(json.dumps(root_node, indent=2), encoding="utf-8")
    _commit(repo)

    code, doc = _cli(release_core, monkeypatch, "validate", "--root", str(repo))
    assert code in (0, 1, 3), doc
    selected = doc["frame"]["coverage"][0]["selected_files"]
    assert "datamimic_ce/engine/test_result_exporter.py" in selected
    assert "datamimic_ce/interfaces/data_mimic_test.py" in selected
    assert not doc["frame"].get("excluded_sources")


def test_scan_exclude_positive_and_negative_outside_controls_and_member_pass(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    # 1. Positive control: `tests_ce` excluded via `scan.exclude` -> no outside hold; valid -> PASS.
    repo_ok = _datamimic_like_tree(tmp_path / "ok")
    _write_datamimic_contract(repo_ok, exclude=["tests_ce"], members=["summary"])
    code, doc_ok = _cli(release_core, monkeypatch, "validate", "--root", str(repo_ok))
    assert code in (0, 3), doc_ok
    assert _rule_status(doc_ok, "REQUIRES-COMPLETE") == "PASS"
    assert _rule_status(doc_ok, "INTERFACE-BOUNDARY") == "PASS"
    assert doc_ok["frame"].get("measures") is not None
    assert not doc_ok["frame"].get("rule_holds")
    assert not any(
        "tests_ce" in json.dumps(gap) or "outside_file_withholds_symbols" in json.dumps(gap)
        for gap in doc_ok["frame"].get("collection_gaps", [])
    ), doc_ok["frame"].get("collection_gaps")
    selected = doc_ok["frame"]["coverage"][0]["selected_files"]
    assert "datamimic_ce/engine/test_result_exporter.py" in selected
    assert "datamimic_ce/interfaces/data_mimic_test.py" in selected

    # 2. Negative control (no blanket `tests_*` heuristic): omitting `scan.exclude` lets
    #    `tests_ce/conftest.py` (`sys.path.insert`) trigger `outside_file_withholds_symbols`.
    repo_no_excl = _datamimic_like_tree(tmp_path / "no_excl")
    _write_datamimic_contract(repo_no_excl, exclude=[], members=["summary"])
    code, doc_no_excl = _cli(release_core, monkeypatch, "validate", "--root", str(repo_no_excl))
    assert code == 3, doc_no_excl
    assert _rule_status(doc_no_excl, "REQUIRES-COMPLETE") == "UNKNOWN"
    assert any(
        "outside_file_withholds_symbols" in gap.get("reason", "")
        and "tests_ce/conftest.py" in gap.get("reason", "")
        for gap in doc_no_excl["frame"].get("collection_gaps", [])
    ), doc_no_excl["frame"].get("collection_gaps")

    # 3. Negative control: non-excluded `scripts/bootstrap.py` mutating `sys.path` holds UNKNOWN.
    repo_script = _datamimic_like_tree(
        tmp_path / "script",
        extra_files={"scripts/bootstrap.py": "import sys\nsys.path.insert(0, '.')\n"},
    )
    _write_datamimic_contract(repo_script, exclude=["tests_ce"], members=["summary"])
    code, doc_script = _cli(release_core, monkeypatch, "validate", "--root", str(repo_script))
    assert code == 3, doc_script
    assert _rule_status(doc_script, "REQUIRES-COMPLETE") == "UNKNOWN"
    assert any(
        "outside_file_withholds_symbols" in gap.get("reason", "")
        and "scripts/bootstrap.py" in gap.get("reason", "")
        for gap in doc_script["frame"].get("collection_gaps", [])
    ), doc_script["frame"].get("collection_gaps")


def test_member_unauthorized_internal_import_and_unresolved_controls(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    # 1. Unauthorized member access (`summary` omitted from `members`) -> REQUIRES-COMPLETE FAIL.
    repo_bad_member = _datamimic_like_tree(tmp_path / "bad_member")
    _write_datamimic_contract(repo_bad_member, exclude=["tests_ce"], members=["internal_reset"])
    code, doc_member = _cli(release_core, monkeypatch, "validate", "--root", str(repo_bad_member))
    assert code == 1, doc_member
    assert _rule_status(doc_member, "REQUIRES-COMPLETE") == "FAIL"
    assert any(
        d["target"] == "datamimic_ce.interfaces.data_mimic_test:uses:TestRunner.summary"
        for d in doc_member["frame"]["details"]["REQUIRES-COMPLETE"]
    ), doc_member["frame"]["details"]

    # 2. Unauthorized internal import (`_secret.hidden_hook`) -> INTERFACE-BOUNDARY & REQUIRES FAIL.
    repo_internal = _datamimic_like_tree(
        tmp_path / "internal_import",
        extra_files={
            "datamimic_ce/engine/test_result_exporter.py": (
                "from datamimic_ce.interfaces.data_mimic_test import TestRunner\n"
                "from datamimic_ce.interfaces._secret import hidden_hook\n\n"
                "def export_summary(runner: TestRunner) -> int:\n"
                "    _ = runner.summary()\n"
                "    return hidden_hook()\n"
            )
        },
    )
    _write_datamimic_contract(repo_internal, exclude=["tests_ce"], members=["summary"])
    code, doc_int = _cli(release_core, monkeypatch, "validate", "--root", str(repo_internal))
    assert code == 1, doc_int
    assert _rule_status(doc_int, "INTERFACE-BOUNDARY") == "FAIL"
    assert _rule_status(doc_int, "REQUIRES-COMPLETE") == "FAIL"

    # 3. Missing receiver evidence (`untyped.summary()`) -> REQUIRES-COMPLETE UNKNOWN.
    repo_unk = _datamimic_like_tree(
        tmp_path / "unknown_recv",
        extra_files={
            "datamimic_ce/engine/test_result_exporter.py": (
                "def export_summary(runner) -> str:\n    return runner.summary()\n"
            )
        },
    )
    _write_datamimic_contract(repo_unk, exclude=["tests_ce"], members=["summary"])
    code, doc_unk = _cli(release_core, monkeypatch, "validate", "--root", str(repo_unk))
    assert code == 3, doc_unk
    assert _rule_status(doc_unk, "REQUIRES-COMPLETE") == "UNKNOWN"

    # 4. Undeclared/dynamic attribute reads (`runner._secret`, `self._secret`) stay Unresolved.
    repo_dyn = _datamimic_like_tree(
        tmp_path / "dynamic_attr",
        extra_files={
            "datamimic_ce/engine/test_result_exporter.py": (
                "from datamimic_ce.interfaces.data_mimic_test import TestRunner\n\n"
                "class LocalReader:\n"
                "    def peek(self) -> object:\n"
                "        return self._secret\n\n"
                "def read_secret(runner: TestRunner) -> object:\n"
                "    return runner._secret\n"
            )
        },
    )
    _write_datamimic_contract(repo_dyn, exclude=["tests_ce"], members=["summary"])
    code, doc_dyn = _cli(release_core, monkeypatch, "validate", "--root", str(repo_dyn))
    assert code == 3, doc_dyn
    assert _rule_status(doc_dyn, "REQUIRES-COMPLETE") == "UNKNOWN"

    # 5. `@staticmethod` explicit parameter annotation resolves `runner.summary()` cleanly,
    #    catching unauthorized member use as FAIL and preserving `frame.measures` on PASS.
    static_src = {
        "datamimic_ce/engine/test_result_exporter.py": (
            "from datamimic_ce.interfaces.data_mimic_test import TestRunner\n\n"
            "class Exporter:\n"
            "    @staticmethod\n"
            "    def check(runner: TestRunner) -> str:\n"
            "        return runner.summary()\n"
        )
    }
    repo_static_fail = _datamimic_like_tree(tmp_path / "static_fail", extra_files=static_src)
    _write_datamimic_contract(repo_static_fail, exclude=["tests_ce"], members=["internal_reset"])
    code, doc_sf = _cli(release_core, monkeypatch, "validate", "--root", str(repo_static_fail))
    assert code == 1, doc_sf
    assert _rule_status(doc_sf, "REQUIRES-COMPLETE") == "FAIL"

    repo_static_ok = _datamimic_like_tree(tmp_path / "static_ok", extra_files=static_src)
    _write_datamimic_contract(repo_static_ok, exclude=["tests_ce"], members=["summary"])
    code, doc_so = _cli(release_core, monkeypatch, "validate", "--root", str(repo_static_ok))
    assert code in (0, 3), doc_so
    assert _rule_status(doc_so, "REQUIRES-COMPLETE") == "PASS"
    assert _rule_status(doc_so, "INTERFACE-BOUNDARY") == "PASS"
    assert not doc_so["frame"].get("rule_holds")
    assert doc_so["frame"].get("measures") is not None


_IMPORTED_TEST_NAMED_MODULE = {
    "datamimic_ce/engine/session.py": (
        "from datamimic_ce.engine.test_result_exporter import export_summary\n\n"
        "def close() -> int:\n"
        "    return export_summary()\n"
    ),
    "datamimic_ce/engine/test_result_exporter.py": (
        "from datamimic_ce.interfaces._secret import hidden_hook\n\n"
        "def export_summary() -> int:\n"
        "    return hidden_hook()\n"
    ),
}


def test_declared_test_sources_keep_an_imported_test_named_module_and_its_violation(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    repo = _datamimic_like_tree(tmp_path / "declared", extra_files=_IMPORTED_TEST_NAMED_MODULE)
    _write_datamimic_contract(repo, exclude=["tests_ce"], members=["summary"])
    code, doc = _cli(release_core, monkeypatch, "validate", "--root", str(repo))
    assert code == 1, doc
    assert _rule_status(doc, "INTERFACE-BOUNDARY") == "FAIL"
    violations = [
        (item["source"], item["target"]) for item in doc["frame"]["details"]["INTERFACE-BOUNDARY"]
    ]
    assert (
        "datamimic_ce.engine.test_result_exporter",
        "datamimic_ce.interfaces._secret:hidden_hook",
    ) in violations, violations


def test_an_undeclared_test_named_module_holds_its_importer_and_names_the_remedy(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    repo = _datamimic_like_tree(tmp_path / "undeclared", extra_files=_IMPORTED_TEST_NAMED_MODULE)
    # Without the conftest, the excluded test source is the only cause of the hold.
    (repo / "tests_ce/conftest.py").unlink()
    _write_datamimic_contract(repo, exclude=[], members=["summary"])
    code, doc = _cli(release_core, monkeypatch, "validate", "--root", str(repo))
    assert code == 3, doc
    assert _rule_status(doc, "INTERFACE-BOUNDARY") == "UNKNOWN"
    reasons = [gap["reason"] for gap in doc["frame"]["verification"]["gaps"]]
    assert (
        "datamimic_ce.engine.session imports datamimic_ce.engine.test_result_exporter, "
        "an excluded test source. If datamimic_ce.engine.test_result_exporter is production "
        "code, declare your test sources in scan.exclude. See excluded_sources for the "
        "excluded files."
    ) in reasons, reasons
    excluded = doc["frame"]["excluded_sources"]
    assert "datamimic_ce/engine/test_result_exporter.py" in excluded, excluded
    assert not any("outside_file_withholds_symbols" in reason for reason in reasons), reasons
