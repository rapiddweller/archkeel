# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The door verdict and the frame verdict have different proof obligations."""

from pathlib import Path
from typing import Any

import pytest
from test_cli_native_python_imports import BASE, command, project, rows, rules, verdict

WINDOWS = "WINDOWS-ACCEPTED"


def _project(root: Path, source: str, **fixture: Any) -> Path:
    tree = project(root, {**BASE, "src/app/client.py": source}, **fixture)
    assert (tree / "src/app/client/__init__.py").is_file()  # a component file is a package
    return tree


def test_table_driven_import_is_a_window_at_the_call(release_core: Path, tmp_path: Path):
    source = (
        "from importlib import import_module\n"
        "T = {'service': 'app.service'}\n"
        "def __getattr__(name):\n"
        "    return import_module(T[name])\n"
    )
    root = _project(tmp_path, source)
    frame = verdict(release_core, root)["frame"]
    assert frame["rules"][WINDOWS][1] == "FAIL"
    assert any(
        "dynamic_import" in window["cause"]
        and any(frame["locations"][site]["line"] == 4 for site in window["evidence"])
        for window in frame["windows"][WINDOWS]
    )


@pytest.mark.parametrize("violation", [False, True])
def test_open_loader_and_written_import(release_core: Path, tmp_path: Path, violation: bool):
    written = "import app.service\n" if violation else "import os\n"
    source = written + "def load(name):\n    return __import__(name)\n"
    compile(source, "client.py", "exec")
    root = _project(tmp_path, source)
    result = verdict(release_core, root)
    frame = result["frame"]
    assert rows(result)["FORBID"] == ("FAIL" if violation else "PASS")
    assert rows(result)[WINDOWS] == "FAIL"
    assert result["exit_code"] == 1
    assert frame["status"] == "FAIL"
    [window] = frame["windows"][WINDOWS]
    assert window["diagnosis"] == "runtime_selection"
    assert frame["rule_windows"]["FORBID"] == {"count": 1, "ids": [window["id"]]}
    [site] = window["evidence"]
    assert frame["violations"][WINDOWS] == 1
    [detail] = frame["details"][WINDOWS]
    assert detail["source"] == window["id"] and detail["evidence"] == window["evidence"]
    assert frame["locations"][site]["path"] == "src/app/client/__init__.py"
    assert frame["locations"][site]["line"] == 3
    assert window["cause"] and window["action"]
    if not violation:
        text = command(release_core, root, "--text").stdout
        assert "FORBID: windows: 1, open: 1" in text
        assert "src/app/client/__init__.py:3" in text
        assert "Diagnosis: runtime_selection" in text
        line = next(line for line in text.splitlines() if window["cause"] in line)
        assert "src/app/client/__init__.py:3" in line
        assert "Diagnosis: runtime_selection" in line
        assert "Make it a door:" in line
        assert "approve it in the contract with a reason" in line


def test_missing_input_does_not_pass_the_door(release_core: Path, tmp_path: Path):
    root = _project(tmp_path, "import app.missing\n")
    result = verdict(release_core, root)
    assert rows(result)["FORBID"] == "UNKNOWN"
    assert result["exit_code"] == 3
    assert result["frame"]["windows"][WINDOWS] == []
    assert "FORBID" not in result["frame"].get("rule_windows", {})


def test_a_window_does_not_displace_a_missing_input(release_core: Path, tmp_path: Path):
    root = _project(tmp_path, "import app.missing\ndef load(name):\n    return __import__(name)\n")
    result = verdict(release_core, root)
    frame = result["frame"]
    assert rows(result)["FORBID"] == "UNKNOWN"
    assert rows(result)[WINDOWS] == "FAIL"
    assert "the code of every module" in frame["explained"]["FORBID"]
    assert frame["rule_windows"]["FORBID"]["count"] == 1
    assert result["exit_code"] == 1
    blockers = frame["explain"]["blockers"]
    [unresolved] = [row for row in blockers if row["kind"] == "unresolved_import"]
    [missing] = [row for row in frame["collection_gaps"] if "app.missing" in row["reason"]]
    assert unresolved["evidence"] == missing["evidence"]
    assert unresolved["id"] != missing["id"]
    assert "FORBID" in unresolved["rules"]
    assert "CYCLES" in unresolved["rules"]
    assert "ASSIGN" not in unresolved["rules"]
    [original] = frame["windows"][WINDOWS]
    assert original["id"] == frame["rule_windows"]["FORBID"]["ids"][0]
    assert original["diagnosis"] == "runtime_selection"
    assert (
        original["action"] == "Make it a door: replace the runtime effect with written structure. "
        "Or approve it in the contract with a reason."
    )
    [cite] = missing["evidence"]
    assert {"path": "src/app/client/__init__.py", "line": 1}.items() <= (
        frame["locations"][cite].items()
    )
    assert any(
        row["rule"] == "FORBID" and row["guidance"] == original["action"]
        for row in frame["verification"]["unknown"]
    )
    assert any(
        row["id"] == missing["id"]
        and "FORBID" in row.get("affected_rules", [])
        and "CYCLES" in row.get("affected_rules", [])
        and "ASSIGN" not in row.get("affected_rules", [])
        for row in frame["verification"]["gaps"]
    )


def test_no_open_window_passes(release_core: Path, tmp_path: Path):
    # The default FORBID rule contradicts the grant of `client` to `service`: that hygiene gap keeps
    # the whole verdict UNKNOWN, so this test names only the rules that do not contradict.
    root = _project(tmp_path, "import os\n", contract_rules=rules()[1:])
    result = verdict(release_core, root)
    assert rows(result)[WINDOWS] == "PASS"
    assert result["frame"]["windows"][WINDOWS] == []
    assert result["exit_code"] == 0
    row = next(row for row in result["rule_verdicts"] if row["rule"] == WINDOWS)
    assert row["label"] == "PASS" and row["premise_ids"] == []


def test_unread_source_keeps_an_empty_inventory_unknown(release_core: Path, tmp_path: Path):
    root = _project(tmp_path, "def broken(:\n")
    result = verdict(release_core, root)
    frame = result["frame"]
    assert frame["windows"][WINDOWS] == []
    assert frame["window_inventory"][WINDOWS]["complete"] is False
    assert rows(result)[WINDOWS] == "UNKNOWN"
