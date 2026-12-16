# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A source outside the configured TypeScript roots cannot hide an import door."""

from pathlib import Path

from discovery_support import discover
from ts_validate import _validate


def test_an_import_outside_the_roots_is_not_silently_accepted(
    tmp_path: Path, release_core: Path
) -> None:
    config = (
        '[scan]\nlanguage = "typescript"\nroots = ["src/a"]\nnamespace = "app"\n'
        'tsconfig = "tsconfig.json"\n'
    )
    result = _validate(
        tmp_path,
        release_core,
        {
            "archkeel.toml": config,
            "tsconfig.json": '{"include":["src/a"]}',
            "src/a/a.ts": 'import { hidden } from "../b/b";\nexport const x = hidden;\n',
        },
    )
    assert result["status"] != "PASS", result
    assert any(
        "Local dependency outside selected source scope: src/b/b.ts" in gap["reason"]
        for gap in result["frame"]["collection_gaps"]
    ), result["frame"]


def test_discovery_uses_compiler_roots_inherited_from_a_package(
    tmp_path: Path, release_core: Path
) -> None:
    base = tmp_path / "node_modules" / "base"
    base.mkdir(parents=True)
    (base / "tsconfig.json").write_text('{"files":["../../shared/api.ts"]}')
    (tmp_path / "tsconfig.json").write_text('{"extends":"base","include":["src/**/*.ts"]}')
    for name in ("shared", "src"):
        (tmp_path / name).mkdir()
        (tmp_path / name / "api.ts").write_text("export const value = 1;")
    document = discover(tmp_path, release_core)
    assert {row["path"] for part in document["explorer"] for row in part["files"]} == {
        "shared/api.ts",
        "src/api.ts",
    }


def test_installed_runtime_needs_a_target_but_not_its_contents(
    tmp_path: Path, release_core: Path
) -> None:
    oversized = {"node_modules/pkg/index.js": " " * (4 * 1024 * 1024 + 1)}
    for name, runtime, local, expected in [
        ("external", oversized, "", "PASS"),
        ("missing", {}, "", "UNKNOWN"),
        ("both", {}, 'import "../b/b.js";', "FAIL"),
        ("local", oversized, 'import "../b/b.js";', "FAIL"),
    ]:
        result = _validate(
            tmp_path / name,
            release_core,
            {
                "tsconfig.json": '{"compilerOptions":{"module":"Node16"},"include":["src"]}',
                "src/a/a.ts": f'import {{ x }} from "pkg"; export const y = x; {local}',
                "node_modules/pkg/package.json": '{"types":"index.d.ts","main":"index.js"}',
                "node_modules/pkg/index.d.ts": "export declare const x: number;",
                **runtime,
            },
        )
        frame = result["frame"]
        assert frame["rules"]["REQUIRES"][1] == expected, frame["rules"]
        if runtime:
            assert not frame["collection_gaps"]
        else:
            [gap] = frame["collection_gaps"]
            assert gap["reason"] == "Unresolved module: pkg"
            assert frame["locations"][gap["evidence"][0]]["path"] == "src/a/a.ts"
        if local:
            [finding] = frame["details"]["REQUIRES"]
            assert (finding["source_component"], finding["target_component"]) == ("a", "b")


def test_discovery_finds_nested_projects_once(tmp_path: Path, release_core: Path) -> None:
    for name, body in {
        "apps/frontend/tsconfig.json": '{"include":["src"]}',
        "apps/frontend/src/main.ts": "export const x = 1;",
        "service/pyproject.toml": '[project]\nname="svc"\n',
        "service/src/svc/__init__.py": "x = 1",
        "engine/Cargo.toml": '[workspace]\nmembers=["worker"]\nresolver="2"\n',
        "engine/worker/Cargo.toml": '[package]\nname="worker"\nversion="0.1.0"\nedition="2021"\n',
        "engine/worker/src/lib.rs": "pub fn run() {}",
        "node_modules/vendor/tsconfig.json": "invalid",
    }.items():
        path = tmp_path / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(body, encoding="utf-8")
    frame = discover(tmp_path, release_core)
    parts = frame["explorer"]
    assert len(parts) == 3
    assert sum(len(part["files"]) for part in parts) == 4
    assert {row["path"] for part in parts for row in part["files"]} == {
        "apps/frontend/src/main.ts",
        "service/src/svc/__init__.py",
        "engine/worker/Cargo.toml",
        "engine/worker/src/lib.rs",
    }
    assert len({part["part"] for part in parts}) == 3
    assert "verification" not in frame
    assert not list(tmp_path.rglob("archkeel.toml"))


def test_nested_discovery_rejects_duplicate_sources_and_respects_override(
    tmp_path: Path, release_core: Path
) -> None:
    for case in ("nested", "overlap", "configured"):
        root = tmp_path / case
        (root / "app/src").mkdir(parents=True)
        (root / "app/src/index.ts").write_text("export const x = 1;")
        (root / "app/tsconfig.json").write_text('{"include":["src"]}')
        if case == "nested":
            assert discover(root, release_core)["explorer"][0]["part"] == "app"
            continue
        (root / "tsconfig.json").write_text('{"include":["**/*.ts"]}')
        if case == "overlap":
            frame = discover(root, release_core)
            assert len(frame["explorer"]) == 1
            (gap,) = [g for g in frame["collection_gaps"] if g["kind"] == "project_gap"]
            assert gap["part"] == "app"
            assert "overlapping projects" in gap["reason"] and "app/src/index.ts" in gap["reason"]
            continue
        frame = discover(
            root,
            release_core,
            '[scan]\nlanguage="typescript"\nnamespace="app"\nroots=["app/src"]\ntsconfig="tsconfig.json"\n',
        )
        assert len(frame["explorer"]) == 1
        assert not frame["explorer"][0]["part"]
