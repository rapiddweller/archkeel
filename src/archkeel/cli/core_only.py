# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The command shell: the Rust core decides each run and the shell prints its frame (AD-432).

The shell parses the arguments, finds the core binary, sends the scan identity, reads one frame
with `read_frame`, prints it as text or JSON, and maps the status to the exit code. It holds no
rule, fact or contract logic. `init` drafts the files of a new project (`init_draft`, AD-626) and
starts no core. A command that the core does not serve stays registered and gives a typed refusal
with exit 2; it never falls back and never reports success. Each exit code comes from `exit_for`
(AD-731).
"""

from __future__ import annotations

import json
import os
import sys
import traceback
from collections.abc import Mapping, Sequence
from dataclasses import replace
from pathlib import Path
from typing import Final

from .core_arguments import NotOnThisLine, Options, OutputMode, command_of, output_mode, parse
from .core_binary import CoreBinaryNotFound, confirm, installed_version, locate_core
from .core_binding import CONTRACT_FILE, ProjectRoot, RootMode, request_started_ns, resolve_root
from .core_catalog import catalog_output
from .core_delivery import _deliver, _Refusal
from .core_exit import Outcome, envelope, exit_for, outcome_of
from .core_frame import CoreCommand as Command
from .core_frame import (
    CoreError,
    CoreFrame,
    GapKind,
    RefusalKind,
    read_discovery,
    read_frame,
)
from .core_help import help_for
from .core_init import _run_init
from .core_json import CoreRefused, RequestMismatch
from .core_output import read_timings
from .core_text import header, refusal, render, summary
from .core_verdict_view import Style, github_summary_path, terminal_style
from .core_verdict_view import render as render_verdict
from .core_words import fix_for, plain
from .init_draft import DOCUMENT
from .native_scan import SCAN_PROTOCOL, SCAN_RESPONSE_BYTES, exchange, identity, scan_progress


def run(argv: Sequence[str]) -> int:
    """Run one command line and return its exit code. The core decides; the shell only maps."""
    mode = output_mode(argv)  # AD-735: one output mode for the result and each refusal
    try:
        if not argv or argv[0] in {"-h", "--help"}:
            print(help_for(None), end="")
            return 0
        if argv[0] == "contract":
            from .core_contract import run as run_contract

            return run_contract(argv[1:])
        if argv[0] == "--version":
            print(f"archkeel {installed_version()}")
            return 0
        if {"-h", "--help"} & set(argv):
            command = _command_or_none(argv) or command_of(argv)
            print(help_for(command), end="")
            return 0
        options = parse(argv)
        if options.command is Command.RULES:
            print(catalog_output(text=mode is not OutputMode.JSON), end="")
            return 0
        if options.command is Command.SKILL:
            return _install_skill(options, mode)
        if options.command is Command.INIT:
            return _run_init(mode is OutputMode.JSON, options)
        if options.command in {Command.EXPLORE, Command.STUDIO}:
            return _explore(options, mode)
        return _decide(options, mode)
    except (CoreError, OSError, ValueError) as error:
        output = any(arg == "--output" or arg.startswith("--output=") for arg in argv)
        message = _message(error, output=output)
        kind = _refusal_kind(error)
        fix = error.fix if isinstance(error, NotOnThisLine) else None
        return _refused(_command_or_none(argv), kind, message, mode, fix=fix)
    except Exception as error:
        traceback.print_exc()
        return _refused(
            _command_or_none(argv),
            RefusalKind.INTERNAL_ERROR,
            f"{type(error).__name__}: {error}",
            mode,
        )


def _command_or_none(argv: Sequence[str]) -> Command | None:
    """The command that the arguments name, if they name one that exists."""
    try:
        return Command(argv[0])
    except (ValueError, IndexError):
        return None


def _message(error: Exception, *, output: bool) -> str:
    """The message of a refusal; with `--output`, it says that no report file was written."""
    return f"{error}; no report file was written" if output else str(error)


def _refusal_kind(error: Exception) -> RefusalKind:
    if isinstance(error, CoreError) and error.gap is not None:
        if error.gap.kind is GapKind.PARSE_WORK_LIMIT:
            return RefusalKind.PARSE_WORK_LIMIT
        if error.gap.kind is GapKind.COLLECT:
            return RefusalKind.COLLECTION_REFUSED
    kinds: tuple[tuple[type[Exception], RefusalKind], ...] = (
        (RequestMismatch, RefusalKind.REQUEST_MISMATCH),
        (NotOnThisLine, RefusalKind.NOT_ON_THIS_LINE),
        (CoreBinaryNotFound, RefusalKind.CORE_BINARY_NOT_FOUND),
        (CoreError, RefusalKind.CORE_ERROR),
        (OSError, RefusalKind.IO_ERROR),
    )
    return next(
        (kind for form, kind in kinds if isinstance(error, form)), RefusalKind.INVALID_INPUT
    )


def _install_skill(options: Options, mode: OutputMode) -> int:
    from .skill import InstallationAgent, install_skill

    path = install_skill((options.root or Path.cwd()).resolve(), options.agent)
    code = exit_for(Outcome.COMPLETED, None)
    if mode is OutputMode.JSON:
        result = envelope(Command.SKILL, Outcome.COMPLETED, None, code) | {"path": str(path)}
        print(json.dumps(result))
    else:
        name = "$archkeel" if options.agent == InstallationAgent.CODEX else "/archkeel"
        print(f"Installed Archkeel instructions: {path}")
        print(f"Use {name} in your agent session; start a new session if needed.")
    return code


def _request(options: Options, project: ProjectRoot) -> dict[str, object]:
    """The scan identity that the core answers, with the parts of the page."""
    request: dict[str, object] = {
        "protocol": SCAN_PROTOCOL,
        "mode": "verification",
        "root": str(project.path),
        "config": options.config,
        "discover_root": project.discover,
    }
    if (claim := identity(project.path)) is not None:
        request["git_head"], request["dirty"] = claim
    markdown = options.output is not None and options.format == "markdown"
    if options.topology or markdown:
        request["topology"] = True
    if options.explorer:
        request["explorer"] = True
    if options.timings is not None:
        request["timings"] = True
    if options.system:
        # The core reads the root tree and finds the other parts from the configuration of any part.
        request["system"] = True
    if not options.config_given and not (project.path / options.config).exists():
        request["config_optional"] = True
    return request


def _contract_files(document: Mapping[str, object]) -> list[str]:
    """The contract files that the scan read, as the core named them."""
    collect = (document.get("self_test") or {}).get("collect")  # type: ignore[attr-defined]
    files = collect.get("contract_files") if isinstance(collect, dict) else None
    return sorted(files) if isinstance(files, dict) else []


def _print_text(
    options: Options,
    frame: CoreFrame,
    document: Mapping[str, object],
    ending: tuple[int, Outcome, list[_Refusal]],
    where: tuple[Path, ProjectRoot],
) -> None:
    """Print one run as text: the problems first, then the summary, or one line for a report."""
    code, outcome, failures = ending
    binary, project = where
    root = project.path
    scanned = project.scanned_header(Path.cwd(), config_optional=not options.config_given)
    typed = (options.root, root)
    problems = [
        f"Problem: {plain(message, *typed)}" for message in (message for _, message in failures)
    ]
    test = document.get("self_test")
    collect = test.get("collect") if isinstance(test, dict) else None
    target = collect.get("target") if isinstance(collect, dict) else None
    if options.output is not None and not options.text and not problems:
        detail = f"; {target}" if isinstance(target, str) else ""
        line = header(options.command, frame, code, outcome, scanned)
        print(f"{line}; report written to {options.output}{detail}")
    elif options.summary:
        files = _contract_files(document)
        lines = summary(
            options.command,
            frame,
            code,
            files,
            problems,
            outcome=outcome,
            scanned=scanned,
            style=terminal_style(sys.stdout, os.environ, no_color=options.no_color),
        )
        print("\n".join(lines))
        _write_github_summary(options, document)
    else:
        system = document.get("system")
        lines = render(
            options.command,
            frame,
            code,
            outcome=outcome,
            scanned=scanned,
            problems=problems,
            show_all=options.all,
            system=system if isinstance(system, dict) else None,
            contract_files=_contract_files(document),
            style=terminal_style(sys.stdout, os.environ, no_color=options.no_color),
        )
        print("\n".join(lines))
        if isinstance(target, str):
            print(target)
        if options.output is not None and not failures:
            print(f"Report written to {options.output}")
        _write_github_summary(options, document)
        if options.verbose:
            print(f"Core: {binary}; engine: {frame.engine}; code digest: {frame.code_digest}")


def _write_github_summary(options: Options, document: Mapping[str, object]) -> None:
    """Append the published verification result, as Markdown, to the GitHub job summary file.

    A refusal, a technical failure and a discovery carry no `verification`: nothing is written, so
    none of them can show a verification PASS.
    """
    result = document.get("verification")
    if not isinstance(result, Mapping) or (path := github_summary_path()) is None:
        return
    with open(path, "a", encoding="utf-8") as stream:
        stream.write(render_verdict(result, Style.MARKDOWN, show_all=options.all) + "\n")


def _decide(options: Options, mode: OutputMode) -> int:
    """Verify with existing configuration only. Drafting belongs to `init`."""
    project = ProjectRoot.of(options.root, options.config if options.config_given else None)
    binary = locate_core()
    contract = project.path / CONTRACT_FILE
    no_toml = not options.config_given and not (project.path / project.config).exists()
    if no_toml and not contract.exists() and not contract.is_symlink():
        return _refused(
            options.command,
            RefusalKind.INVALID_INPUT,
            _config_reason(options, project, f"No {project.config}"),
            mode,
            fix="Run `archkeel init` to draft a contract, or `archkeel explore --discovery` "
            "to inspect the repository without a contract.",
            project=project,
            optional=True,
        )
    return _scan(replace(options, config=project.config), project, binary, mode)


def _launch_target_mode(options: Options, mode: OutputMode, project: ProjectRoot) -> int:
    from .core_explorer import launch_target
    from .core_target import TargetRefused

    try:
        return launch_target(options, mode, project, locate_core())
    except TargetRefused as error:
        if mode is OutputMode.JSON:
            code = exit_for(Outcome.COMMAND_REFUSED, None)
            payload = envelope(options.command, Outcome.COMMAND_REFUSED, None, code)
            print(json.dumps(payload | {"issues": error.issues}))
            return code
        detail = "; ".join(f"{i['kind']}: {i['path']}: {i['message']}" for i in error.issues)
        fix = "fix the contract issues above; run `archkeel contract edit --help`."
        return _refused(
            options.command,
            RefusalKind.INVALID_INPUT,
            detail,
            mode,
            fix=fix,
            project=project,
            optional=True,
        )


def _explore(options: Options, mode: OutputMode) -> int:
    from .core_explorer import launch

    if options.target:
        return _launch_target_mode(options, mode, ProjectRoot.top(options.root))

    project = ProjectRoot.of(options.root, options.config if options.config_given else None)
    configured = (project.path / project.config).is_file()
    if not configured and options.config_given:
        raise ValueError("choose an existing Explorer configuration with --config")
    if not configured and not options.discovery and not options.system:
        # Without `archkeel.toml` or an explicit mode, root `scan` runs Verification;
        # a contract root without root `scan` (such as a multi-part root) opens Target mode.
        target_project = ProjectRoot.top(options.root)
        if (target_project.path / CONTRACT_FILE).is_file():
            if target_project.root_contract_scan() is not None:
                project = target_project
            else:
                target_options = replace(options, target=True)
                print(
                    f"No {project.config} or root scan found; "
                    f"starting Studio in Target mode from {CONTRACT_FILE}.",
                    file=sys.stderr,
                )
                return _launch_target_mode(target_options, mode, target_project)
        else:
            raise ValueError(
                f"No {CONTRACT_FILE} or {project.config} found; run `archkeel explore --discovery` "
                "to inspect without a contract, or `archkeel init` to draft one."
            )
    binary = locate_core()

    def scan(target: ProjectRoot) -> tuple[bytes, CoreFrame | Mapping[str, object]]:
        report = Options(
            command=Command.REPORT,
            config=target.config,
            config_given=options.config_given,
            topology=True,
            explorer=True,
            system=options.system,
        )
        if options.discovery:
            request = _request(report, target)
            request["mode"] = "discovery"
            confirm(binary)
            with scan_progress(target.path):
                stdout, status_code = exchange(
                    str(binary),
                    "scan",
                    json.dumps(request).encode(),
                    max_output_bytes=SCAN_RESPONSE_BYTES,
                )
            return stdout, read_discovery(stdout, status_code, request)
        return _exchange_scan(report, target, binary, [])

    return launch(options, mode, project, binary, scan, not options.discovery)


def _exchange_scan(
    options: Options, project: ProjectRoot, binary: Path, sink: list[bytes]
) -> tuple[bytes, CoreFrame]:
    """Request and bind a core frame before delivery or publication."""
    request = _request(options, project)
    confirm(binary)  # a bundled core is checked again immediately before it starts (#1095)
    started_ns = request_started_ns()
    payload = json.dumps(request).encode()
    with scan_progress(project.path):
        if options.timings is None:  # #659: the phase seconds come on standard error only if asked
            stdout, status_code = exchange(
                str(binary), "scan", payload, max_output_bytes=SCAN_RESPONSE_BYTES
            )
        else:
            stdout, status_code = exchange(
                str(binary), "scan", payload, stderr_sink=sink, max_output_bytes=SCAN_RESPONSE_BYTES
            )
    frame = read_frame(
        stdout,
        status_code,
        scan=True,
        require_protocol=True,
        request=request,
        started_ns=started_ns,
    )
    return stdout, frame


def _scan(options: Options, project: ProjectRoot, binary: Path, mode: OutputMode) -> int:
    """Send the scan identity to the core and print the one frame that it gives."""
    sink: list[bytes] = []
    try:
        _, frame = _exchange_scan(options, project, binary, sink)
    except CoreRefused as error:
        # A refused scan names the root and the configuration that it refused (AD-776).
        message = plain(
            _message(error, output=options.output is not None), options.root, project.path
        )
        if _NO_CONFIG in message:
            # The core names the cause; the way forward is the shell's to name (#1314).
            message = _config_reason(options, project, message)
        optional = not options.config_given
        return _refused(
            options.command, _refusal_kind(error), message, mode, project=project, optional=optional
        )
    document = dict(frame.document)
    if not options.topology:
        document.pop("topology", None)
        frame = replace(frame, topology=None)
    timings = None
    if options.timings is not None:
        # A refused scan raises `CoreRefused` before this point: the frame here is a completed one.
        timings = read_timings(sink[0], refused=False)
    failures = _deliver(options, frame, document, timings)
    outcome = outcome_of(delivered=not failures)
    code = exit_for(outcome, frame)
    result = (
        envelope(options.command, outcome, frame.status, code, frame)
        | project.as_json(config_optional=not options.config_given)
        | {
            "frame": document,
            "core": {"path": str(binary), "engine": frame.engine, "code_digest": frame.code_digest},
            "gaps": [
                {"kind": gap.kind, "subject": gap.subject, "reason": gap.reason}
                | ({"part": gap.part} if gap.part is not None else {})
                for gap in frame.gaps
            ],
        }
    )
    result |= _refusal_fields(failures)
    if mode is OutputMode.JSON:
        print(json.dumps(result))
        return code
    ending = (code, outcome, failures)
    _print_text(options, frame, document, ending, (binary, project))
    return code


def _refusal_fields(refusals: Sequence[_Refusal]) -> dict[str, object]:
    """`refusal` is the first refusal, and `refusals` lists each one in order; none is lost."""
    if not refusals:
        return {}
    rows = [{"kind": kind, "message": message} for kind, message in refusals]
    return {"refusal": rows[0], "refusals": rows}


_NO_CONFIG: Final = "config: cannot read"


def _config_reason(options: Options, project: ProjectRoot, reason: str) -> str:
    """Say whether the configuration file is missing, a folder or unreadable, and what to do.

    The file is where the core looked for it: below the project root.
    """
    path = project.path / project.config
    where = _where(options, project)
    if not path.exists() and options.config_given:
        return (
            f"{reason}: the file {options.config} does not exist in {where}. Create it, or omit "
            "--config to use archkeel.toml."
        )
    if not path.exists():
        return (
            f"{reason}: the file does not exist in {where}. A new project: run `archkeel init` to "
            "draft it and review the draft, or name another file with --config PATH. "
            f"Guide: {DOCUMENT}"
        )
    if path.is_dir():
        return f"{reason}: {options.config} is a folder, not a file; name the file with --config."
    return f"{reason}: the file exists but cannot be read; check its permissions and encoding."


def _where(options: Options, project: ProjectRoot) -> str:
    """The project root in the words of the user: the typed `--root`, or the folder found."""
    match project.mode:
        case RootMode.EXPLICIT:
            return str(options.root)
        case RootMode.CONFIG:
            return f"the root that the configuration names ({project.path})"
        case RootMode.WORK_TREE if project.path != resolve_root(Path.cwd()):
            return f"the top of the Git work tree ({project.path})"
        case RootMode.WORK_TREE | RootMode.CURRENT:
            return "the current folder"


def _refused(
    command: Command | None,
    kind: RefusalKind,
    message: str,
    mode: OutputMode,
    *,
    fix: str | None = None,
    project: ProjectRoot | None = None,
    optional: bool = False,
) -> int:
    """Report a refused command without a verdict."""
    code = exit_for(Outcome.COMMAND_REFUSED, None)
    if mode is OutputMode.JSON:
        document = envelope(command, Outcome.COMMAND_REFUSED, None, code)
        document |= project.as_json(config_optional=optional) if project is not None else {}
        document["refusal"] = {"kind": kind, "message": message}
        print(json.dumps(document))
        return code
    words = plain(message)
    scanned = project.scanned_header(Path.cwd(), config_optional=optional) if project else ""
    print("\n".join(refusal(command, code, words, fix or fix_for(kind, words), scanned)))
    return code
