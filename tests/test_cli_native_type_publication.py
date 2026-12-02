# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-434: release-core type imports need a direct witness or one same-name export hop."""

from __future__ import annotations

from pathlib import Path

from tests.test_native_interface_boundary import run_core, scan


def test_a_proven_type_cannot_hide_an_unowned_source(release_core: Path, tmp_path: Path) -> None:
    scan(release_core.parent, tmp_path, 'import type { Published } from "./api";')
    (tmp_path / "src/api.ts").write_text("export interface Published {}")
    extra = tmp_path / "src/extra.ts"
    extra.write_text('import type { Published } from "./api";')
    frame = run_core(release_core.parent, tmp_path)
    assert frame["rules"]["INTERFACE"][1] == "UNKNOWN", frame
    assert "a module has not exactly one owner" in frame["explained"]["INTERFACE"], frame
