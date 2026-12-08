# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-522: the parts of the system are the directories of the contract tree that hold an
`archkeel.toml` and a node; the tools and the page follow them."""

from __future__ import annotations

import json
from pathlib import Path

import pytest
from corpus_support import commit_tree
from test_report_product_page import _STUB, _fake, _frame, _visible

from tools import report_gallery
from tools.report_product import Part
from tools.report_product_page import product_page
from tools.system_parts import load


def test_a_tree_without_a_part_or_a_root_node_is_refused(tmp_path: Path) -> None:
    with pytest.raises(ValueError, match="root node"):
        load(tmp_path)
    (tmp_path / ".archkeel.json").write_text('{"id": "x"}')
    with pytest.raises(ValueError, match="1 to 64 parts"):
        load(tmp_path)


@pytest.mark.parametrize("bad", ["A b", "1a"])
def test_a_bad_part_id_is_refused(tmp_path: Path, bad: str) -> None:
    root = _fake(tmp_path, ["x"])
    (root / "x" / ".archkeel.json").write_text(json.dumps({"id": bad}))
    with pytest.raises(ValueError, match="not valid"):
        load(root)


def test_a_repeated_part_id_is_refused(tmp_path: Path) -> None:
    root = _fake(tmp_path, ["one", "two"])
    (root / "two" / ".archkeel.json").write_text(json.dumps({"id": "one"}))
    with pytest.raises(ValueError, match="repeated"):
        load(root)


def test_the_root_directory_is_no_part(tmp_path: Path) -> None:
    root = _fake(tmp_path, ["one"])
    (root / "archkeel.toml").write_text("[scan]\n")
    commit_tree(root)
    assert [part.id for part in load(root).parts] == ["one"]


def test_a_third_part_in_the_tree_is_a_third_card(
    tmp_path: Path,
) -> None:
    system = load(_fake(tmp_path, ["one", "two", "three"]))
    # The parts follow the path of their configuration.
    assert system.name == "Demo (one + three + two)"
    parts = [
        Part(p.id, p.title, p.language, p.subject, f"{p.id}.html", status=s, counts=c)
        for p, s, c in zip(
            system.parts,
            ["PASS", "PASS", "UNKNOWN"],
            [
                {"PASS": 5, "CONDITIONAL_PASS": 0, "FAIL": 0, "UNKNOWN": 0},
                {"PASS": 6, "CONDITIONAL_PASS": 0, "FAIL": 0, "UNKNOWN": 0},
                {"PASS": 0, "CONDITIONAL_PASS": 0, "FAIL": 0, "UNKNOWN": 2},
            ],
            strict=True,
        )
    ]
    page = product_page(system.name, parts, {p.key: frozenset() for p in parts}, "abc", "t")
    assert page.count('class="rp-part"') == 3
    text = _visible(page)
    assert "Demo (One + Two + Three): UNKNOWN" not in text
    assert "Verdict of the system" not in page


def test_the_gallery_links_each_part_of_a_tree_with_three_parts_and_each_links_back(
    tmp_path: Path,
) -> None:
    stub = tmp_path / "stub.py"
    stub.write_text(_STUB.replace("FRAME", repr(_frame())))
    out = tmp_path / "site"
    code = report_gallery.main(
        [
            "--out",
            str(out),
            "--archkeel",
            f"python3 {stub}",
            "--sha",
            "abc",
            "--built-at",
            "t",
            "--root",
            str(_fake(tmp_path / "repo", ["one", "two", "three"])),
        ]
    )
    page = (out / "self" / "index.html").read_text()
    assert code == 0
    for name in ("one", "two", "three"):
        assert f'href="{name}.html"' in page
        part = (out / "self" / f"{name}.html").read_text()
        assert '<a href="index.html">System</a>' in part
