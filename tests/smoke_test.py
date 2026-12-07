# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Verify an installed distribution: its files, its commands and its refusals (AD-432, AD-436).

Each package carries the core binary and its digest. So each deciding command must give the frame
of that binary, and a command that is not on this line must refuse. Run: `make smoke`.
"""

import json
import subprocess
import sys
from importlib.metadata import distribution
from importlib.resources import files
from pathlib import Path
from tempfile import TemporaryDirectory

from archkeel.cli.core_explorer_http import _ExplorerServer
from archkeel.cli.core_schema import LIVE_SCHEMAS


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
        "archkeel-mcp": "archkeel.explorer_mcp:main",
    }
    schemas = files("archkeel").joinpath("schema")
    result_schema = json.loads(
        schemas.joinpath("command-result.schema.json").read_text(encoding="utf-8")
    )
    assert result_schema["$id"] == "urn:archkeel:command-result:6.0.0"
    # The live schemas come from the one list in `core_schema.py`; each must ship and parse as JSON.
    for live in LIVE_SCHEMAS:
        assert json.loads(schemas.joinpath(live).read_text(encoding="utf-8")), live
    assert "expectation_fulfilled" in result_schema["required"]
    source_facts_5 = json.loads(
        schemas.joinpath("source-facts-5.0.schema.json").read_text(encoding="utf-8")
    )
    assert source_facts_5["$id"] == "https://archkeel.dev/schema/source-facts/5.0.0"
    python_2_7 = json.loads(
        schemas.joinpath("architecture-ir-python-decoded-2.7.schema.json").read_text(
            encoding="utf-8"
        )
    )
    assert python_2_7["$id"] == "urn:archkeel:architecture-ir:python-decoded:2.7.0"
    assert python_2_7["properties"]["calls"]["items"]["allOf"][1]["properties"]["data"][
        "properties"
    ]["call_binding"]["oneOf"][1]["$ref"] == (
        "https://archkeel.dev/schema/source-facts/5.0.0#/$defs/CallBinding"
    )
    assert source_facts_5["$defs"]["CallBinding"]["required"] == [
        "origin",
        "target",
        "evidence_ids",
    ]
    for name in (
        "architecture-ir-common.schema.json",
        "architecture-ir-python-decoded.schema.json",
        "architecture-contract.schema.json",
        "architecture-projection.schema.json",
        "architecture-command.schema.json",
        "architecture-command-2.0.schema.json",
        "command-result-7.0.schema.json",
        "command-result-8.0.schema.json",
        "command-result-9.0.schema.json",
        "command-result-10.0.schema.json",
        "command-result-11.0.schema.json",
        "command-result-12.0.schema.json",
        "command-result-13.0.schema.json",
        "architecture-ir-decoded-2.1.schema.json",
        "architecture-ir-python-decoded-2.1.schema.json",
        "architecture-ir-decoded-2.2.schema.json",
        "architecture-ir-python-decoded-2.2.schema.json",
        "architecture-ir-decoded-2.3.schema.json",
        "architecture-ir-python-decoded-2.3.schema.json",
        "architecture-ir-decoded-2.4.schema.json",
        "architecture-ir-python-decoded-2.4.schema.json",
        "architecture-ir-decoded-2.5.schema.json",
        "architecture-ir-python-decoded-2.5.schema.json",
        "architecture-contract-3.8.schema.json",
        "architecture-ir-decoded-2.8.schema.json",
        "architecture-ir-python-decoded-2.8.schema.json",
        "architecture-contract-3.14.schema.json",
        "architecture-contract-3.15.schema.json",
        "architecture-contract-3.16.schema.json",
        "architecture-contract-3.17.schema.json",
        "architecture-contract-3.18.schema.json",
        "architecture-contract-3.19.schema.json",
        "architecture-contract-3.20.schema.json",
        "architecture-contract-3.21.schema.json",
        "architecture-contract-3.22.schema.json",
        "architecture-contract-3.23.schema.json",
        "architecture-contract-3.24.schema.json",
        "architecture-contract-3.25.schema.json",
        "architecture-contract-3.26.schema.json",
        "architecture-ir-decoded-2.9.schema.json",
        "architecture-ir-python-decoded-2.9.schema.json",
        "architecture-ir-decoded-2.10.schema.json",
        "architecture-ir-python-decoded-2.10.schema.json",
        "source-facts-4.0.schema.json",
        "source-facts-5.0.schema.json",
        "source-facts.schema.json",
    ):
        assert json.loads(schemas.joinpath(name).read_text(encoding="utf-8"))["$id"]


def cli(*args: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [sys.executable, "-m", "archkeel.cli", *args],
        capture_output=True,
        text=True,
        encoding="utf-8",
    )


def refusal(run: subprocess.CompletedProcess[str], kind: str) -> str:
    """The message of a typed refusal: exit 2, status UNKNOWN, no verdict and no traceback."""
    assert run.returncode == 2, (run.stdout, run.stderr)
    assert "Traceback" not in run.stderr, run.stderr
    result = json.loads(run.stdout)
    assert result["status"] == "UNKNOWN" and result["exit_code"] == 2, result
    assert set(result) == {"command", "outcome", "status", "exit_code", "refusal"}, result
    assert result["outcome"] == "command_refused", result  # AD-735: the head of every result
    assert result["refusal"]["kind"] == kind, result
    return str(result["refusal"]["message"])


def assert_clean_frame(run: subprocess.CompletedProcess[str], native: Path) -> None:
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
    assert result["frame"]["rules"] == {
        "FIXED-RUNTIME-LOAD": ["fixed_runtime_load", "PASS"],
        "NO-CYCLES": ["no_component_cycles", "PASS"],
        "WINDOWS-ACCEPTED": ["windows_accepted", "PASS"],
    }, result
    assert result["frame"]["windows"] == {"WINDOWS-ACCEPTED": []}, result


CONTRACT = {
    "schema_version": "2.1.0",
    "components": [
        {
            "id": "COMP-APP",
            "label": "app",
            "packages": ["app.src"],
            "responsibilities": ["Own the source."],
            "forbidden_responsibilities": [],
            "provenance": ["tsconfig.json", "architecture.md"],
            "requires": [],
            "decided_by": "architect",
        }
    ],
    "rules": [
        {
            "id": "NO-CYCLES",
            "kind": "no_component_cycles",
            "rationale": "The components have no cycle.",
            "provenance": ["tsconfig.json"],
            "decided_by": "architect",
        }
    ],
}


GRAPH = (
    "# Architecture\n\n<!-- archkeel-component-graph -->\n```mermaid\nflowchart LR\n    app\n```\n"
)


def commit(root: Path) -> None:
    # The core reads a Git work tree with a commit.
    git = ["git", "-c", "user.email=qa@example.invalid", "-c", "user.name=QA"]
    for step in (["init", "-q", "-b", "main"], ["add", "-A"], ["commit", "-q", "-m", "base"]):
        subprocess.run([*git, "-c", "commit.gpgsign=false", *step], cwd=root, check=True)


def clean_typescript_project(root: Path) -> None:
    (root / "src").mkdir()
    (root / "src/a.ts").write_text("export const a = 1;\n")
    (root / "tsconfig.json").write_text('{"include": ["src"]}\n')
    (root / "architecture-contract.json").write_text(json.dumps(CONTRACT) + "\n")
    # AD-466: contract hygiene asks for one marked component graph in a provenance document.
    (root / "architecture.md").write_text(GRAPH)
    (root / "archkeel.toml").write_text(
        '[scan]\nlanguage = "typescript"\nroots = ["src"]\nnamespace = "app"\n'
        'contract = "architecture-contract.json"\ntsconfig = "tsconfig.json"\n'
    )
    commit(root)


def commands() -> None:
    native = Path(str(files("archkeel").joinpath("_native")))
    held = sorted(item.name.replace(".exe", "") for item in native.iterdir())
    assert held == ["archkeel-core", "archkeel-core.sha256"], held
    with TemporaryDirectory(prefix="archkeel-smoke-") as temporary:
        root = Path(temporary).resolve()
        # Studio reads every static route at startup.
        with _ExplorerServer(root / "unused.db", root, None, 0) as studio:
            assert studio.assets["/"][0]
        clean_typescript_project(root)
        version = cli("--version")
        assert version.returncode == 0, version
        assert version.stdout == f"archkeel {distribution('archkeel').version}\n", version
        assert cli("--help").returncode == 0
        contract_help = cli("contract", "--help")
        assert contract_help.returncode == 0, contract_help
        assert "revision" in contract_help.stdout and "edit" in contract_help.stdout, contract_help
        for command in ("studio", "explore"):
            help_page = cli(command, "--help")
            assert help_page.returncode == 0 and help_page.stdout.startswith(
                f"usage: archkeel {command} "
            ), help_page
        for command in ("validate", "report"):
            for extra in ((), ("--core-only",)):
                assert_clean_frame(cli(command, "--root", str(root), "--json", *extra), native)
            text = cli(command, "--root", str(root), "--text")
            assert text.returncode == 0, (text.stdout, text.stderr)
            assert text.stdout.startswith(f"{command}: PASS -> exit 0"), text.stdout
        message = refusal(cli("check", "--json"), "not_on_this_development_line")
        assert "use archkeel validate --json" in message
        assert "not available in ArchKeel 5.0 yet" in message
        for command in ("guide", "story", "view"):
            assert f"unknown command {command!r}" in refusal(
                cli(command, "--json"), "invalid_input"
            )
        removed = cli("validate", "--root", str(root), "--native-core", "--json")
        message = refusal(removed, "not_on_this_development_line")
        assert "--native-core" in message and "no release has it" in message, message
        skill = cli("skill", "install", "codex", "--root", str(root), "--json")
        assert skill.returncode == 0, (skill.stdout, skill.stderr)
        installed = (root / ".agents/skills/archkeel/SKILL.md").read_text(encoding="utf-8")
        assert "archkeel validate" in installed


if __name__ == "__main__":
    files_of_the_package()
    commands()
