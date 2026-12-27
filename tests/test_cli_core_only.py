# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The shell loads no Python decision package: the three packages do not exist (AD-432)."""

import importlib
import json
import os
import subprocess
import sys
from pathlib import Path

import pytest
from corpus_support import commit_tree

from archkeel.cli import core_only
from archkeel.exchange.core_frame import RefusalKind

ROOT = Path(__file__).resolve().parents[1]
GUARD = """
import importlib.abc, sys
class Guard(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname == "archkeel.ir" or fullname.startswith("archkeel.ir."):
            raise AssertionError("Python IR imported: " + fullname)
        if fullname == "archkeel.check" or fullname.startswith("archkeel.check."):
            raise AssertionError("Python checker imported: " + fullname)
        if fullname == "archkeel.analyzer" or fullname.startswith("archkeel.analyzer."):
            raise AssertionError("Python collector imported: " + fullname)
        if fullname in ("fastmcp", "mcp"):
            raise AssertionError("MCP transport imported: " + fullname)
sys.meta_path.insert(0, Guard())
from archkeel.cli import main
code = main(sys.argv[1:])
for name in sys.modules:
    assert not any(name == package or name.startswith(package + ".")
                   for package in ("archkeel.ir", "archkeel.check", "archkeel.analyzer")), (
        "forbidden module after command: " + name)
raise SystemExit(code)
"""


UNRELEASED = ("check", "guide", "story", "view")


def shell(*arguments: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [sys.executable, "-c", GUARD, *arguments],
        env={**os.environ, "PYTHONPATH": str(ROOT / "src")},
        capture_output=True,
        text=True,
        check=False,
    )


@pytest.mark.parametrize("package", ["archkeel.ir", "archkeel.check", "archkeel.analyzer"])
def test_a_python_decision_package_cannot_be_imported(package: str) -> None:
    with pytest.raises(ModuleNotFoundError):
        importlib.import_module(package)
    assert not (ROOT / "src" / package.replace(".", "/")).exists()


@pytest.mark.parametrize("switch", [(), ("--core-only",)], ids=["default", "core-only"])
@pytest.mark.parametrize("command", ["validate", "report", *UNRELEASED])
def test_no_command_imports_a_python_decision_package(
    command: str, switch: tuple[str, ...], tmp_path: Path
) -> None:
    done = shell(command, *switch, "--root", str(tmp_path), "--json")
    assert done.returncode == 2, done.stderr
    assert "Traceback" not in done.stderr
    # AD-735: a refusal has no verdict, so its status is null.
    assert '"outcome": "command_refused"' in done.stdout and '"status": null' in done.stdout


def test_only_the_mcp_command_loads_the_mcp_transport() -> None:
    """#3211: the package installs the transport; the other commands do not pay for it."""
    version = shell("--version")
    assert version.returncode == 0 and version.stdout.startswith("archkeel "), version.stderr
    served = shell("mcp", "--code", "--root", str(ROOT))
    assert "MCP transport imported: fastmcp" in served.stderr


@pytest.mark.usefixtures("release_core")
def test_a_complete_validate_does_not_load_the_mcp_transport(tmp_path: Path) -> None:
    (tmp_path / "archkeel.toml").write_text(
        "[scan]\nlanguage = 'python'\nroots = ['.']\nnamespace = ''\n", encoding="utf-8"
    )
    (tmp_path / ".archkeel.json").write_text(
        json.dumps({"schema": "archkeel-contract-6", "id": "p", "responsibilities": ["App"]}),
        encoding="utf-8",
    )
    (tmp_path / "app.py").write_text("value = 1\n", encoding="utf-8")
    commit_tree(tmp_path)
    done = shell("validate", "--root", str(tmp_path), "--json")
    assert "AssertionError" not in done.stderr
    assert json.loads(done.stdout)["frame"], done.stdout


@pytest.mark.parametrize("value", ["1", "false"])
def test_a_switch_with_a_value_refuses_without_python_decision_imports(value: str) -> None:
    done = shell("validate", f"--core-only={value}", "--json")
    assert done.returncode == 2, done.stderr
    assert "Traceback" not in done.stderr
    assert '"kind": "invalid_input"' in done.stdout


def test_main_help_lists_working_commands_once(capsys: pytest.CaptureFixture[str]) -> None:
    assert core_only.run(["--help"]) == 0
    help_text = capsys.readouterr().out
    commands = help_text.split("commands:\n", 1)[1].split("\n\n", 1)[0].splitlines()
    assert [line.split()[0] for line in commands] == [
        "validate",
        "report",
        "rules",
        "studio",
        "mcp",
        "init",
        "contract",
        "skill",
    ]
    for hidden in (*UNRELEASED, "explore"):
        assert f"  {hidden} " not in help_text
    for name in ("rules", "studio", "explore"):
        assert core_only.run([name, "--help"]) == 0
        assert capsys.readouterr().out.startswith(f"usage: archkeel {name} ")


@pytest.mark.parametrize("command", UNRELEASED)
@pytest.mark.parametrize("flags", [(), ("--help",)])
def test_never_released_commands_are_unknown(command: str, flags: tuple[str, ...]) -> None:
    done = shell(command, *flags, "--json")
    assert done.returncode == 2 and done.stderr == ""
    result = json.loads(done.stdout)
    assert result["command"] is None
    assert result["refusal"]["kind"] == "invalid_input"
    assert f"unknown command {command!r}" in result["refusal"]["message"]


@pytest.mark.parametrize(
    "arguments",
    [["nothing"], ["validate", "--unknown"], ["validate", "extra"], ["--json", "validate"]],
)
def test_an_unknown_command_or_argument_is_invalid_input(
    arguments: list[str], capsys: pytest.CaptureFixture[str], monkeypatch: pytest.MonkeyPatch
) -> None:
    def no_binary() -> Path:
        pytest.fail("an invalid command line must not start the core")

    monkeypatch.setattr(core_only, "locate_core", no_binary)
    assert core_only.run([*arguments, "--json"]) == 2
    result = json.loads(capsys.readouterr().out)
    # AD-735: a refusal has no verdict, so its status is null.
    assert result["status"] is None
    assert result["refusal"]["kind"] == RefusalKind.INVALID_INPUT
