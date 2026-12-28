# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-484: the frame names the shape of each rule, the path of each cycle and the gaps that hold
each rule, so that a page needs no rule text. Each test runs the default CLI on a real project."""

from pathlib import Path
from typing import Any

import pytest
import python_interface_plants as plants
from core_support import ROOT, run
from frozen_native import frozen_root as frozen_root
from planted_cycle import cycle_root as cycle_root

from archkeel.cli import core_only

FIXTURES = ROOT / "fixtures"


def frame_of(
    core: Path, monkeypatch: pytest.MonkeyPatch, root: Path, config: str
) -> tuple[int, dict[str, Any]]:
    monkeypatch.setattr(core_only, "locate_core", lambda: core)
    code, found = run("report", "--root", str(root), "--config", config)
    frame: dict[str, Any] = found["frame"]
    return code, frame


def test_a_planted_cycle_gives_one_closed_path(
    release_core: Path, monkeypatch: pytest.MonkeyPatch, cycle_root: Path
) -> None:
    code, frame = frame_of(release_core, monkeypatch, cycle_root, "archkeel.toml")
    assert code == 1 and frame["rules"]["APP-NO-MODULE-CYCLES"][1] == "FAIL"
    cycles = frame["explain"]["cycles"]["APP-NO-MODULE-CYCLES"]
    details = frame["details"]["APP-NO-MODULE-CYCLES"]
    assert (cycles["total"], cycles["truncated"], len(cycles["items"])) == (1, False, 1)
    for item in cycles["items"]:
        path = item["path"]
        assert not item["truncated"] and item["steps_total"] == len(path) >= 2
        # The steps follow each other and close at the first member.
        assert [step["to"] for step in path[:-1]] == [step["from"] for step in path[1:]]
        assert path[-1]["to"] == path[0]["from"]
        assert {step["from"] for step in path} <= set(item["members"])
        # The row of `details` is the same cycle, and each step cites its imports.
        row = details[item["index"]]
        assert row["source"] == " -> ".join(item["members"])
        for step in path:
            assert step["imports"] >= 1 and step["evidence"]
            assert step["evidence_total"] >= len(step["evidence"])
            assert set(step["evidence"]) <= set(frame["locations"])
            assert set(step["evidence"]) <= set(row["evidence"])
    assert [item["index"] for item in cycles["items"]] == list(range(1))


# Not claimed (mounts are retired): a root and a mount publish the owners of the same module cycle,
# with the hold "a component inside store claims a module outside its parent". A nested v6 node
# owns its directory, so it claims no module outside its parent.


LIB = "mod a;\nmod b;\nmod c;\n"


def _calls(name: str, impl: str) -> str:
    """A module that calls `s.name(1)` on a receiver that the scan cannot prove (`let s = s;`),
    and holds `impl crate::c::S { pub fn impl(&self, x) }`: the pair gap of the call."""
    return (
        f"pub fn call_{name}(s: &crate::c::S) {{\n    let s = s;\n    s.{name}(1);\n}}\n"
        f"impl crate::c::S {{\n    pub fn {impl}(&self, x: u8) {{}}\n}}\n"
    )


def test_a_held_interface_rule_lists_every_held_import(
    release_core: Path, monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    """#2233: the audit lists every held route, including those on the next page."""
    names = [f"n{index}" for index in range(105)]
    library = "".join(f"def {name}(): pass\n" for name in names) + "__all__ = ['n0'] + other\n"
    consumer = f"from app.lib import {', '.join(names)}\nimport app.missing\n"
    plant = plants.Plant("many held imports", consumer, ("app.lib",), {plants.LIB: library})
    root = plants.build(tmp_path / "many", plant)
    _, frame = frame_of(release_core, monkeypatch, root, "archkeel.toml")
    hold = frame["explain"]["holds"]["rules"]["BOUNDARY"]
    assert hold["kind"] == "interface_imports" and hold["total"] == len(names)
    imports = hold["interface"]["imports"]
    assert {row["name"] for row in imports} == set(names)
    assert len(imports) == len(names) and hold["interface"]["imports_truncated"] is False
    assert {row["class"] for row in imports} == {"unreadable_export_list"}
    assert hold["interface"]["places"] == [
        {"class": "unreadable_export_list", "at": "app.lib", "count": len(names)}
    ]
    audit = frame["explain"]["audit"]
    pages = audit["pages"]
    assert len(pages) >= 2 and all(0 < len(page) <= 100 for page in pages)
    assert sum(map(len, pages)) == audit["total"]
    on_rule = [row for page in pages for row in page if row["rule"] == "BOUNDARY"]
    routes = [row for row in on_rule if "name" in row.get("route", {})]
    assert {row["route"]["name"] for row in routes} == set(names)
    assert len(routes) == len(names)
    assert all(row["evidence"] and row["route"]["withheld_at"] == "app.lib" for row in routes)
    [missing] = [row for row in on_rule if "app.missing" in row["blocker"]]
    [site] = missing["evidence"]
    assert frame["locations"][site]["line"] == 2
