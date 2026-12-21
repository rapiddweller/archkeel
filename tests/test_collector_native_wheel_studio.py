# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Studio asset packaging in the native wheel build."""

from __future__ import annotations

import json
import os
import shutil
import zipfile
from pathlib import Path

import pytest
from test_collector_native_wheel import ROOT, _build, _executable, hook

ARTIFACTS = [
    "/src/archkeel/cli/assets/explorer-app.js",
    "/src/archkeel/cli/assets/explorer-app.css",
    "/src/archkeel/cli/assets/explorer-react-flow-licenses.txt",
    "/src/archkeel/cli/assets/api/studio-api.js",
]
posix_only = pytest.mark.skipif(os.name == "nt", reason="The stand-in tools are shell scripts")


def _studio_checkout(root: Path, *, assets: bool, interrupted: bool = True) -> tuple[Path, Path]:
    """Make a project that has the layout of the checkout, and a PATH folder with stand-in tools.

    The stand-in `npm` logs its arguments and writes the files of a finished install. An
    interrupted install is an existing but empty `node_modules`.
    """
    for package in ("src/studio", "tools/browser-runtime"):
        (root / package).mkdir(parents=True)
        (root / package / "package.json").write_text("{}")
        if interrupted:
            (root / package / "node_modules").mkdir()
    (root / "src/archkeel").mkdir(parents=True)
    (root / "src/archkeel/__init__.py").write_text("")
    (root / ".gitignore").write_text("src/archkeel/cli/assets/\n")
    (root / "pyproject.toml").write_text(
        '[build-system]\nrequires = ["hatchling"]\nbuild-backend = "hatchling.build"\n'
        '[project]\nname = "stub"\nversion = "0.0.0"\n'
        f"[tool.hatch.build]\nartifacts = {json.dumps(ARTIFACTS)}\n"
        '[tool.hatch.build.targets.wheel]\npackages = ["src/archkeel"]\n'
        '[tool.hatch.build.targets.wheel.hooks.custom]\npath = "hatch_build.py"\n'
    )
    shutil.copyfile(ROOT / "src/engine/hatch_build.py", root / "hatch_build.py")
    # A stand-in for tools/studio_ui.py that writes every asset into its own checkout.
    (root / "tools").mkdir(exist_ok=True)
    (root / "tools/studio_ui.py").write_text(
        "from pathlib import Path\n"
        f"for name in {[a.rsplit('assets/', 1)[1] for a in ARTIFACTS]!r}:\n"
        "    target = Path(__file__).parents[1] / 'src/archkeel/cli/assets' / name\n"
        "    target.parent.mkdir(parents=True, exist_ok=True)\n"
        "    target.write_text('built')\n"
    )
    if assets:
        for artifact in ARTIFACTS:
            target = root / artifact.lstrip("/")
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_text("old")
    tools = root / "stand-in-tools"
    tools.mkdir()
    log = tools / "npm.log"
    for name, body in {
        "node": "",
        "npm": f'echo "$@" >> "{log}"\n'
        'mkdir -p "$3/node_modules/json-schema-to-typescript" "$3/node_modules/typescript/lib"\n'
        'touch "$3/node_modules/json-schema-to-typescript/package.json"\n'
        'touch "$3/node_modules/typescript/lib/typescript.js"\n',
    }.items():
        tool = tools / name
        tool.write_text(f"#!/bin/sh\n{body}")
        tool.chmod(0o755)
    return root, tools


@posix_only
def test_missing_studio_assets_are_built_by_the_one_studio_builder(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    # #2639: a clean Git checkout has no assets, because Git ignores them.
    root, tools = _studio_checkout(tmp_path / "clean", assets=False)
    monkeypatch.setenv("PATH", f"{tools}{os.pathsep}{os.environ['PATH']}")
    assert hook.studio_assets(root) == [a.rsplit("assets/", 1)[1] for a in ARTIFACTS]
    hook.ensure_studio_assets(root)
    assert all((root / a.lstrip("/")).read_text() == "built" for a in ARTIFACTS)
    # An empty `node_modules` is an interrupted install: both packages get a full install.
    log = (tools / "npm.log").read_text().splitlines()
    assert len(log) == 2 and all("--include=dev" in line for line in log), log
    # Present assets are not built again, and a finished install is not repeated.
    kept, tools = _studio_checkout(tmp_path / "kept", assets=True)
    monkeypatch.setenv("PATH", f"{tools}{os.pathsep}{os.environ['PATH']}")
    hook.ensure_studio_assets(kept)
    assert (kept / ARTIFACTS[0].lstrip("/")).read_text() == "old"
    assert not (tools / "npm.log").exists()


def test_a_wheel_without_studio_assets_and_without_a_builder_is_refused(tmp_path: Path) -> None:
    (tmp_path / "pyproject.toml").write_text(
        f"[tool.hatch.build]\nartifacts = {json.dumps(ARTIFACTS)}\n"
    )
    with pytest.raises(ValueError, match=r"must carry the Studio assets.*explorer-app\.js"):
        hook.ensure_studio_assets(tmp_path)


@posix_only
def test_a_missing_node_refuses_the_wheel_with_the_remedy(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root, _ = _studio_checkout(tmp_path, assets=False)
    monkeypatch.setenv("PATH", str(tmp_path / "empty"))
    with pytest.raises(ValueError, match="Install Node.js 22"):
        hook.ensure_studio_assets(root)
    assert not (root / ARTIFACTS[0].lstrip("/")).exists()


@posix_only
def test_a_wheel_from_a_clean_checkout_carries_the_four_studio_assets(tmp_path: Path) -> None:
    root, tools = _studio_checkout(tmp_path / "project", assets=False)
    core = _executable(tmp_path / "core")
    (tmp_path / "THIRD_PARTY_NOTICES").write_text("Prebuilt test core notices.\n", encoding="utf-8")
    built = _build(
        tmp_path / "out",
        "--wheel",
        str(root),
        ARCHKEEL_BUNDLE_NATIVE=str(core),
        PATH=f"{tools}{os.pathsep}{os.environ['PATH']}",
    )
    assert built.returncode == 0, built.stderr
    (wheel,) = (tmp_path / "out").glob("*.whl")
    with zipfile.ZipFile(wheel) as archive:
        members = set(archive.namelist())
    assert {a.lstrip("/").removeprefix("src/") for a in ARTIFACTS} <= members
    assert "--include=dev" in (tools / "npm.log").read_text()
