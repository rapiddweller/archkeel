# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-518: the core compares the symbol part of a UML target on Python plants.

`python_symbol_rows.json` pins, for each plant of `python_symbol_plants.py`, the row of release
4.0.1 (`validate --json` of an installed 4.0.1 on the same tree), the row of the core and its
cause. A core PASS needs the truth PASS; a core FAIL needs the truth DIFF; every other
difference from the release is a stricter UNKNOWN.
"""

from __future__ import annotations

import json
import re
from pathlib import Path

import pytest
from python_symbol_plants import PLANTS, C, pl
from python_symbol_sources import Want, project
from test_cli_core_only_scan import command
from test_cli_core_uml_review import uml_row

ROWS = json.loads((Path(__file__).parent / "python_symbol_rows.json").read_text())
STRICTER = {("PASS", "UNKNOWN"), ("FAIL", "UNKNOWN")}
# 4.0.1 PASS, 4.0.1 FAIL and core row counts: (equal, PASS to UNKNOWN, FAIL to UNKNOWN, plants).
# Release 4.0.1 gives FAIL where Python binds what the target plans: a false FAIL.
FALSE_FAIL = {
    "globals-write",
    "dict-instance",
    "nested-function",
    "ff-attr-helper-method",
    "ff-attr-class-nested",
    "lambda-as-method",
}


def test_every_plant_has_a_pinned_row() -> None:
    assert set(ROWS) == set(PLANTS)


@pytest.mark.parametrize(
    ("annotation", "target", "expected"),
    [
        ("int", "str", "FAIL"),
        ("'int'", "int", "UNKNOWN"),
        ("UnknownType", "UnknownType", "UNKNOWN"),
        ("UnknownType", None, "PASS"),
        ("ClassVar[UnknownType]", None, "UNKNOWN"),
        ("ClassVar[int]", "int", "UNKNOWN"),
    ],
)
def test_annotation_only_attributes_keep_unproved_types_unknown(
    release_core: Path, tmp_path: Path, annotation: str, target: str | None, expected: str
) -> None:
    source = f"from __future__ import annotations\nclass A:\n    x: {annotation}\n"
    want = Want("attribute", "A.x", {"annotation": target} if target else {})
    done = command(release_core, project(tmp_path / "p", pl(source, [C, want], "DIFF")), "--json")
    result = json.loads(done.stdout)
    assert result["frame"]["rules"][uml_row(result["frame"])] == ["uml_target", expected], result


def test_annotation_declaration_does_not_hide_a_wrong_return_type(
    release_core: Path, tmp_path: Path
) -> None:
    source = "class A:\n    x: int\n    def run(self) -> int:\n        return 1\n"
    wants = [
        C,
        Want("attribute", "A.x", {"annotation": "int"}),
        Want(
            "method",
            "A.run",
            {
                "signature": {
                    "parameters": [{"name": "self", "kind": "positional", "default_known": True}],
                    "returns": "str",
                }
            },
        ),
    ]
    done = command(release_core, project(tmp_path / "p", pl(source, wants, "DIFF")), "--json")
    result = json.loads(done.stdout)
    assert result["frame"]["rules"][uml_row(result["frame"])] == ["uml_target", "FAIL"], result
    assert any(
        item["cause"] == "return annotation differs"
        for item in result["frame"]["details"][uml_row(result["frame"])]
    )


def test_a_class_without_a_declared_attribute_stays_unknown(
    release_core: Path, tmp_path: Path
) -> None:
    source = "class A:\n    pass\n"
    wants = [C, Want("attribute", "A.x")]
    done = command(release_core, project(tmp_path / "p", pl(source, wants, "DIFF")), "--json")
    result = json.loads(done.stdout)
    # Absence is not provable for a partial Python inventory.
    assert result["frame"]["rules"][uml_row(result["frame"])] == ["uml_target", "UNKNOWN"], result
    text = result["frame"]["explained"][uml_row(result["frame"])]
    assert "absent symbol: the symbol inventory is not complete" in text
    # #2089: the row names the symbol that the inventory lacks.
    assert re.search(r"not in the symbol inventory: \S*A\.x\b", text), text
    # #2242: the frame holds the same cause, typed, with every absent symbol.
    hold = result["frame"]["explain"]["holds"]["rules"][uml_row(result["frame"])]
    assert (hold["kind"], hold["total"]) == ("uml_assessments", 1)
    [absent] = hold["uml"]["absent"]
    assert absent["symbol"].endswith("A.x") and absent["module"] is not None
    assert hold["uml"]["classes"] == [{"class": absent["class"], "count": 1}]


def test_audit_expands_all_absent_uml_symbols(release_core: Path, tmp_path: Path) -> None:
    names = [f"A.x{i}" for i in range(7)]
    wants = [C, *(Want("attribute", name) for name in names)]
    root = project(tmp_path / "p", pl("class A:\n    pass\n", wants, "DIFF"))
    done = command(release_core, root, "--json")
    frame = json.loads(done.stdout)["frame"]
    assert frame["rules"][uml_row(frame)] == ["uml_target", "UNKNOWN"]
    assert "and 2 more" in frame["explained"][uml_row(frame)]
    audit = frame["explain"]["audit"]
    rows = [row for page in audit["pages"] for row in page]
    assert len(rows) == audit["total"]
    symbols = [row["uml"] for row in rows if row["rule"] == uml_row(frame)]
    assert len(symbols) == len(names)
    assert all(s["kind"] == "absent_symbol" and s["module"] for s in symbols)
    assert [s["symbol"].rsplit(".", 2)[-2:] for s in symbols] == [name.split(".") for name in names]


@pytest.mark.parametrize("name", sorted(PLANTS))
def test_the_core_row_is_sound_and_never_weaker_than_the_release_without_cause(name: str) -> None:
    four, core, _ = ROWS[name]
    truth = PLANTS[name].truth
    assert four == core or (four, core) in STRICTER
    assert core != "PASS" or truth == "PASS"
    assert core != "FAIL" or truth == "DIFF"
    # A release FAIL that the truth contradicts is a false FAIL, and the core never repeats it.
    assert (four == "FAIL" and truth == "PASS") == (name in FALSE_FAIL)


# Plants whose source holds a `setattr` or `delattr` write: each is one window at its site.
WRITE_WINDOW = {
    "cls-base-local-dict",
    "cls-getattr-write",
    "cls-set-name",
    "other-module-setattr",
    "setattr-class",
    "setattr-instance",
    "type-setattr-module",
}
