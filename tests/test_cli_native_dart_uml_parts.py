# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The closed UML scope of a Dart mixin in a part file."""

from pathlib import Path

import pytest
from core_support import run

from archkeel.cli import core_only
from tools.fixture_tree import fixture_tree
from tools.report_gallery import MATRIX

ROOT = MATRIX.parent / "H-uml-dart" / "part-members"
RULE = "UML-TARGET-a2e40c5592b1b06a"
ALIAS_EXTENSION = (
    "\ntypedef Alias = CatalogModel;\nextension ModelExtra on Alias { void extra() {} }\n"
)


@pytest.mark.parametrize(
    ("owner", "library", "other_claim", "reason"),
    [
        ("models.dart", "", False, "DartPartUnowned"),
        ("'catalog.models'", "library catalog.models;\n", False, "DartPartUnowned"),
        ("'models.dart'", "", True, "DartPartConflict"),
        ("'models.dart';\npart of catalog.models", "", False, "DartPartUnowned"),
    ],
)
def test_wrong_and_conflicting_part_owners_cite_each_directive(
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    owner: str,
    library: str,
    other_claim: bool,
    reason: str,
) -> None:
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    edits = [
        {"path": "lib/models.dart", "old": "part '", "new": f"{library}part '"},
        {"path": "lib/model_members.dart", "old": "'models.dart'", "new": owner},
    ]
    if other_claim:
        edits.append({"path": "lib/other.dart", "append": "\npart 'model_members.dart';\n"})
    with fixture_tree(ROOT, edits) as root:
        code, result = run("report", "--root", str(root))
    # AD-735: a refusal has no verdict, so its status is null.
    assert (code, result["status"], result["outcome"]) == (2, None, "command_refused")
    assert "symbol-level UML target" in result["refusal"]["message"]
    assert "frame" not in result
