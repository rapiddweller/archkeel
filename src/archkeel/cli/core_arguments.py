# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Read the command line of the shell into typed options (AD-596).

The shell serves `validate`, `report`, `rules`, `explore`, `init` and `skill`.
It owns the options and the refusal of each command or option of the old Python shell.
It starts no process, finds no binary and reads no frame.
"""

from __future__ import annotations

import argparse
import os
import sys
from collections.abc import Sequence
from dataclasses import dataclass
from enum import StrEnum
from functools import partial
from pathlib import Path
from typing import Final, NoReturn

from .core_frame import CheckKind, CoreError
from .core_frame import CoreCommand as Command

RELEASE: Final = "4.0.1"
_LINE: Final = "not available in ArchKeel 5.0 yet"
# The options of the deleted Python shell that release 4.0.1 does not have.
UNRELEASED_OPTIONS: Final = frozenset(
    {"--collector-timeout-seconds", "--html", "--native-core", "--strict"}
)
# Each option of the deleted Python shell. The shell refuses it by name.
REMOVED_OPTIONS: Final = frozenset(
    {
        "--accept-new",
        "--against",
        "--amendment",
        "--collector-argv",
        "--collector-output-limit-bytes",
        "--collector-timeout-seconds",
        "--compact-open-decisions",
        "--component",
        "--decided-by",
        "--full",
        "--html",
        "--input",
        "--language",
        "--namespace",
        "--native-core",
        "--only",
        "--output",
        "--rationale",
        "--rule",
        "--strict",
        "--tsconfig",
        "--write-amendment",
        "--write-graph",
    }
)


# The 5.0 command that replaces a removed option. Release 4.0.1 cannot read a 5.0 config, so it is
# no remedy. The tests parse each command here, so each refusal names a command that runs.
_REPLACEMENTS: Final[dict[str, tuple[str, ...]]] = {
    "--against": ("validate", "--json"),
    "--full": ("report", "--json"),
    "--input": ("report", "--json"),
    "--only": ("report", "--json"),
}
_CHECK_REPLACEMENT: Final = ("validate", "--json")


class NotOnThisLine(CoreError):
    """A command or option of the deleted Python shell that ArchKeel 5.0 does not serve yet.

    `fix` is the fix when the message names a 5.0 command. `None` keeps the fix of the kind.
    """

    def __init__(self, message: str, *, fix: str | None = None) -> None:
        Exception.__init__(self, message, fix)

    @property
    def fix(self) -> str | None:
        """The fix when the message names a 5.0 command, or `None`."""
        return self.args[1] if len(self.args) > 1 and isinstance(self.args[1], str) else None


_REPLACED_FIX: Final = "run the command named above instead, or leave this option out."


def _remedy(released: bool) -> str:
    """The true way to get the refused part: a release that has it, or the fact that none has."""
    return (
        f"use release {RELEASE} for it"
        if released
        else f"no release has it; release {RELEASE} is older"
    )


def _use(argv: tuple[str, ...]) -> str:
    return f"use archkeel {' '.join(argv)}"


def _removed(command: str, name: str) -> NotOnThisLine:
    """The refusal of a removed option: the 5.0 command when one replaces it, else the release."""
    if name in _REPLACEMENTS:
        return NotOnThisLine(
            f"{command} {name} is {_LINE}; {_use(_REPLACEMENTS[name])}", fix=_REPLACED_FIX
        )
    return NotOnThisLine(f"{command} {name} is {_LINE}; {_remedy(name not in UNRELEASED_OPTIONS)}")


@dataclass(frozen=True, slots=True)
class Options:
    """The immutable options of one command line, as read by the parser."""

    command: Command = Command.VALIDATE
    root: Path | None = None
    project: Path | None = None
    config: str = "archkeel.toml"
    # AD-776: the command line names `--config`; a relative path is read from the current folder.
    config_given: bool = False
    json: bool = False
    text: bool = False
    core_only: bool = False
    topology: bool = False
    all: bool = False
    verbose: bool = False
    summary: bool = False
    no_color: bool = False
    action: str = ""
    agent: str = ""
    output: Path | None = None
    timings: Path | None = None
    format: str = "json"
    no_init: bool = False
    system: bool = False
    port: int = 0
    port_given: bool = False
    no_open: bool = False
    explorer: bool = False
    discovery: bool = False
    target: bool = False
    restart: bool = False
    from_snapshot: Path | None = None
    out: Path | None = None
    area: str | None = None


def _blank_namespace() -> argparse.Namespace:
    return argparse.Namespace(
        root=None,
        project=None,
        config="archkeel.toml",
        json=False,
        text=False,
        core_only=False,
        topology=False,
        all=False,
        verbose=False,
        summary=False,
        no_color=False,
        action="",
        agent="",
        output=None,
        timings=None,
        format="json",
        no_init=False,
        system=False,
        port=0,
        no_open=False,
        explorer=False,
        discovery=False,
        target=False,
        restart=False,
        from_snapshot=None,
        out=None,
        area=None,
    )


def _freeze_options(
    command: Command,
    parsed: argparse.Namespace,
    *,
    root: Path | None = None,
    topology: bool | None = None,
    config_given: bool = False,
    port_given: bool = False,
) -> Options:
    return Options(
        command=command,
        root=parsed.root if root is None else root,
        project=parsed.project,
        config=parsed.config,
        config_given=config_given,
        port_given=port_given,
        json=parsed.json,
        text=parsed.text,
        core_only=parsed.core_only,
        topology=parsed.topology if topology is None else topology,
        all=parsed.all,
        verbose=parsed.verbose,
        summary=parsed.summary,
        no_color=parsed.no_color,
        action=parsed.action,
        agent=parsed.agent,
        output=parsed.output,
        timings=parsed.timings,
        format=parsed.format,
        no_init=parsed.no_init,
        system=parsed.system,
        port=parsed.port,
        no_open=parsed.no_open,
        explorer=parsed.explorer,
        discovery=parsed.discovery,
        target=parsed.target,
        restart=parsed.restart,
        from_snapshot=parsed.from_snapshot,
        out=parsed.out,
        area=parsed.area,
    )


class _Parser(argparse.ArgumentParser):
    """An argument parser that raises `ValueError` and never exits or prints."""

    def error(self, message: str) -> NoReturn:
        """Refuse the arguments with a `ValueError`."""
        raise ValueError(message)


def _active_checks() -> tuple[CheckKind, ...]:
    """Every existing check authenticates a lock and evaluates an expectation (AD-399, #1103).

    Ratchets and selected changes are inside authenticated bytes, not command-line choices.
    There is no verdict-only form of the shipped check command.
    """
    return tuple(CheckKind)


class OutputMode(StrEnum):
    """How a command line prints its result: one mode for the result and each refusal (AD-735)."""

    JSON = "json"
    TEXT = "text"
    # A short text for a CI log.
    SUMMARY = "summary"


def output_mode(argv: Sequence[str]) -> OutputMode:
    """A format flag takes precedence. Catalog, draft and interactive commands default to text.
    A report file or terminal output defaults to text; other output defaults to JSON."""
    if "--summary" in argv:
        return OutputMode.SUMMARY
    if "--json" in argv:
        return OutputMode.JSON
    if "--text" in argv:
        return OutputMode.TEXT
    to_file = any(arg == "--output" or arg.startswith("--output=") for arg in argv)
    if (
        (argv and argv[0] in {Command.INIT, Command.EXPLORE, Command.STUDIO, Command.RULES})
        or to_file
        or sys.stdout.isatty()
    ):
        return OutputMode.TEXT
    return OutputMode.JSON


_EXPLORE_COMMANDS: Final = frozenset({Command.EXPLORE, Command.STUDIO})


def command_of(argv: Sequence[str]) -> Command:
    """The registered command, or the refusal of a command that this line does not serve."""
    try:
        command = Command(argv[0])
    except ValueError as error:
        raise ValueError(f"unknown command {argv[0]!r}; run archkeel --help") from error
    if command is Command.CHECK:
        names = "; ".join(_active_checks())
        raise NotOnThisLine(
            f"check is {_LINE}; {_use(_CHECK_REPLACEMENT)}; not ported: {names}", fix=_REPLACED_FIX
        )
    return command


def _file_path(flag: str, value: str) -> Path:
    if value == "-":
        raise argparse.ArgumentTypeError(f"standard output is not a file target; omit {flag}")
    path = Path(value)
    if not value or not path.name:
        raise argparse.ArgumentTypeError(f"{flag} must name a file, not an empty path or directory")
    return path


def _new_file_path(flag: str, value: str) -> Path:
    """A file that does not exist: the option creates it and never replaces a file (#659)."""
    path = _file_path(flag, value)
    if os.path.lexists(path):
        raise argparse.ArgumentTypeError(
            f"{flag} creates a new file and never replaces one, and {path} exists "
            "(a link counts); use a new name for each run"
        )
    if not path.resolve().parent.is_dir():
        raise argparse.ArgumentTypeError(f"{flag}: the folder of {path} does not exist")
    return path


def _port(value: str) -> int:
    if not value.isascii() or not value.isdecimal() or len(value) > 5 or int(value) > 65535:
        raise argparse.ArgumentTypeError("port must be an integer from 0 to 65535")
    return int(value)


def parse(argv: Sequence[str]) -> Options:
    """The options of a served command. Each other argument is refused by name."""
    command = command_of(argv)
    parser = _Parser(prog=f"archkeel {command}", add_help=False, allow_abbrev=False)
    form = parser.add_mutually_exclusive_group()
    for flag in (
        ("json", "text")
        if command in {Command.SKILL, Command.RULES, *_EXPLORE_COMMANDS}
        else ("json", "text", "summary")
    ):
        form.add_argument(f"--{flag}", action="store_true")
    if command is Command.RULES:
        parsed_rules = parser.parse_args(argv[1:], _blank_namespace())
        return _freeze_options(command, parsed_rules)
    parser.add_argument("--root", type=Path)
    if command not in {Command.SKILL, *_EXPLORE_COMMANDS}:
        parser.add_argument("--all", action="store_true")
        parser.add_argument("--no-color", action="store_true")
        parser.add_argument("--verbose", action="store_true")
    if command is Command.SKILL:
        parser.add_argument("action", choices=["install"])
        parser.add_argument("agent", choices=["claude", "codex"])
    else:
        parser.add_argument("--core-only", action="store_true")
        if command is Command.INIT:
            parser.add_argument("--from-snapshot", type=Path)
            parser.add_argument("--out", type=Path)
            parser.add_argument("--area")
        else:
            parser.add_argument("--config", default="archkeel.toml")
        if command in _EXPLORE_COMMANDS:
            parser.add_argument("project", nargs="?", type=Path)
            parser.add_argument("--port", type=_port, default=0)
            parser.add_argument("--no-open", action="store_true")
            parser.add_argument("--restart", action="store_true")
            parser.add_argument("--system", action="store_true")
            architecture = parser.add_mutually_exclusive_group()
            architecture.add_argument("--discovery", action="store_true")
            architecture.add_argument("--target", action="store_true")
        if command in {Command.VALIDATE, Command.REPORT}:
            parser.add_argument("--no-init", action="store_true")
            parser.add_argument("--system", action="store_true")
            parser.add_argument("--timings", type=partial(_new_file_path, "--timings"))
        if command is Command.REPORT:
            parser.add_argument("--topology", action="store_true")
            parser.add_argument("--output", type=partial(_file_path, "--output"))
            parser.add_argument("--format", choices=["json", "markdown"], default="json")
    try:
        parsed, extra = parser.parse_known_args(argv[1:], _blank_namespace())
    except ValueError as error:
        if command is Command.SKILL:
            raise ValueError(
                f"{error}; use: archkeel skill install claude (or codex); run archkeel skill --help"
            ) from error
        raise
    for argument in extra:
        if (name := argument.split("=", 1)[0]) in REMOVED_OPTIONS:
            raise _removed(command, name)
    if extra:
        raise ValueError(f"unknown arguments: {' '.join(extra)}; run archkeel --help")
    root = parsed.root
    if command in _EXPLORE_COMMANDS and parsed.project is not None:
        if parsed.root is not None:
            raise ValueError("use either a project path or --root, not both")
        root = parsed.project
    if any(arg == "--format" or arg.startswith("--format=") for arg in argv) and not parsed.output:
        raise ValueError("--format needs --output; no report file was written")
    if parsed.timings is not None and parsed.output is not None:
        if parsed.timings.resolve() == parsed.output.resolve():
            raise ValueError("--output and --timings name the same file; use two names")
    topology = True if parsed.format == "markdown" else parsed.topology
    config_given = any(arg == "--config" or arg.startswith("--config=") for arg in argv)
    port_given = any(arg == "--port" or arg.startswith("--port=") for arg in argv)
    options = _freeze_options(
        command,
        parsed,
        root=root,
        topology=topology,
        config_given=config_given,
        port_given=port_given,
    )
    if options.restart and port_given:
        raise ValueError("--restart reuses the recorded Studio port; omit --port")
    if options.target and options.config_given:
        raise ValueError("--target reads the contract tree; omit --config")
    if options.system and (options.target or options.discovery):
        raise ValueError(
            "--system verifies all parts of the contract tree; omit --target and --discovery"
        )
    return options


@dataclass(frozen=True, slots=True)
class ContractOptions:
    """The typed command-line options of `archkeel contract revision` or `... edit`."""

    action: str
    root: Path
    expected_revision: str = ""
    edit: str | None = None
    edit_file: Path | None = None


class _ContractNamespace(argparse.Namespace):
    """Typed argparse namespace for `parse_contract`."""

    action: str = ""
    root: Path = Path()
    expected_revision: str = ""
    edit: str | None = None
    edit_file: Path | None = None


def parse_contract(
    argv: Sequence[str], *, authorization: str, outcome_table: str, operations: str = ""
) -> ContractOptions:
    """Parse `archkeel contract ...` arguments inside the command-arguments boundary."""
    # Command-line argument parsing stays in core_arguments (SHELL-ONLY-COMMANDS-PARSE-ARGUMENTS).
    base_epilog = (
        f"{outcome_table}. A new Contract starts with the edit init_contract and the revision none."
    )
    epilog = f"{base_epilog}\n\n{operations}" if operations else base_epilog
    parser = argparse.ArgumentParser(
        prog="archkeel contract",
        description=f"Edit the marker-6 contract through the Core. An edit {authorization}.",
        epilog=epilog,
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    sub = parser.add_subparsers(dest="action", required=True)
    for name, text in (
        ("revision", "Print the revision that the next edit must carry."),
        ("edit", f"Send one typed edit. It {authorization}."),
    ):
        action = sub.add_parser(
            name,
            help=text,
            description=text,
            epilog=epilog if name == "edit" else None,
            formatter_class=argparse.RawDescriptionHelpFormatter,
        )
        action.add_argument("--root", type=Path, default=Path.cwd())
    edit = sub.choices["edit"]
    edit.add_argument("--expected-revision", required=True)
    source = edit.add_mutually_exclusive_group(required=True)
    source.add_argument("--edit", help="the typed edit as JSON")
    source.add_argument("--edit-file", type=Path, help="a file that holds the typed edit")
    options = parser.parse_args(list(argv), _ContractNamespace())
    return ContractOptions(
        action=options.action,
        root=options.root,
        expected_revision=options.expected_revision,
        edit=options.edit,
        edit_file=options.edit_file,
    )
