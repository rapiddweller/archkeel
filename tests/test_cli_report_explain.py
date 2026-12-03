# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-484: the frame names the shape of each rule, the path of each cycle and the gaps that hold
each rule, so that a page needs no rule text. Each test runs the default CLI on a real project."""

import json
from pathlib import Path
from typing import Any

import pytest
import python_interface_plants as plants
from core_support import ROOT, run
from corpus_support import Case, materialized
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


def test_root_and_mount_publish_owners_of_the_same_module_cycle(
    release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    fixture = FIXTURES / "F-architecture"
    root_path = "architecture-contract.json"
    mount_path = "shop/store/architecture-contract.json"
    sqlite_path = "shop/store/sqlite.py"
    entities_path = "shop/model/entities.py"
    sqlite, entities = "shop.store.sqlite", "shop.model.entities"
    root_contract = json.loads((fixture / root_path).read_text())
    mount_contract = json.loads((fixture / mount_path).read_text())
    module_rule = next(
        rule for rule in root_contract["rules"] if rule["id"] == "COMPONENT-NO-CYCLES"
    ) | {"id": "MODULE-CYCLE-PROBE", "level": "module"}
    root_contract["rules"].append(module_rule)
    mount_contract["rules"].append(module_rule)
    api = next(
        component for component in mount_contract["components"] if component["label"] == "api"
    )
    api["exact_modules"] = [entities]
    files = {
        root_path: json.dumps(root_contract),
        mount_path: json.dumps(mount_contract),
        sqlite_path: (fixture / sqlite_path).read_text() + f"\nimport {entities}\n",
        entities_path: (fixture / entities_path).read_text() + f"\nimport {sqlite}\neval('1')\n",
    }
    with materialized(Case("mounted-cycle", "fixtures/F-architecture", files=files)) as root:
        _, frame = frame_of(release_core, monkeypatch, root, "archkeel.toml")

    root_rule = "MODULE-CYCLE-PROBE"
    mount_rule = "store:MODULE-CYCLE-PROBE"
    assert frame["rules"][root_rule][1] == frame["rules"][mount_rule][1] == "FAIL"
    [root_cycle] = frame["details"][root_rule]
    [mount_cycle] = frame["details"][mount_rule]
    assert root_cycle["evidence_origin"] == mount_cycle["evidence_origin"] == "observed"
    assert root_cycle["fact_ids"] == mount_cycle["fact_ids"]
    assert root_cycle["evidence"] == mount_cycle["evidence"]
    assert frame["rule_windows"][root_rule] == frame["rule_windows"][mount_rule]
    assert frame["rule_windows"][mount_rule]["count"] == 1
    for rule in (root_rule, mount_rule):
        assert {hold["reason"].split(": ")[-1] for hold in frame["rule_holds"][rule]} == {
            "a component inside store claims a module outside its parent",
            "an unapproved window can change what the rule reads",
        }
    for cycle, owners in (
        (root_cycle, {sqlite: "COMP-STORE", entities: "COMP-MODEL"}),
        (mount_cycle, {sqlite: "store:COMP-STORE-API", entities: None}),
    ):
        for step in cycle["path"]:
            assert step["source_component"] == owners[step["from"]]
            assert step["target_component"] == owners[step["to"]]
    [component_cycle] = frame["details"]["COMPONENT-NO-CYCLES"]
    assert {(step["from"], step["source_component"]) for step in component_cycle["path"]} == {
        ("store", "COMP-STORE"),
        ("model", "COMP-MODEL"),
    }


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
    assert {row["class"] for row in imports} == {"unread_all"}
    assert hold["interface"]["places"] == [
        {"class": "unread_all", "at": "app.lib", "count": len(names)}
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
