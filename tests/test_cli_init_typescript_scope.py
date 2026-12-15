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


def test_oversized_runtime_keeps_the_import_gap_and_a_proven_violation(
    tmp_path: Path, release_core: Path
) -> None:
    for name, local, expected in [
        ("external", "", "UNKNOWN"),
        ("both", 'import "../b/b.js";', "FAIL"),
    ]:
        result = _validate(
            tmp_path / name,
            release_core,
            {
                "tsconfig.json": '{"compilerOptions":{"module":"Node16"},"include":["src"]}',
                "src/a/a.ts": f'import {{ x }} from "pkg"; export const y = x; {local}',
                "node_modules/pkg/package.json": '{"types":"index.d.ts","main":"index.js"}',
                "node_modules/pkg/index.d.ts": "export declare const x: number;",
                "node_modules/pkg/index.js": " " * (4 * 1024 * 1024 + 1),
            },
        )
        frame = result["frame"]
        assert frame["rules"]["REQUIRES"][1] == expected, frame["rules"]
        gap = next(g for g in frame["collection_gaps"] if "size limit" in g["reason"])
        assert "node_modules/pkg/index.js" in gap["reason"]
        assert frame["locations"][gap["evidence"][0]]["path"] == "src/a/a.ts"
