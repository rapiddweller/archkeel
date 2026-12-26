# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Verify an installed distribution: its files, its commands and its refusals (AD-432, AD-436).

Each package carries the core binary and its digest. So each deciding command must give the frame
of that binary, and a command that is not on this line must refuse. Run: `make smoke`.
"""

import json
import platform
import subprocess
import sys
from importlib.metadata import distribution
from importlib.resources import files
from pathlib import Path
from tempfile import TemporaryDirectory
from threading import Timer
from urllib.request import urlopen

from archkeel.exchange.core_schema import LIVE_SCHEMAS
from archkeel.explorer.http.server import _ExplorerServer


def files_of_the_package() -> None:
    assert not files("archkeel").joinpath("_version.py").is_file()
    notices = files("archkeel").joinpath("cli", "assets", "explorer-react-flow-licenses.txt")
    assert notices.read_text(encoding="utf-8").strip()
    scripts = {
        entry.name: entry.value
        for entry in distribution("archkeel").entry_points
        if entry.group == "console_scripts"
    }
    assert scripts == {
        "archkeel": "archkeel.cli:main",
    }
    schemas = files("archkeel").joinpath("schema")
    # The live schemas come from the one list in `core_schema.py`; each must ship and parse as JSON.
    for live in LIVE_SCHEMAS:
        assert json.loads(schemas.joinpath(live).read_text(encoding="utf-8")), live


def cli(*args: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [sys.executable, "-m", "archkeel.cli", *args],
        capture_output=True,
        text=True,
        encoding="utf-8",
    )


def refusal(run: subprocess.CompletedProcess[str], kind: str) -> str:
    """The message of a typed refusal: exit 2, no verdict (status null, AD-735) and no traceback."""
    assert run.returncode == 2, (run.stdout, run.stderr)
    assert "Traceback" not in run.stderr, run.stderr
    result = json.loads(run.stdout)
    assert result["status"] is None and result["exit_code"] == 2, result  # AD-735
    assert set(result) == {"command", "outcome", "status", "exit_code", "refusal"}, result
    assert result["outcome"] == "command_refused", result  # AD-735: the head of every result
    assert result["refusal"]["kind"] == kind, result
    return str(result["refusal"]["message"])


def assert_clean_frame(
    run: subprocess.CompletedProcess[str], native: Path, *, language: str
) -> None:
    """Check the clean project's exact rules and the location of its core."""
    assert run.returncode == 0 and "Traceback" not in run.stderr, (run.stdout, run.stderr)
    result = json.loads(run.stdout)
    assert result["status"] == "PASS" and result["exit_code"] == 0, result
    assert "refusal" not in result, result
    assert Path(result["core"]["path"]).resolve().parent == native.resolve(), result[
        "core"
    ]  # #1757
    assert result["frame"]["engine"].startswith("archkeel-core "), result["frame"]["engine"]
    # AD-1770 and AD-1800 add two core rules to each linked scan.
    rules = {
        "FIXED-RUNTIME-LOAD": ["fixed_runtime_load", "PASS"],
        "NO-CYCLES": ["no_component_cycles", "PASS"],
        "WINDOWS-ACCEPTED": ["windows_accepted", "PASS"],
    }
    if language == "python":
        rules.update(
            {
                f"PYTHON-DEFAULT/app/{name}": ["forbidden_construct", "PASS"]
                for name in ("delattr", "getattr", "hasattr", "setattr", "string_literal_compare")
            }
        )
    assert result["frame"]["rules"] == rules, result
    assert result["frame"]["windows"] == {"WINDOWS-ACCEPTED": []}, result


INITIALIZE = {
    "jsonrpc": "2.0",
    "id": 1,
    "method": "initialize",
    "params": {
        "protocolVersion": "2025-06-18",
        "capabilities": {},
        "clientInfo": {"name": "smoke", "version": "1"},
    },
}


CONTRACT = {
    "schema": "archkeel-contract-6",
    "id": "app",
    "responsibilities": ["Own the source."],
    "rules": [
        {
            "id": "NO-CYCLES",
            "kind": "no_component_cycles",
            "rationale": "The components have no cycle.",
            "provenance": ["archkeel.toml"],
            "decided_by": "architect",
        }
    ],
}


def commit(root: Path) -> None:
    # The core reads a Git work tree with a commit.
    git = ["git", "-c", "user.email=qa@example.invalid", "-c", "user.name=QA"]
    for step in (["init", "-q", "-b", "main"], ["add", "-A"], ["commit", "-q", "-m", "base"]):
        subprocess.run([*git, "-c", "commit.gpgsign=false", *step], cwd=root, check=True)


def clean_python_project(root: Path) -> None:
    (root / "src" / "app").mkdir(parents=True)
    (root / "src" / "app" / "__init__.py").write_text("value = 1\n")
    (root / "pyproject.toml").write_text('[project]\nname = "app"\nversion = "1.0.0"\n')
    (root / ".archkeel.json").write_text(json.dumps(CONTRACT) + "\n")
    (root / "archkeel.toml").write_text(
        '[scan]\nlanguage = "python"\nroots = ["src"]\nnamespace = "app"\n'
    )
    commit(root)


def clean_typescript_project(root: Path) -> None:
    (root / "src").mkdir()
    (root / "src/a.ts").write_text("export const a = 1;\n")
    (root / "tsconfig.json").write_text('{"include": ["src"]}\n')
    (root / ".archkeel.json").write_text(json.dumps(CONTRACT) + "\n")
    (root / "archkeel.toml").write_text(
        '[scan]\nlanguage = "typescript"\nroots = ["src"]\nnamespace = "app"\n'
        'tsconfig = "tsconfig.json"\n'
    )
    commit(root)


def studio_answers(root: Path) -> None:
    """Start Studio as a user does, and read its page."""
    server = subprocess.Popen(
        [sys.executable, "-m", "archkeel.cli", "studio"]
        + ["--root", str(root), "--no-open", "--json"],
        cwd=root,
        stdout=subprocess.PIPE,
        text=True,
        encoding="utf-8",
    )
    limit = Timer(120, server.kill)
    limit.start()
    try:
        assert server.stdout is not None
        started = json.loads(server.stdout.readline())
        assert "url" in started, started
        with urlopen(started["url"], timeout=60) as page:
            assert page.status == 200 and b"<html" in page.read().lower()
    finally:
        limit.cancel()
        server.terminate()
        try:
            server.wait(timeout=30)
        except subprocess.TimeoutExpired:
            server.kill()
            server.wait()


def commands() -> None:
    native = Path(str(files("archkeel").joinpath("_native")))
    held = sorted(item.name.replace(".exe", "") for item in native.iterdir())
    expected = ["archkeel-core", "archkeel-core.sha256"]
    # The Windows wheel has no call resolver (AD-4407).
    if sys.platform != "win32":
        expected += ["pyrefly", "pyrefly.LICENSE", "pyrefly.sha256"]
        resolver = subprocess.run([native / "pyrefly", "--version"], capture_output=True, text=True)
        assert resolver.returncode == 0 and resolver.stdout.startswith("pyrefly "), resolver
    assert held == expected, held
    with TemporaryDirectory(prefix="archkeel-smoke-") as temporary:
        root = Path(temporary).resolve()
        # Studio reads every static route at startup.
        with _ExplorerServer(root / "unused.db", root, 0) as studio:
            assert studio.assets["/"][0]
        clean_python_project(root)
        version = cli("--version")
        assert version.returncode == 0, version
        assert version.stdout == f"archkeel {distribution('archkeel').version}\n", version
        assert cli("--help").returncode == 0
        contract_help = cli("contract", "--help")
        assert contract_help.returncode == 0, contract_help
        assert "revision" in contract_help.stdout and "edit" in contract_help.stdout, contract_help
        # The plain install serves MCP: the reply of the server to the first message of a client.
        greeting = subprocess.run(
            [sys.executable, "-m", "archkeel.cli", "mcp", "--code", "--root", str(root)],
            input=json.dumps(INITIALIZE) + "\n",
            capture_output=True,
            text=True,
            encoding="utf-8",
            timeout=60,
        )
        if (sys.platform, platform.machine()) == ("darwin", "x86_64"):
            assert greeting.returncode == 2, greeting
            assert "not available on an Intel Mac" in greeting.stderr, greeting
        else:
            assert greeting.returncode == 0, greeting
            info = json.loads(greeting.stdout.splitlines()[0])["result"]["serverInfo"]
            assert info == info | {"name": "ArchKeel Explorer"}, greeting
        studio_answers(root)
        for command in ("studio", "explore"):
            help_page = cli(command, "--help")
            assert help_page.returncode == 0 and help_page.stdout.startswith(
                f"usage: archkeel {command} "
            ), help_page
        for command in ("validate", "report"):
            for extra in ((), ("--core-only",)):
                assert_clean_frame(
                    cli(command, "--root", str(root), "--json", *extra), native, language="python"
                )
            text = cli(command, "--root", str(root), "--text")
            assert text.returncode == 0, (text.stdout, text.stderr)
            assert text.stdout.startswith(f"{command}: PASS -> exit 0"), text.stdout
        for command in ("check", "guide", "story", "view"):
            assert f"unknown command {command!r}" in refusal(
                cli(command, "--json"), "invalid_input"
            )
        removed = cli("validate", "--root", str(root), "--native-core", "--json")
        message = refusal(removed, "invalid_input")
        assert "--native-core" in message, message
        skill = cli("skill", "install", "codex", "--root", str(root), "--json")
        assert skill.returncode == 0, (skill.stdout, skill.stderr)
        installed = (root / ".agents/skills/archkeel/SKILL.md").read_text(encoding="utf-8")
        assert "archkeel validate" in installed


if __name__ == "__main__":
    files_of_the_package()
    commands()
