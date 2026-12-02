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
    frame = result["frame"]
    assert (code, frame["rules"][RULE][1]) == (2, "UNKNOWN")
    [gap] = frame["collection_gaps"]
    assert gap["detail"].startswith(f"{reason}:")
    assert gap["subjects"] == ["lib/model_members.dart:5"]
    expected = {("lib/model_members.dart", 5), ("lib/models.dart", 6 if library else 5)}
    if other_claim:
        expected.add(("lib/other.dart", 2))
    if "\n" in owner:
        expected.add(("lib/model_members.dart", 6))
    assert {
        (frame["locations"][site]["path"], frame["locations"][site]["line"])
        for site in gap["evidence"]
    } == expected
