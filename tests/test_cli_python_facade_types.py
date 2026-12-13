# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A signature alone does not prove that a public entry is used.

Consumer: a team whose component publishes a type and a function that takes it. Nobody outside
the component imports the type. The core names `interface.usage_unknown` for it.
"""

from __future__ import annotations

import re
from pathlib import Path

import pytest
from corpus_support import commit_tree as commit
from python_facade_plant import ITEM, Variant, build, variants
from test_cli_native_python_imports import verdict

CASES = variants()


@pytest.mark.parametrize("variant", CASES, ids=[variant.name for variant in CASES])
def test_a_signature_does_not_remove_an_interface_finding(
    release_core: Path, tmp_path: Path, variant: Variant
) -> None:
    root = tmp_path / "p"
    root.mkdir()
    build(root, variant)
    commit(root)
    result = verdict(release_core, root)
    found = {
        row["subject"].rsplit(":", 2)[-2:][0] + ":" + row["subject"].rsplit(":", 1)[-1]
        for row in result["gaps"]
        if re.match(r"hygiene:interface\.usage_unknown:", row["subject"])
    }
    assert found == {ITEM}, found
