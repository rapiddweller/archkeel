# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The fixed runtime load rule reads a site even when no dependency rule forbids its edge."""

import json
from pathlib import Path

import pytest
from core_support import runtime_status
from test_cli_native_python_imports import BASE, command, project, rows, verdict
from test_cli_python_trojan_horse_reach import declaration
from v6_projects import replace_once

from archkeel.cli import core_only
from archkeel.cli.core_arguments import Options
from archkeel.cli.core_binding import ProjectRoot
from archkeel.cli.core_frame import CoreCommand, RuleStatus

FIXED = "FIXED-RUNTIME-LOAD"


@pytest.mark.parametrize(
    ("source", "target", "line"),
    [
        ("import importlib\nimportlib.import_module('app')\n", "app", 2),
        ("__import__('app.client')\n", "app.client", 1),
        ("def load():\n    return __import__('app')\n", "app", 2),
        ("import importlib\nimportlib.import_module('.service', 'app')\n", "app.service", 2),
        ("import importlib\nimportlib.import_module('.', package='app')\n", "app", 2),
        ("import importlib as il\nil.import_module('app')\n", "app", 2),
        ("from importlib import import_module\nimport_module('app')\n", "app", 2),
        ("from importlib import import_module as load\nload('app')\n", "app", 2),
        ("import builtins as b\nb.__import__('app')\n", "app", 2),
        ("from builtins import __import__ as load\nload('app')\n", "app", 2),
        # A constant f-string and a keyword argument are written targets (AD-1770).
        ("import importlib\nimportlib.import_module(f'app')\n", "app", 2),
        ("import importlib\nimportlib.import_module(name='app')\n", "app", 2),
    ],
)
def test_fixed_python_target(release_core: Path, tmp_path: Path, source, target, line):
    root = project(tmp_path, {**BASE, "src/app/client.py": source}, contract_rules=[])
    result = verdict(release_core, root)
    report = verdict(release_core, root, "report", "--topology")
    frame = result["frame"]
    assert result["exit_code"] == 1
    assert rows(result)[FIXED] == "FAIL"
    [detail] = frame["details"][FIXED]
    assert detail["target"] == target
    assert detail["cause"] == "write a plain import"
    [evidence] = detail["evidence"]
    assert frame["locations"][evidence]["line"] == line
    if target != "app.client":
        assert any(
            edge["source"] == "app.client" and edge["target"] == target
            for edge in report["frame"]["topology"]["edges"]
        )


def test_fixed_load_in_empty_namespace(release_core: Path, tmp_path: Path):
    root = project(tmp_path, {**BASE, "src/app/client.py": "__import__('app')\n"})
    config = root / "archkeel.toml"
    config.write_text(config.read_text().replace('namespace = "app"', 'namespace = ""'))
    assert rows(verdict(release_core, root))[FIXED] == "FAIL"


def test_fixed_load_with_an_unresolved_import(release_core: Path, tmp_path: Path):
    source = "__import__('app.missing')\n"
    root = project(tmp_path, {**BASE, "src/app/client.py": source})
    result = verdict(release_core, root)
    assert rows(result)[FIXED] == "FAIL"
    [detail] = result["frame"]["details"][FIXED]
    assert detail["target"] == "app.missing"
    assert "project_module_not_found" in json.dumps(result["frame"]["collection_gaps"])


@pytest.mark.parametrize(
    ("source", "line"),
    [
        ("import importlib\nimportlib.import_module(name)\n", 2),
        (
            "import importlib\ndef load():\n"
            "    name = 'app'\n    return importlib.import_module(name)\n",
            4,
        ),
        ("import importlib as il\nil.import_module(name)\n", 2),
        ("from importlib import import_module as load\nload(name)\n", 2),
        ("import importlib\ngetattr(importlib, 'import_module')('app')\n", 2),
        ("def load(name):\n    return __import__(name)\n", 2),
    ],
)
def test_an_open_python_loader_is_listed_as_a_window(
    release_core: Path, tmp_path: Path, source: str, line: int
) -> None:
    root = project(tmp_path, {**BASE, "src/app/client.py": source}, contract_rules=[])
    result = verdict(release_core, root, "report")
    # AD-1800, AD-2260 rule 1: the door row stays PASS. AD-2280: an unapproved window is a
    # FAIL, so the rule that reads it is FAIL through its linked window (`runtime_status`),
    # not UNKNOWN.
    assert rows(result)[FIXED] == "PASS"
    assert runtime_status(result["frame"], FIXED) == "FAIL"
    assert rows(result)["WINDOWS-ACCEPTED"] == "FAIL"
    assert result["exit_code"] == 1
    frame = result["frame"]
    held = set(frame["rule_windows"][FIXED]["ids"])
    sites = {
        (frame["locations"][e]["path"], frame["locations"][e]["line"])
        for window in frame["windows"]["WINDOWS-ACCEPTED"]
        if window["id"] in held
        for e in window["evidence"]
    }
    assert ("src/app/client.py", line) in sites


@pytest.mark.parametrize(
    ("source", "call"),
    [
        ("import builtins as b\nb.__import__ = print\nb.__import__('app')\n", 3),
        ("import builtins\nbuiltins.__import__ = lambda name: 17\n__import__('app')\n", 3),
        ("__builtins__['__import__'] = lambda name: 17\n__import__('app')\n", 2),
    ],
)
def test_a_replaced_import_is_a_window_and_the_written_call_is_still_a_fixed_load(
    release_core: Path, tmp_path: Path, source: str, call: int
) -> None:
    root = project(tmp_path, {**BASE, "src/app/client.py": source}, contract_rules=[])
    result = verdict(release_core, root, "report")
    frame = result["frame"]
    # AD-1770: the written call names `app`: a proven fixed load, FAIL. The replacement is a
    # window (AD-2280).
    assert rows(result)[FIXED] == "FAIL"
    assert rows(result)["WINDOWS-ACCEPTED"] == "FAIL"
    assert result["exit_code"] == 1
    [detail] = frame["details"][FIXED]
    assert detail["target"] == "app"
    assert frame["locations"][detail["evidence"][0]]["line"] == call
    assert frame["windows"]["WINDOWS-ACCEPTED"]


@pytest.mark.parametrize(
    "source",
    [
        "def load(import_module):\n    return import_module('app')\n",
        "def import_module(name):\n    return name\nimport_module('app')\n",
        "class Project:\n    def import_module(self, name): return name\n"
        "Project().import_module('app')\n",
        "__import__ = print\n__import__('app')\n",
        "'import_module'\n",
        "import app.service\n",
    ],
)
def test_spelling_without_a_runtime_loader_does_not_hold_the_row(
    release_core: Path, tmp_path: Path, source: str
) -> None:
    root = project(tmp_path, {**BASE, "src/app/client.py": source}, contract_rules=[])
    assert rows(verdict(release_core, root))[FIXED] == "PASS"


@pytest.mark.parametrize("observed", [False, True])
def test_implicit_explorer_scope_holds_pass_but_keeps_fail(
    release_core: Path, tmp_path: Path, observed: bool
) -> None:
    load = "__import__('app')\n"
    files = {**BASE, "src/app/test_client.py": load}
    if observed:
        files["src/app/client.py"] = load
    root = project(tmp_path, files, contract_rules=[])
    assert rows(verdict(release_core, root))[FIXED] == "FAIL"
    target = ProjectRoot.of(root, None)
    options = Options(
        command=CoreCommand.REPORT, config=target.config, topology=True, explorer=True
    )
    _, frame = core_only._exchange_scan(options, target, release_core, [])
    # AD-1119 (current scope, which supersedes the implicit exclusion) and AD-1770: Explorer
    # includes test sources and gives no implicit hold, so the proven load in `test_client.py`
    # is a FAIL in both cases. This is a stronger verdict than the historical UNKNOWN hold,
    # not a weaker one.
    assert frame.rules[FIXED].status is RuleStatus.FAIL
    assert frame.excluded_sources == ()
    details = {detail.source: detail for detail in frame.details[FIXED]}
    detail = details["app.test_client"]
    assert (detail.target, detail.cause) == ("app", "write a plain import")
    location = frame.locations[detail.evidence[0]]
    assert (location.path, location.line) == ("src/app/test_client.py", 1)
    assert ("app.client" in details) is observed


def test_fixed_load_cannot_be_declared_or_written_to_a_baseline(release_core: Path, tmp_path: Path):
    source = "import importlib\nimportlib.import_module('app')\n"
    root = project(tmp_path, {**BASE, "src/app/client.py": source})
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["schema_version"] = "3.20.0"
    contract["declarations"] = {
        "trojan_horse_reach": [
            declaration(module="app.client", trojan_horse="loader", loads=["app"])
        ]
    }
    path.write_text(json.dumps(contract))
    clean = root / "clean.json"
    client = root / "src/app/client.py"
    client.write_text("import os\n")
    command(release_core, root, "--json", "--write-baseline", clean.name)
    assert clean.is_file()
    client.write_text(source)
    baseline = root / "accept.json"
    result = verdict(release_core, root)
    assert result["exit_code"] == 1
    assert rows(result)[FIXED] == "FAIL"
    assert any(
        gap["kind"] == "trojan_horse_reach.unmatched" and "not applied" in gap["reason"]
        for gap in result["gaps"]
    )
    written = command(release_core, root, "--json", "--write-baseline", baseline.name)
    assert written.returncode == 2
    refused = json.loads(written.stdout)
    assert rows(refused)[FIXED] == "FAIL"
    assert refused["baseline"]["exit_code"] == 1
    assert refused["refusal"]["kind"] == "baseline_not_written"
    assert not baseline.exists()
    compared = verdict(release_core, root, "validate", "--baseline", clean.name)
    assert compared["exit_code"] == 1
    assert compared["baseline"]["state"] == "not_compared"


@pytest.mark.parametrize("replaced", [False, True])
@pytest.mark.parametrize("writes_globals", [False, True])
def test_lazy_table_needs_a_proven_loader(
    release_core: Path, tmp_path: Path, replaced: bool, writes_globals: bool
):
    init = (
        "from importlib import import_module\n"
        "T = {'self_ref': ('app', '.')}\n"
        "def __getattr__(name):\n"
        "    value = T.get(name)\n"
        "    if value is None:\n"
        "        raise AttributeError(name)\n"
        "    return import_module('.', package='app')\n"
    )
    if writes_globals:
        init = init.replace(
            "return import_module('.', package='app')",
            "module = import_module('.', package='app')\n"
            "    globals()[name] = module\n"
            "    return module",
        )
    files = {**BASE, "src/app/__init__.py": init}
    if replaced:
        files["src/app/__init__.py"] = "from app import replacement\n" + init
        files["src/app/replacement.py"] = (
            "import importlib\nimportlib.import_module = lambda *args, **kwargs: 17\n"
        )
    root = project(tmp_path, files)
    result = verdict(release_core, root)
    frame = result["frame"]
    if writes_globals:
        assert any(gap["reason"] == "dynamic_import: globals" for gap in frame["collection_gaps"])
    # D4: the written loader call is a door; each write keeps its own window.
    if replaced:
        assert any(
            window["file"] == "src/app/replacement.py" and window["line"] == 2
            for window in frame["windows"]["WINDOWS-ACCEPTED"]
        )
    if writes_globals:
        assert rows(result)["WINDOWS-ACCEPTED"] == "FAIL"
    [row] = frame["details"][FIXED]
    assert row["source"] == row["target"] == "app"
    assert frame["locations"][row["evidence"][0]]["line"] == (8 if replaced else 7)


@pytest.mark.parametrize(
    ("source", "window"),
    [
        ("def load(__import__):\n    return __import__('app')\n", False),
        ("def load(name):\n    return __import__(name)\n", True),
        (
            "import importlib.util\nimportlib.util.spec_from_file_location('m', 'm.py')\n",
            True,
        ),
    ],
)
def test_unproved_python_targets_do_not_fail(
    release_core: Path, tmp_path: Path, source: str, window: bool
):
    root = project(tmp_path, {**BASE, "src/app/client.py": source})
    result = verdict(release_core, root)
    assert rows(result)[FIXED] != "FAIL"
    if window:
        # AD-1800, AD-2280: the door row is PASS and the open window makes the reading rule FAIL.
        assert rows(result)["FORBID"] == "PASS"
        assert runtime_status(result["frame"], "FORBID") == "FAIL"
        assert rows(result)["WINDOWS-ACCEPTED"] == "FAIL"


@pytest.mark.parametrize(
    ("collision", "broken"),
    [
        (None, False),
        (None, True),
        (FIXED, False),
        (f"{FIXED}/right", False),
        ("WINDOWS-ACCEPTED", False),
        ("WINDOWS-ACCEPTED/right", False),
    ],
)
def test_two_parts_qualify_the_fixed_load_before_explaining_it(
    release_core: Path, tmp_path: Path, collision: str | None, broken: bool
):
    root = project(tmp_path, {**BASE, "src/app/client.py": "__import__('app')\n"})
    config = (root / "archkeel.toml").read_text()
    contract = json.loads((root / "architecture-contract.json").read_text())
    right = root / "second/other"
    right.mkdir(parents=True)
    (right / "__init__.py").write_text("")
    (right / "service.py").write_text("")
    (right / "client.py").write_text("def broken(:\n" if broken else "__import__('other')\n")
    contract = json.loads(json.dumps(contract).replace('"app', '"other'))
    for item in [*contract["components"], *contract["rules"]]:
        item["id"] = "RIGHT-" + item["id"]
    if collision:
        contract["rules"][0]["id"] = collision
    (root / "right.json").write_text(json.dumps(contract))
    right_config = replace_once(config, "architecture-contract.json", "right.json")
    right_config = replace_once(right_config, '"src"', '"second"')
    (root / "right.toml").write_text(replace_once(right_config, '"app"', '"other"'))
    parts = [
        {
            "id": name,
            "title": name,
            "config": config_path,
            "responsibilities": ["Check the source."],
            "forbidden_responsibilities": ["Change the source."],
            "provides": ["The verdict."],
        }
        for name, config_path in (("left", "archkeel.toml"), ("right", "right.toml"))
    ]
    system = {
        "schema_version": "archkeel-system-contract-1",
        "kind": "system",
        "title": "Fixture",
        "parts": parts,
        "interfaces": [],
        "rules": [],
    }
    (root / "system.json").write_text(json.dumps(system))
    if collision:
        done = command(
            release_core, root, "--json", "--topology", "--config", "system.json", verb="report"
        )
        result = json.loads(done.stdout)
        assert done.returncode == result["exit_code"] == 2
        assert result["refusal"]["kind"] == "core_error"
        assert f"id is reserved: {collision}" in result["refusal"]["message"]
        assert "frame" not in result
        return
    result = verdict(release_core, root, "report", "--topology", "--config", "system.json")
    frame = result["frame"]
    for part in frame["system"]["parts"]:
        key = f"{FIXED}/{part['id']}"
        assert key in part["rules"]
        assert key in frame["explain"]["rules"]
        assert key in frame["rule_rationales"]
        if broken and part["id"] == "right":
            assert frame["rules"][key] == ["fixed_runtime_load", "UNKNOWN"]
            holds = frame["explain"]["holds"]
            assert key in holds["rules"]
            assert any(key in gap["rules"] for gap in holds["gaps"])
        else:
            assert frame["rules"][key] == ["fixed_runtime_load", "FAIL"]
            assert frame["details"][key][0]["target"] == (
                "app" if part["id"] == "left" else "other"
            )
    assert FIXED not in json.dumps(frame["explain"]).split('"')
