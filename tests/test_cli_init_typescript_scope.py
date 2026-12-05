# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A source outside the drafted TypeScript roots cannot hide an import door."""

from pathlib import Path

from ts_validate import _validate


def test_an_import_outside_the_roots_is_not_silently_accepted(
    tmp_path: Path, release_core: Path
) -> None:
    config = (
        '[scan]\nlanguage = "typescript"\nroots = ["src/a"]\nnamespace = "app"\n'
        'contract = "architecture-contract.json"\ntsconfig = "tsconfig.json"\n'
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
