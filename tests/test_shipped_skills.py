# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Each command line of a shipped agent skill is accepted by the real parser of the shell (#880)."""

from __future__ import annotations

import re
import shlex
from pathlib import Path

import pytest

from archkeel.cli.core_arguments import parse, parse_contract, parse_mcp
from archkeel.exchange.core_binary import INSTALL_COMMAND, pip_install_command

ROOT = Path(__file__).parents[1]
SKILLS = sorted(ROOT.glob("skills/*/SKILL.md"))


def _name(path: Path) -> str:
    return path.parent.name


def _problems(text: str) -> list[str]:
    """Each `archkeel ...` line of the text that the real parser of the shell does not accept.

    Optional parts in brackets are dropped, parenthesized alternatives pick their first branch, and
    a placeholder gets the value `x`. A served command with an unknown option, a missing value or a
    refusal is a problem.
    """
    found = []
    for line in re.findall(r"`archkeel ([^`]+)`", text):
        cleaned = re.sub(r"\(([^()|]+)\|[^()]+\)", r"\1", line)
        argv = shlex.split(re.sub(r"<[^>]+>", "x", re.sub(r"\[[^\]]*\]", "", cleaned)))
        try:
            if argv and argv[0] == "contract":
                parse_contract(argv[1:], authorization="", outcome_table="")
            elif argv and argv[0] == "mcp":
                # A bare `archkeel mcp` in a sentence names the command; it is no call.
                parse_mcp(argv[1:] or ["--root", "x"])
            else:
                parse(argv)
        except SystemExit as exit_err:
            if exit_err.code != 0:
                found.append(f"`archkeel {line}`: exited {exit_err.code}")
        except ValueError as error:
            found.append(f"`archkeel {line}`: {error}")
    return found


@pytest.mark.parametrize("path", SKILLS, ids=_name)
def test_each_command_line_of_a_skill_is_accepted_by_the_real_parser(path: Path) -> None:
    text = path.read_text(encoding="utf-8")
    assert _problems(text) == []
    assert path.parent.name != "archkeel" or re.search(r"`archkeel report --output ", text)


def test_the_parser_check_fails_on_an_unknown_option_a_refusal_and_a_bad_form() -> None:
    assert _problems("`archkeel report --bogus`")
    assert _problems("`archkeel validate --root`")
    assert _problems("`archkeel view`")
    assert _problems("`archkeel mcp --bogus`")
    assert _problems("`archkeel studio <path>`") == []
    assert _problems("`archkeel report --output r.json --format yaml`")
    good = "`archkeel report --output r.json --format json` `archkeel validate [--root PATH]`"
    assert _problems(good) == []


INSTALL_TEXTS = (
    "skills/archkeel/SKILL.md",
    "README.md",
    "plugin.json",
    "docs/explorer.md",
    "docs/reference.md",
    "docs/known-limits.md",
)


@pytest.mark.parametrize("name", INSTALL_TEXTS)
def test_each_install_text_carries_the_one_prebuilt_install_command(name: str) -> None:
    text = (ROOT / name).read_text(encoding="utf-8")
    assert INSTALL_COMMAND in text, name


def test_the_skill_and_the_readme_carry_the_pip_form_and_the_agent_rule() -> None:
    skill = (ROOT / "skills/archkeel/SKILL.md").read_text(encoding="utf-8")
    readme = (ROOT / "README.md").read_text(encoding="utf-8")
    pip_form = pip_install_command("python")
    assert pip_form in skill and pip_form in readme
    rule = "Never run cargo, make, maturin, uv sync, uv run or pip install"
    assert rule in skill.replace("\n", " ")
