# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-434: release-core type imports need a direct witness or one same-name export hop."""

from __future__ import annotations

from pathlib import Path

import pytest

from tests.test_native_interface_boundary import run_core, scan


@pytest.mark.usefixtures("typescript_compiler")
def test_a_proven_type_cannot_hide_a_source_of_the_root_component(
    release_core: Path, tmp_path: Path
) -> None:
    # v6 has no unowned file: the root node owns `src/extra.ts`, and it is a subject of the rule.
    scan(release_core.parent, tmp_path, 'import type { Published } from "./api";')
    (tmp_path / "src/service/api.ts").write_text("export interface Published {}")
    (tmp_path / "src/service/impl.ts").write_text("export interface Secret {}")
    extra = tmp_path / "src/extra.ts"
    extra.write_text('import type { Secret } from "./service/impl";')
    frame = run_core(release_core.parent, tmp_path)
    # A private module is no published one, however well the type is proven: the import fails.
    assert frame["rules"]["INTERFACE"][1] == "FAIL", frame
