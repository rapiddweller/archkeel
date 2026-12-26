# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Each command prints its own help (#1323), and no documented flag refuses (#1328)."""

import json
import re
import shlex
from pathlib import Path

import pytest

from archkeel.cli import core_arguments, core_only
from archkeel.cli.commands import Command as CoreCommand
from archkeel.delivery import core_exit
from archkeel.explorer.mcp.contract import contract_handlers
from archkeel.explorer.mcp.session import _Mode


@pytest.mark.parametrize("command", [command.value for command in CoreCommand])
def test_each_command_prints_its_own_help_as_text(
    command: str, capsys: pytest.CaptureFixture[str]
) -> None:
    assert core_only.run([command, "--help"]) == 0
    text = capsys.readouterr().out
    assert text.startswith(f"usage: archkeel {command}"), text
    assert not text.lstrip().startswith("{")


@pytest.mark.parametrize("command", ["validate", "report"])
def test_the_help_of_a_served_command_has_options_the_exit_table_and_two_examples(
    command: str, capsys: pytest.CaptureFixture[str]
) -> None:
    core_only.run([command, "--help"])
    text = capsys.readouterr().out
    for line in core_exit.table_lines():
        assert line in text
    assert text.count("\n  archkeel ") == {"validate": 3, "report": 2}[command]
    assert "examples:" in text
    assert "--all" in text and "--verbose" in text and "Output:" in text


def test_the_tool_help_lists_the_commands_and_the_exit_table(
    capsys: pytest.CaptureFixture[str],
) -> None:
    assert core_only.run(["--help"]) == 0
    text = capsys.readouterr().out
    assert all(f"  {name}" in text for name in ("validate", "report", "skill"))
    assert "  2  REFUSED" in text and "  3  UNKNOWN" in text and "#" not in text


def test_the_help_documents_only_flags_that_work() -> None:
    """#1328: a flag in a help text is a flag that the parser accepts."""
    values = {
        "--root": "r", "--config": "c.toml", "--output": "o.html", "--format": "json",
        "--timings": "t.json",
    }  # fmt: skip
    for command in (CoreCommand.VALIDATE, CoreCommand.REPORT):
        text = core_only.help_for(command)
        documented = set(re.findall(r"^\s{2}(--[a-z-]+)", text, flags=re.M))
        assert documented and "--only" not in text and "--input" not in text
        for flag in documented:
            args = [command.value, flag, *([values[flag]] if flag in values else [])]
            if flag == "--format":
                args += ["--output", "o.json"]
            core_arguments.parse(args)


def test_topology_help_says_what_it_changes() -> None:
    text = core_only.help_for(CoreCommand.REPORT)
    assert "printed result" in text and "HTML" not in text


def test_skill_install_without_an_agent_names_the_fix(capsys: pytest.CaptureFixture[str]) -> None:
    assert core_only.run(["skill", "install", "--text"]) == 2
    text = capsys.readouterr().out
    assert "archkeel skill install claude" in text and "argument" in text
    assert "usage:" not in text and "Traceback" not in text
    assert json.dumps(text)  # plain text, not a machine line


@pytest.mark.parametrize("argv", [["contract", "--help"], ["contract", "edit", "--help"]])
def test_contract_help_lists_typed_edit_operations_and_identifier_formats(
    argv: list[str], capsys: pytest.CaptureFixture[str]
) -> None:
    with pytest.raises(SystemExit) as exited:
        core_only.run(argv)
    assert exited.value.code == 0
    text = capsys.readouterr().out
    for expected in (
        "init_contract",
        "add_component",
        "add_interface",
        "set_interface_members",
        "A nonempty uses list creates a missing interface with operations: []",
        "add_operation",
        "set_operation",
        "add_grant",
        "set_grant",
        "set_layer",
        "set_lifecycle",
        "set_layout",
        "module.path:Symbol",
        "interface.operation",
        "ownership or topology.cycle_path",
        "through: [] grants no operations",
        "including future ones",
        "provider interface's explicit optional uses groups",
        "explicit operation grants no uses group",
        "Do not overlap selectors",
        "operations: [] and nonempty uses",
        "Transporting a type does not grant access to its members",
    ):
        assert expected in text, (argv, expected, text)


def test_mcp_contract_edit_help_describes_grant_selectors(tmp_path: Path) -> None:
    handlers = list(contract_handlers(tmp_path, mode=_Mode.LIVE_PART))
    edit = next(handler for handler in handlers if handler.__name__ == "contract_edit")
    assert edit.__doc__ is not None
    assert "ownership or topology.cycle_path" in edit.__doc__
    assert "explicit operation grants no uses group" in edit.__doc__
    assert "through: [] grants no operations" in edit.__doc__


def test_studio_and_common_help_document_text_no_color_and_discovery(
    capsys: pytest.CaptureFixture[str],
) -> None:
    assert core_only.run(["studio", "--help"]) == 0
    studio_help = capsys.readouterr().out
    assert "--text" in studio_help and "--json" in studio_help
    assert core_only.run(["validate", "--help"]) == 0
    validate_help = capsys.readouterr().out
    assert "--no-color" in validate_help and "archkeel studio --discovery" in validate_help


def test_refusal_and_init_help_name_the_same_valid_discovery_command(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    monkeypatch.setattr(core_only, "locate_core", lambda: Path("core"))
    assert core_only.run(["validate", "--summary", "--root", str(tmp_path)]) == 2
    refusal = capsys.readouterr().out
    assert core_only.run(["init", "--help"]) == 0
    help_text = capsys.readouterr().out
    commands = [set(re.findall(r"`(archkeel [^`]+)`", text)) for text in (refusal, help_text)]
    assert "archkeel studio --discovery" in commands[0] & commands[1]
    examples = set(re.findall(r"^  (archkeel .+)$", help_text, flags=re.MULTILINE))
    for command in commands[0] | commands[1] | examples:
        core_arguments.parse(shlex.split(command)[1:])
