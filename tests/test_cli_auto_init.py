# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Verification never drafts files. Explicit init does not overwrite existing files."""

import json
import os
import subprocess
import sys
from pathlib import Path

import pytest

from archkeel.cli import core_only, init_discovery
from archkeel.cli.commands import Command as CoreCommand
from archkeel.cli.core_arguments import Options, OutputMode
from tests.plant_project import plant

GIT = ["git", "-c", "user.email=a@b", "-c", "user.name=a"]
CRATE = '[package]\nname = "{}"\nversion = "0.1.0"\nedition = "2021"\n'
IMPORT = 'import {a} from "../../api-core/src/index";\nexport const w = a;\n'
CONFIG = '{"compilerOptions": {"strict": true, "noEmit": true}, '


def commit(root: Path) -> Path:
    subprocess.run(["git", "init", "-q"], cwd=root, check=True)
    subprocess.run([*GIT, "add", "-A"], cwd=root, check=True)
    subprocess.run([*GIT, "commit", "-qm", "plant"], cwd=root, check=True)
    return root


def write(root: Path, files: dict[str, str]) -> Path:
    for name, text in files.items():
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        (root / name).write_text(text, encoding="utf-8")
    return root


def several_packages(root: Path) -> Path:
    write(root, {f"src/{n}/__init__.py": "" for n in ("alpha", "beta", "gamma")})
    write(
        root,
        {
            "src/alpha/a.py": "from beta import x\n",
            "src/beta/x.py": "x = 1\n",
        },
    )
    write(
        root,
        {"pyproject.toml": '[project]\nname = "p"\nversion = "0"\nrequires-python = ">=3.11"\n'},
    )
    return commit(root)


def cargo_workspace(root: Path) -> Path:
    write(
        root,
        {
            "Cargo.toml": '[workspace]\nmembers = ["crates/core-a", "crates/util"]\n',
            "crates/core-a/Cargo.toml": CRATE.format("core-a")
            + '[dependencies]\nutil = { path = "../util" }\n',
            "crates/core-a/src/lib.rs": "pub fn run() -> i32 { util::one() }\n",
            "crates/util/Cargo.toml": CRATE.format("util"),
            "crates/util/src/lib.rs": "pub fn one() -> i32 { 1 }\n",
            ".gitignore": "target\n",
        },
    )
    return commit(root)


@pytest.mark.parametrize("folder", ["top", "repository"])
@pytest.mark.parametrize("members", ['"one", "two"', '".", "one", "two"'])
@pytest.mark.parametrize(
    "linked_root",
    [False, pytest.param(True, marks=pytest.mark.skipif(os.name == "nt", reason="needs symlinks"))],
)
def test_init_drafts_the_root_package_of_a_workspace(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
    folder: str,
    members: str,
    linked_root: bool,
) -> None:
    root = write(
        tmp_path / folder,
        {
            "Cargo.toml": CRATE.format("top") + f"[workspace]\nmembers = [{members}]\n",
            "src/lib.rs": "pub fn top() {}\n",
            "one/Cargo.toml": CRATE.format("one"),
            "one/src/lib.rs": "pub fn one() {}\n",
            "two/Cargo.toml": CRATE.format("two"),
            "two/src/lib.rs": "pub fn two() {}\n",
        },
    )
    commit(root)
    if linked_root:
        linked = tmp_path / "linked"
        linked.symlink_to(root, target_is_directory=True)
        root = linked
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    monkeypatch.setattr(init_discovery, "locate_core", lambda: release_core)
    code, text = run(capsys, root, "init", "--json")
    assert code == 0, text
    files = json.loads(text)["files"]
    assert sorted(files) == sorted(
        [
            "archkeel.toml",
            ".archkeel.json",
            "src/.archkeel.json",
            "one/.archkeel.json",
            "two/.archkeel.json",
        ]
    )
    ids = [
        json.loads((root / name).read_text())["id"]
        for name in files
        if name.endswith(".archkeel.json")
    ]
    assert len(set(ids)) == 4
    config = (root / "archkeel.toml").read_text()
    assert "# Rust examples and tests are excluded from the scan." in config
    assert "exclude_test_sources = true" in config


def test_init_refuses_a_root_package_with_a_custom_lib_outside_src(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    root = write(
        tmp_path / "workspace",
        {
            "Cargo.toml": CRATE.format("top")
            + '[lib]\npath = "top.rs"\n[workspace]\nmembers = ["one"]\n',
            "top.rs": "pub fn top() {}\n",
            "src/unrelated.rs": "pub fn unrelated() {}\n",
            "one/Cargo.toml": CRATE.format("one"),
            "one/src/lib.rs": "pub fn one() {}\n",
        },
    )
    commit(root)
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    monkeypatch.setattr(init_discovery, "locate_core", lambda: release_core)
    code, text = run(capsys, root, "init", "--text")
    assert code == 2, text
    assert "top.rs" in text and "write the contract by hand" in text.lower()
    assert not (root / ".archkeel.json").exists()


def test_root_workspace_draft_owns_the_selected_files(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    root = write(
        tmp_path / "workspace",
        {
            "Cargo.toml": CRATE.format("top") + '[workspace]\nmembers = ["one", "two"]\n',
            "src/lib.rs": "pub fn top() {}\n",
            "build.rs": "fn main() {}\n",
            "examples/demo.rs": "fn main() {}\n",
            "tests/check.rs": "#[test] fn check() {}\n",
            "one/Cargo.toml": CRATE.format("one"),
            "one/src/lib.rs": "pub fn one() {}\n",
            "two/Cargo.toml": CRATE.format("two"),
            "two/src/lib.rs": "pub fn two() {}\n",
        },
    )
    commit(root)
    monkeypatch.setenv("ARCHKEEL_ALLOW_BUILD", "0")
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    monkeypatch.setattr(init_discovery, "locate_core", lambda: release_core)
    code, text = run(capsys, root, "init", "--json")
    assert code == 0, text
    subprocess.run([*GIT, "add", "-A"], cwd=root, check=True)
    subprocess.run([*GIT, "commit", "-qm", "draft"], cwd=root, check=True)
    code, text = run(capsys, root, "report", "--json", "--topology")
    assert code == 3, text
    frame = json.loads(text)["frame"]
    topology = frame["topology"]
    assert not topology["truncated"]
    modules = topology["modules"]
    owners = {row["path"]: row["component"] for row in modules}
    assert len(owners) == len(modules)
    assert all(row["ownership"] == "owned" for row in modules)
    assert owners == {
        "Cargo.toml": "workspace",
        "build.rs": "workspace",
        "src/lib.rs": "top",
        "one/Cargo.toml": "one",
        "one/src/lib.rs": "one",
        "two/Cargo.toml": "two",
        "two/src/lib.rs": "two",
    }
    assert set(frame["coverage"][0]["selected_files"]) == set(owners)
    assert frame["rules"]["FIXED-RUNTIME-LOAD"] == ["fixed_runtime_load", "PASS"]
    assert frame["rules"]["WINDOWS-ACCEPTED"] == ["windows_accepted", "UNKNOWN"]


def node_workspace(root: Path) -> Path:
    write(
        root,
        {
            "package.json": '{"name": "mono", "private": true, "workspaces": ["packages/*"]}',
            "packages/web/package.json": '{"name": "@m/web", "version": "1.0.0"}',
            "packages/api-core/package.json": '{"name": "@m/api-core", "version": "1.0.0"}',
            "packages/web/src/index.ts": IMPORT,
            "packages/api-core/src/index.ts": "export const a = 1;\n",
            "tsconfig.json": CONFIG + '"include": ["packages/**/*.ts"]}',
            ".gitignore": "node_modules\n",
        },
    )
    return commit(root)


def run(capsys: pytest.CaptureFixture[str], root: Path, *argv: str) -> tuple[int, str]:
    code = core_only.run([*argv, "--root", str(root)])
    return code, capsys.readouterr().out


def drafted(root: Path) -> set[str]:
    names = ("archkeel.toml", "architecture-contract.json", "docs/architecture/architecture.md")
    return {name for name in names if (root / name).exists()}


def test_verification_selects_config_without_changing_caller_options(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = plant(tmp_path)
    options = Options(command=CoreCommand.VALIDATE, root=root)
    selected: list[tuple[str, str]] = []

    def scan(options, project, binary, mode):
        selected.append((options.config, project.config))
        return 0

    monkeypatch.setattr(core_only, "locate_core", lambda: Path("core"))
    monkeypatch.setattr(core_only, "_scan", scan)
    assert core_only._decide(options, OutputMode.JSON) == 2
    assert selected == []
    assert options.config == "archkeel.toml"


@pytest.mark.parametrize("command", ["validate", "report"])
def test_a_project_without_configuration_is_refused_without_writing(
    tmp_path: Path, capsys: pytest.CaptureFixture[str], command: str
) -> None:
    root = plant(tmp_path)
    code, text = run(capsys, root, command, "--text")
    assert code == 2, text
    assert f"{command}: REFUSED -> exit 2" in text
    assert "archkeel init" in text and "archkeel studio --discovery" in text
    assert drafted(root) == set()


def test_the_json_refusal_has_no_verdict_or_draft(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    code, out = run(capsys, plant(tmp_path), "validate", "--json")
    document = json.loads(out)
    assert code == 2 and document["outcome"] == "command_refused"
    assert document["status"] is None
    assert "init" not in document and "frame" not in document


@pytest.mark.parametrize("command", ["validate", "report"])
def test_the_legacy_no_init_flag_still_refuses_without_writing(
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    command: str,
) -> None:
    root = plant(tmp_path)
    code, text = run(capsys, root, command, "--text", "--no-init")
    assert code == 2 and drafted(root) == set()
    assert "REFUSED" in text
    assert "archkeel init" in text
    assert "archkeel studio --discovery" in text


def test_report_refuses_without_output_in_the_real_cli(tmp_path: Path) -> None:
    root = plant(tmp_path)
    page = root / "report.html"
    result = subprocess.run(
        [
            sys.executable,
            "-m",
            "archkeel.cli",
            "report",
            "--root",
            str(root),
            "--output",
            str(page),
            "--json",
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    assert result.returncode == 2, result.stdout + result.stderr
    document = json.loads(result.stdout)
    assert document["outcome"] == "command_refused" and document["status"] is None
    assert "archkeel init" in document["refusal"]["message"]
    assert drafted(root) == set() and not page.exists()


@pytest.mark.parametrize("command", ["validate", "report"])
def test_first_run_help_names_discovery(capsys: pytest.CaptureFixture[str], command: str) -> None:
    assert core_only.run([command, "--help"]) == 0
    assert "archkeel studio --discovery" in capsys.readouterr().out


@pytest.mark.skipif(os.name == "nt" or os.geteuid() == 0, reason="needs a folder that is read-only")
def test_verification_refuses_in_a_read_only_folder_without_writing(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    root = plant(tmp_path)
    root.chmod(0o555)
    try:
        code, text = run(capsys, root, "validate", "--text")
    finally:
        root.chmod(0o755)
    assert code == 2 and drafted(root) == set() and "REFUSED" in text


def test_an_unconfigured_layout_is_refused_with_the_guide(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    root = commit(write(tmp_path, {"README.md": "x\n"}))
    code, text = run(capsys, root, "validate", "--text")
    assert code == 2 and drafted(root) == set() and "onboarding.md" in text


def test_a_folder_inside_a_repository_is_not_the_project_of_an_explicit_root(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    """`--root` names the project: a parent repository is never written into."""
    repository = plant(tmp_path)
    inner = repository / "inner"
    inner.mkdir()
    code, out = run(capsys, inner, "validate", "--json")
    assert code == 2 and "init" not in json.loads(out) and drafted(repository) == set()


@pytest.mark.parametrize("command", ["validate", "report"])
def test_a_configured_project_without_its_root_node_is_refused_and_writes_nothing(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
    command: str,
) -> None:
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    root = plant(tmp_path)
    (root / "archkeel.toml").write_text(
        '[scan]\nlanguage = "python"\nnamespace = "shop"\nroots = ["src"]\n',
        encoding="utf-8",
    )
    code, text = run(capsys, root, command, "--json")
    document = json.loads(text)
    assert code == 2 and document["outcome"] == "command_refused"
    assert document["status"] is None and "frame" not in document and "init" not in document
    assert not (root / ".archkeel.json").exists()


def test_init_drafts_a_python_layout_and_the_packages_of_a_typescript_workspace(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    monkeypatch.setattr(init_discovery, "locate_core", lambda: release_core)
    py_root = plant(tmp_path / "py")
    code, text = run(capsys, py_root, "init", "--json")
    document = json.loads(text)
    assert code == 0, document
    assert sorted(document["files"]) == sorted(
        [
            "archkeel.toml",
            ".archkeel.json",
            "src/shop/billing/.archkeel.json",
            "src/shop/catalog/.archkeel.json",
            "src/shop/orders/.archkeel.json",
        ]
    )

    ts_root = node_workspace(tmp_path / "ts")
    code, text = run(capsys, ts_root, "init", "--json")
    document = json.loads(text)
    assert code == 0, document
    packages = {f"packages/{name}/.archkeel.json" for name in ("api-core", "web")}
    assert set(document["files"]) == {".archkeel.json"} | packages
    assert drafted(ts_root) == set()


@pytest.mark.parametrize("flag", ["--preset", "--layers", "--adapters"])
def test_the_retired_preset_options_are_refused_by_name_and_write_nothing(
    tmp_path: Path, capsys: pytest.CaptureFixture[str], flag: str
) -> None:
    root = plant(tmp_path)
    code, text = run(capsys, root, "init", flag, "layered", "--json")
    refusal = json.loads(text)["refusal"]
    assert code == 2 and refusal["kind"] == "invalid_input" and flag in refusal["message"]
    assert drafted(root) == set() and not (root / ".archkeel.json").exists()


@pytest.mark.parametrize("command", ["validate", "report"])
def test_the_removed_contract_key_is_refused_by_name_and_its_absence_is_fine(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
    command: str,
) -> None:
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    root = cargo_workspace(tmp_path / "ws")
    monkeypatch.setattr(init_discovery, "locate_core", lambda: release_core)
    assert core_only.run(["init", "--root", str(root), "--json"]) == 0
    capsys.readouterr()
    config = root / "archkeel.toml"
    assert "contract" not in config.read_text()  # init writes no key
    code, text = run(capsys, root, command, "--json")
    assert "scan.contract" not in text  # absent: the run does not complain about it
    config.write_text(config.read_text() + 'contract = ".archkeel.json"\n')
    code, text = run(capsys, root, command, "--json")
    refusal = json.loads(text)["refusal"]
    assert code == 2 and refusal["kind"] == "collection_refused"
    assert "scan.contract was removed" in refusal["message"]
    assert "the contract tree is found from the root" in refusal["message"]
