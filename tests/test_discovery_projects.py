# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Observe real project layouts through Core without a configuration or contract."""

from pathlib import Path

import pytest
from discovery_support import discover

from archkeel.exchange.core_json import CoreRefused


def _write(root: Path, files: dict[str, str]) -> None:
    for name, body in files.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(body, encoding="utf-8")


def test_same_directory_is_not_same_source(tmp_path: Path, release_core: Path) -> None:
    _write(
        tmp_path,
        {
            "Cargo.toml": '[package]\nname="engine"\nversion="0.1.0"\n',
            "src/lib.rs": "pub fn compute() {}",
            "tsconfig.json": '{"include":["src/**/*.ts"]}',
            "src/main.ts": "export const run = 1;",
            "pyproject.toml": '[project]\nname="app"\nrequires-python=">=3.9"\n'
            '[tool.maturin]\npython-source="python"\n',
            "python/app/__init__.py": "VALUE = 1",
            "python/tools/build.py": "def build(): pass",
        },
    )
    parts = discover(tmp_path, release_core)["explorer"]
    paths = {part["language"]: {f["path"] for f in part["files"]} for part in parts}
    assert len({part["part"] for part in parts}) == 3
    assert paths["python"] == {"python/app/__init__.py", "python/tools/build.py"}
    assert paths["typescript"] == {"src/main.ts"}
    assert "src/lib.rs" in paths["rust"]


def test_bad_child_is_visible_and_cannot_create_empty_success(
    tmp_path: Path, release_core: Path
) -> None:
    _write(tmp_path, {"broken/Cargo.toml": "[not valid"})
    with pytest.raises(CoreRefused, match="broken/Cargo.toml"):
        discover(tmp_path, release_core)
    _write(tmp_path, {"tsconfig.json": '{"include":["src"]}', "src/a.ts": "export const a=1;"})
    frame = discover(tmp_path, release_core)
    assert frame["explorer"][0]["files"][0]["path"] == "src/a.ts"
    assert any(
        g["kind"] == "project_gap" and "broken/Cargo.toml" in g["reason"]
        for g in frame["collection_gaps"]
    )


def test_siblings_cannot_claim_another_projects_sources(tmp_path: Path, release_core: Path) -> None:
    _write(
        tmp_path,
        {
            "a/pyproject.toml": '[tool.maturin]\npython-source="../b/src"\n',
            "b/pyproject.toml": '[project]\nname="worker"\n',
            "b/src/worker/__init__.py": "VALUE = 1",
            "mobile/pubspec.yaml": "version: 1.0.0\n",
        },
    )
    frame = discover(tmp_path, release_core)
    assert [part["part"] for part in frame["explorer"]] == ["b"]
    assert {g["subjects"][0] for g in frame["collection_gaps"] if g["kind"] == "project_gap"} == {
        "a/pyproject.toml",
        "mobile/pubspec.yaml",
    }


def test_nested_calls_and_project_local_scripts(tmp_path: Path, release_core: Path) -> None:
    for prefix, name in [("", "parent"), ("worker/", "child")]:
        _write(
            tmp_path,
            {
                f"{prefix}pyproject.toml": f'[project]\nname="{name}"\n'
                f'[project.scripts]\n{name}="{name}.api:main"\n',
                f"{prefix}src/{name}/__init__.py": "",
                f"{prefix}src/{name}/provider.py": "def factory(): return object()",
                f"{prefix}src/{name}/api.py": f"from {name}.provider import factory\n"
                "def main(): return factory().get_config()",
            },
        )
    frame = discover(tmp_path, release_core)
    assert len(frame["explorer"]) == 2
    for part in frame["explorer"]:
        expected = "child" if part["part"] == "worker" else "parent"
        assert [item["name"] for item in part["entry_points"]["entries"]] == [expected]


def test_unusable_siblings_have_separate_manifest_diagnostics(
    tmp_path: Path, release_core: Path
) -> None:
    _write(
        tmp_path,
        {
            "Cargo.toml": '[package]\nname="engine"\nversion="0.1.0"\n',
            "src/lib.rs": "pub fn compute() {}",
            "web/tsconfig.json": '{"include":["missing/*.ts"]}',
            "api/pyproject.toml": '[tool.maturin]\npython-source="missing"\n',
            "legacy/pyproject.toml": '[project]\nname="legacy"\nrequires-python="<3.10"\n',
            "legacy/src/legacy/__init__.py": "VALUE=1",
        },
    )
    frame = discover(tmp_path, release_core)
    assert [part["language"] for part in frame["explorer"]] == ["rust"]
    paths = {g["subjects"][0] for g in frame["collection_gaps"] if g["kind"] == "project_gap"}
    assert paths == {"web/tsconfig.json", "api/pyproject.toml", "legacy/pyproject.toml"}


def test_unmapped_rust_source_can_be_observed_by_its_own_project(
    tmp_path: Path, release_core: Path
) -> None:
    _write(
        tmp_path,
        {
            "Cargo.toml": '[package]\nname="engine"\nversion="0.1.0"\n'
            '[workspace]\nexclude=["sample"]\n',
            "src/lib.rs": "pub fn compute() {}",
            "sample/Cargo.toml": '[package]\nname="sample"\nversion="0.1.0"\n',
            "sample/src/main.rs": "fn main() {}",
        },
    )
    frame = discover(tmp_path, release_core)
    path = "sample/src/main.rs"
    assert path in frame["coverage"][0]["selected_files"]
    owners = [p["part"] for p in frame["explorer"] if any(f["path"] == path for f in p["files"])]
    assert owners == ["sample"]
