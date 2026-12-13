# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A source outside the configured TypeScript roots cannot hide an import door."""

from pathlib import Path

import pytest
from discovery_support import discover
from ts_validate import _validate

pytestmark = pytest.mark.usefixtures("typescript_compiler")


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
            "tsconfig.json": '{"compilerOptions":{"moduleResolution":"node"},"include":["src/a"]}',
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
