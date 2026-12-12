# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Optional `archkeel.toml` end-to-end Explorer/Studio routing and `init` manifest parsing."""

from __future__ import annotations

import json
import subprocess
from pathlib import Path

import pytest

from archkeel.cli import core_explorer, core_only, init_areas, init_binding
from archkeel.cli.core_binding import ProjectRoot, RootMode
from archkeel.cli.init_areas import NothingToDraft
from archkeel.explorer_queries import query

GIT = ["git", "-c", "user.email=test@example.invalid", "-c", "user.name=Test"]


def _commit(root: Path) -> None:
    for step in (["init", "-q"], ["add", "-A"], ["commit", "-qm", "init"]):
        subprocess.run(
            ["git", *step] if step[0] != "commit" else [*GIT, *step],
            cwd=root,
            check=True,
        )


def _write_single_part_python(root: Path, *, with_root_scan: bool) -> None:
    (root / "docs").mkdir(parents=True, exist_ok=True)
    (root / "docs" / "target.md").write_text("# Target\n", encoding="utf-8")
    (root / "src" / "app" / "core").mkdir(parents=True, exist_ok=True)
    (root / "src" / "app" / "__init__.py").write_text("", encoding="utf-8")
    (root / "src" / "app" / "core" / "__init__.py").write_text("", encoding="utf-8")
    (root / "src" / "app" / "core" / "mod.py").write_text(
        "def run() -> int:\n    return 1\n", encoding="utf-8"
    )
    (root / "pyproject.toml").write_text(
        '[project]\nname = "app"\nversion = "0.1.0"\nrequires-python = ">=3.11"\n',
        encoding="utf-8",
    )
    contract: dict[str, object] = {
        "schema": "archkeel-contract-6",
        "id": "app",
        "responsibilities": ["Own app."],
        "rules": [
            {
                "id": "REQUIRES",
                "kind": "complete_requires",
                "rationale": "Only granted imports.",
                "provenance": ["docs/target.md"],
                "decided_by": "architect",
            },
            {
                "id": "CYCLES",
                "kind": "no_component_cycles",
                "rationale": "No cycles.",
                "provenance": ["docs/target.md"],
                "decided_by": "architect",
            },
        ],
    }
    if with_root_scan:
        contract["scan"] = {"language": "python", "roots": ["src"], "namespace": "app"}
    (root / ".archkeel.json").write_text(json.dumps(contract), encoding="utf-8")
    (root / "src" / "app" / "core" / ".archkeel.json").write_text(
        json.dumps(
            {
                "schema": "archkeel-contract-6",
                "id": "core",
                "responsibilities": ["Own core."],
            }
        ),
        encoding="utf-8",
    )
    _commit(root)


def _write_multipart_repo_without_toml(root: Path) -> None:
    (root / "docs").mkdir(parents=True, exist_ok=True)
    (root / "docs" / "target.md").write_text("# Target\n", encoding="utf-8")
    # Mirror ArchKeel's own root contract: `scan.exclude` only, no root `language`/`roots`.
    (root / ".archkeel.json").write_text(
        json.dumps(
            {
                "schema": "archkeel-contract-6",
                "id": "shop",
                "responsibilities": ["Hold parts."],
                "scan": {"exclude": ["fixtures"]},
                "rules": [
                    {
                        "id": "REQUIRES",
                        "kind": "complete_requires",
                        "rationale": "Granted only.",
                        "provenance": ["docs/target.md"],
                        "decided_by": "architect",
                    },
                    {
                        "id": "CYCLES",
                        "kind": "no_component_cycles",
                        "rationale": "Acyclic.",
                        "provenance": ["docs/target.md"],
                        "decided_by": "architect",
                    },
                ],
            }
        ),
        encoding="utf-8",
    )
    parts_spec: list[tuple[str, str, str, dict[str, object]]] = [
        ("alpha", "a", "def run() -> int:\n    return 1\n", {"modules": ["a.x"]}),
        (
            "beta",
            "b",
            "import a.x\n\ndef go() -> int:\n    return a.x.run()\n",
            {
                "requires": [
                    {
                        "component": "alpha",
                        "rationale": "Call alpha.",
                        "through": [],
                        "modules": ["a.x"],
                    }
                ]
            },
        ),
    ]
    for part, pkg, body, extra in parts_spec:
        (root / part / pkg).mkdir(parents=True)
        (root / part / "pyproject.toml").write_text(
            f'[project]\nname = "{pkg}"\nrequires-python = ">=3.11"\n', encoding="utf-8"
        )
        (root / part / pkg / "__init__.py").write_text("", encoding="utf-8")
        mod = "x.py" if pkg == "a" else "y.py"
        (root / part / pkg / mod).write_text(body, encoding="utf-8")
        node: dict[str, object] = {
            "schema": "archkeel-contract-6",
            "id": part,
            "responsibilities": [f"Own {part}."],
            **extra,
        }
        (root / part / ".archkeel.json").write_text(json.dumps(node), encoding="utf-8")
    _commit(root)


def _run_explore_once(
    argv: list[str],
    release_core: Path,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> tuple[int, dict[str, object], str, dict[str, object]]:
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path / "cache"))
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    observed: dict[str, object] = {}

    def capture_launch(
        options: object,
        mode: object,
        project: ProjectRoot,
        _binary: Path,
        _snapshot: object,
        path: Path,
        _rescan: object,
    ) -> int:
        observed["options"] = options
        observed["root"] = project.path
        observed["overview"] = query(path, project.path, "overview", {})
        observed["verdict"] = query(path, project.path, "verdict", {})
        print(
            json.dumps({"outcome": "completed", "snapshot": str(path), "root": str(project.path)})
        )
        return 0

    monkeypatch.setattr(core_explorer, "_launch_snapshot", capture_launch)
    code = core_only.run([*argv, "--no-open", "--port", "0", "--json"])
    captured = capsys.readouterr()
    return code, json.loads(captured.out), captured.err, observed


def test_explore_system_without_root_toml_runs_system_verification(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    repo = tmp_path / "multi"
    _write_multipart_repo_without_toml(repo)
    target_called = False

    def fail_if_target(*_args: object, **_kwargs: object) -> int:
        nonlocal target_called
        target_called = True
        raise AssertionError("--system must never fall back to Target mode")

    monkeypatch.setattr(core_explorer, "launch_target", fail_if_target)
    code, doc, err, observed = _run_explore_once(
        ["explore", "--system", "--root", str(repo)],
        release_core,
        tmp_path,
        monkeypatch,
        capsys,
    )
    assert code == 0, doc
    assert not target_called
    assert "Target mode" not in err
    verdict = observed["verdict"]
    assert isinstance(verdict, dict) and verdict["status"] == "PASS", verdict

    # Negative control: --system on a contractless repo refuses via Core, never Target mode.
    empty = tmp_path / "empty"
    empty.mkdir()
    (empty / "README.md").write_text("empty\n", encoding="utf-8")
    _commit(empty)
    bad_code, bad_doc, bad_err, _ = _run_explore_once(
        ["explore", "--system", "--root", str(empty)],
        release_core,
        tmp_path,
        monkeypatch,
        capsys,
    )
    assert bad_code == 2, bad_doc
    assert not target_called
    assert "Target mode" not in bad_err


def test_explore_discovery_without_toml_delegates_admission_to_core(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    # Duplicate manifest list must not exist in Shell.
    assert not hasattr(ProjectRoot, "can_discover_without_config")

    # Positive control: deterministic single-language Python repo without archkeel.toml.
    single = tmp_path / "single"
    (single / "src" / "app").mkdir(parents=True)
    (single / "pyproject.toml").write_text(
        '[project]\nname = "app"\nversion = "0.1.0"\nrequires-python = ">=3.11"\n',
        encoding="utf-8",
    )
    (single / "src" / "app" / "__init__.py").write_text("", encoding="utf-8")
    (single / "src" / "app" / "mod.py").write_text("x = 1\n", encoding="utf-8")
    _commit(single)
    code, doc, _, observed = _run_explore_once(
        ["explore", "--discovery", "--root", str(single)],
        release_core,
        tmp_path,
        monkeypatch,
        capsys,
    )
    assert code == 0, doc
    overview = observed["overview"]
    assert isinstance(overview, dict) and overview["artifact"]["kind"] == "discovery"

    limit = 1 << 20
    cargo = b'[package]\nname = "app"\nversion = "0.1.0"\n#'
    for size, reason in [
        (limit, "ambiguous project layout"),
        (limit + 1, "Cargo.toml is too large"),
    ]:
        ambig = tmp_path / str(size)
        (ambig / "src" / "app").mkdir(parents=True)
        (ambig / "pyproject.toml").write_text('[project]\nname = "app"\n', encoding="utf-8")
        (ambig / "Cargo.toml").write_bytes(cargo.ljust(size))
        (ambig / "src" / "app" / "__init__.py").touch()
        _commit(ambig)
        code, doc, _, observed = _run_explore_once(
            ["explore", "--discovery", "--root", str(ambig)],
            release_core,
            tmp_path,
            monkeypatch,
            capsys,
        )
        assert code == 2, doc
        assert reason in str(doc["refusal"])
        assert not observed


def test_studio_dot_opens_target_mode_for_container_root_and_verification_for_root_scan(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    # 1. Container/multi-part root without root scan (scan.exclude only) opens Target mode.
    container = tmp_path / "container"
    _write_multipart_repo_without_toml(container)
    monkeypatch.chdir(container)
    code_target, doc_target, err_target, observed_target = _run_explore_once(
        ["studio", "."],
        release_core,
        tmp_path,
        monkeypatch,
        capsys,
    )
    assert code_target == 0, doc_target
    assert "Target mode" in err_target
    overview_target = observed_target["overview"]
    assert isinstance(overview_target, dict) and overview_target["artifact"]["kind"] == "target"

    # 2. Root contract declaring `scan` without archkeel.toml runs Verification directly.
    scanned = tmp_path / "scanned"
    _write_single_part_python(scanned, with_root_scan=True)
    monkeypatch.chdir(scanned)
    code_verify, doc_verify, err_verify, observed_verify = _run_explore_once(
        ["studio", "."],
        release_core,
        tmp_path,
        monkeypatch,
        capsys,
    )
    assert code_verify == 0, doc_verify
    assert "Target mode" not in err_verify
    verdict = observed_verify["verdict"]
    assert isinstance(verdict, dict) and verdict["status"] == "PASS", verdict


def test_contractless_refusals_do_not_claim_discovery_needs_config(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    empty = tmp_path / "contractless"
    empty.mkdir()
    monkeypatch.chdir(empty)
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)

    code_studio = core_only.run(["studio", ".", "--json"])
    doc_studio = json.loads(capsys.readouterr().out)
    assert code_studio == 2, doc_studio
    message = str(doc_studio["refusal"]["message"])
    assert "archkeel explore --discovery" in message
    assert "Discovery needs a scan configuration" not in message
    assert "use --config" not in message

    code_validate = core_only.run(["validate", "--root", str(empty), "--text"])
    text_validate = capsys.readouterr().out
    assert code_validate == 2, text_validate
    assert "archkeel explore --discovery" in text_validate
    assert "Discovery needs a scan configuration" not in text_validate
    assert "--discovery --config" not in text_validate


def test_project_root_tsconfig_checks_root_contract_when_toml_absent(tmp_path: Path) -> None:
    project = ProjectRoot(tmp_path, RootMode.EXPLICIT)
    assert project.tsconfig() == "tsconfig.json"

    # Root `.archkeel.json` with exclude-only `scan` does not declare a measuring area.
    (tmp_path / ".archkeel.json").write_text(
        json.dumps({"schema": "archkeel-contract-6", "id": "root", "scan": {"exclude": ["dist"]}}),
        encoding="utf-8",
    )
    assert project.root_contract_scan() is None
    assert project.tsconfig() == "tsconfig.json"

    # Root `.archkeel.json` declaring `scan.tsconfig` is used when `archkeel.toml` is absent.
    (tmp_path / ".archkeel.json").write_text(
        json.dumps(
            {
                "schema": "archkeel-contract-6",
                "id": "web",
                "scan": {
                    "language": "typescript",
                    "roots": ["src"],
                    "namespace": "web",
                    "tsconfig": "web/tsconfig.app.json",
                },
            }
        ),
        encoding="utf-8",
    )
    assert project.root_contract_scan() is not None
    assert project.tsconfig() == "web/tsconfig.app.json"

    # `archkeel.toml` takes precedence over `.archkeel.json` when present.
    (tmp_path / "archkeel.toml").write_text(
        '[scan]\ntsconfig = "override/tsconfig.json"\n', encoding="utf-8"
    )
    assert project.tsconfig() == "override/tsconfig.json"


def test_init_cargo_toml_uses_tomllib_for_workspaces_and_crates(tmp_path: Path) -> None:
    # Dead `_text` helper must be removed from init_binding.
    assert not hasattr(init_binding, "_text")

    # Workspace with single quotes, inline comments, commented-out members, and decoy table keys.
    ws = tmp_path / "ws"
    (ws / "crates" / "core-a" / "src").mkdir(parents=True)
    (ws / "crates" / "util" / "src").mkdir(parents=True)
    (ws / "Cargo.toml").write_text(
        "[workspace]\n"
        "members = [\n"
        '  # "crates/commented-out",\n'
        "  'crates/core-a',\n"
        "  'crates/util', # trailing comment\n"
        "]\n",
        encoding="utf-8",
    )
    (ws / "crates" / "core-a" / "Cargo.toml").write_text(
        "[package]\nname = 'core-a' # inline comment\nversion = '0.1.0'\n",
        encoding="utf-8",
    )
    (ws / "crates" / "util" / "Cargo.toml").write_text(
        "[dependencies]\nname = 'decoy'\n[package]\nname = 'util'\n",
        encoding="utf-8",
    )
    layout = init_areas._rust_layout(ws, ws)
    assert layout is not None
    assert [part.label for part in layout.parts] == ["core_a", "util"]
    # Crate inside workspace must be recognized as in-workspace via tomllib (even dotted workspace).
    assert init_areas._in_workspace(ws, ws / "crates" / "core-a")
    assert init_areas._rust_layout(ws, ws / "crates" / "core-a") is None

    # Dotted workspace key in parent manifest also marks child crate as in-workspace.
    dotted = tmp_path / "dotted"
    (dotted / "sub" / "src").mkdir(parents=True)
    (dotted / "Cargo.toml").write_text("workspace.members = ['sub']\n", encoding="utf-8")
    (dotted / "sub" / "Cargo.toml").write_text("[package]\nname = 'sub'\n", encoding="utf-8")
    (dotted / "sub" / "src" / "lib.rs").write_text("", encoding="utf-8")
    assert init_areas._in_workspace(dotted, dotted / "sub")

    # Single crate: `build = false` suppresses `build_script` even with `build.rs`; custom `[lib]`.
    crate = tmp_path / "single_crate"
    (crate / "src").mkdir(parents=True)
    (crate / "Cargo.toml").write_text(
        "[package]\nname = 'demo-app'\nbuild = false\n[lib]\npath = 'src/entry.rs'\n",
        encoding="utf-8",
    )
    (crate / "src" / "entry.rs").write_text("mod api;\n", encoding="utf-8")
    (crate / "src" / "api.rs").write_text("pub fn go() {}\n", encoding="utf-8")
    (crate / "build.rs").write_text("fn main() {}\n", encoding="utf-8")
    single_layout = init_areas._rust_layout(crate, crate)
    assert single_layout is not None
    root_part = next(p for p in single_layout.parts if p.label == "root")
    assert all("build_script" not in mod for mod in root_part.modules)

    # Single crate with custom `build = "custom_build.rs"` includes `build_script`.
    (crate / "Cargo.toml").write_text(
        "[package]\nname = 'demo-app'\nbuild = 'custom_build.rs'\n[lib]\npath = 'src/entry.rs'\n",
        encoding="utf-8",
    )
    custom_layout = init_areas._rust_layout(crate, crate)
    assert custom_layout is not None
    custom_root = next(p for p in custom_layout.parts if p.label == "root")
    assert any("build_script" in mod for mod in custom_root.modules)

    # Negative control: malformed Cargo.toml refuses cleanly with NothingToDraft.
    broken = tmp_path / "broken_cargo"
    broken.mkdir()
    (broken / "Cargo.toml").write_text("[package\nname = 'oops'\n", encoding="utf-8")
    with pytest.raises(NothingToDraft, match="not valid TOML"):
        init_areas._rust_layout(broken, broken)


@pytest.mark.parametrize(
    ("pubspec", "expected"),
    [
        ("name: my_app\n", "my_app"),
        ('name: "my_app"\n', "my_app"),
        ("name: 'my_app'\n", "my_app"),
        ("name: my_app # inline comment\n", "my_app"),
        ('name: "my_app" # double quoted with comment\n', "my_app"),
        ("name: 'my_app' # single quoted with comment\n", "my_app"),
        ('\ufeffname: "bom_app"\r\nversion: 1.0.0\r\n', "bom_app"),
    ],
)
def test_init_dart_pubspec_accepts_quoted_and_commented_names(
    tmp_path: Path, pubspec: str, expected: str
) -> None:
    pkg = tmp_path / "dart_pkg"
    (pkg / "lib").mkdir(parents=True)
    (pkg / "pubspec.yaml").write_text(pubspec, encoding="utf-8")
    (pkg / "lib" / "main.dart").write_text("void main() {}\n", encoding="utf-8")
    layout = init_areas._dart_layout(pkg, pkg)
    assert layout.namespace == expected


@pytest.mark.parametrize(
    "pubspec",
    [
        "name: \"my_app'\n",
        "# name: commented_out\n",
        'name: ""\n',
        "name: my_app#no_space_before_hash\n",
        "  name: indented_only\n",
    ],
)
def test_init_dart_pubspec_rejects_malformed_names(tmp_path: Path, pubspec: str) -> None:
    pkg = tmp_path / "bad_dart"
    (pkg / "lib").mkdir(parents=True)
    (pkg / "pubspec.yaml").write_text(pubspec, encoding="utf-8")
    (pkg / "lib" / "main.dart").write_text("void main() {}\n", encoding="utf-8")
    with pytest.raises(NothingToDraft, match="no pubspec name"):
        init_areas._dart_layout(pkg, pkg)
