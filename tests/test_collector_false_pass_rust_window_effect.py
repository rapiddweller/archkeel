# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-1860: a Rust dispatch window stays open when it can change a rule."""

import json
import os
import subprocess
from pathlib import Path

import pytest
from rust_repository import assert_open_pair, component, report, repository, rule
from rustc_dev_support import needs_rustc_dev

from archkeel.cli.core_evidence import read_windows

pytestmark = needs_rustc_dev

WINDOWS = "WINDOWS-ACCEPTED"
APP = "crates/app/src/"
IMPLEMENTATION = """pub struct Item;
impl std::fmt::Display for Item {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("item")
    }
}
pub fn marker() -> i32 { 42 }
"""


def _part(label: str, modules: list[str], needs: tuple[str, ...] = ()):
    return {**component(label, "app", needs), "packages": [], "exact_modules": modules}


def _fixture(
    tmp_path: Path,
    core: Path,
    monkeypatch: pytest.MonkeyPatch,
    *,
    second=False,
    public=False,
    user=False,
    clone_type: str | None = None,
    extra_item=False,
) -> Path:
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(tmp_path / "cache"))
    modules = ["native.app.item"]
    lib = "pub mod caller;\npub mod factory;\npub mod item;\n"
    caller = 'pub fn render() -> String { format!("{}", crate::factory::make()) }\n'
    factory = "pub fn make() -> crate::item::Item { crate::item::Item }\n"
    oracle = 'fn main() { assert_eq!(app::caller::render(), "item");'
    files = {f"{APP}item.rs": IMPLEMENTATION}
    if clone_type is not None:
        modules = ["native.app.b", "native.app.b.api"]
        lib = "pub mod caller;\npub mod factory;\npub mod b;\n"
        caller = "pub fn render() -> &'static str { crate::factory::make().clone().0 }\n"
        factory = (
            f'pub fn make() -> crate::b::api::{clone_type} {{ crate::b::api::{clone_type}("") }}\n'
        )
        oracle = f'fn main() {{ assert_eq!(app::caller::render(), "{clone_type}");'
        files = {
            f"{APP}b.rs": "pub mod api;\n",
            f"{APP}b/api.rs": "\n".join(
                f"pub struct {name}(pub &'static str);\n"
                f'impl Clone for {name} {{ fn clone(&self) -> Self {{ Self("{name}") }} }}'
                for name in ("Foo", "Other")
            ),
        }
    if second:
        modules.append("native.app.other")
        lib += "pub mod other;\n"
        caller += 'pub fn second() -> String { format!("{}", crate::factory::other()) }\n'
        factory += "pub fn other() -> crate::other::Other { crate::other::Other }\n"
        files[f"{APP}other.rs"] = IMPLEMENTATION.replace("Item", "Other").replace(
            '"item"', '"other"'
        )
        oracle += ' assert_eq!(app::caller::second(), "other");'
    if user:
        factory += "pub fn use_marker() -> i32 { crate::item::marker() }\n"
    if extra_item:
        files[f"{APP}item.rs"] += "pub fn extra() -> i32 { 43 }\n"
    files.update(
        {
            f"{APP}lib.rs": lib,
            f"{APP}caller.rs": caller,
            f"{APP}factory.rs": factory,
            "oracle/Cargo.toml": '[package]\nname = "oracle"\nversion = "0.0.0"\nedition = "2021"\n'
            '[dependencies]\napp = { path = "../crates/app" }\n[workspace]\n',
            "oracle/src/main.rs": oracle + " }\n",
        }
    )
    calls = _part("caller", ["native.app.caller"], ("factory", "items"))
    calls["requires"][1]["through"] = [
        "native.app.b.api:Foo" if clone_type is not None else "native.app.item"
    ]
    parts = (
        component("base", "base_crate"),
        _part(
            "root", ["native.app", "native.app.cargo_toml"], ("base", "caller", "factory", "items")
        ),
        calls,
        _part("factory", ["native.app.factory"], ("items",)),
        _part("items", modules),
    )
    rules = [
        rule("ASSIGNED", "complete_assignment", source="native"),
        rule("REQUIRES", "complete_requires"),
        rule("CYCLES", "no_component_cycles", level="module"),
    ]
    if public:
        rules.append(
            rule("USERS", "unused_public", source="native.app.item", item_kinds=["function"])
        )
    drawn = "    root --> base\n    caller --> factory\n    factory --> items"
    root = repository(
        tmp_path / "repo", core, files, parts, tuple(rules), drawn=drawn, type_reach=True
    )
    subprocess.run(
        [
            "cargo",
            "run",
            "--offline",
            "--quiet",
            "--manifest-path",
            str(root / "oracle/Cargo.toml"),
        ],
        env={**os.environ, "CARGO_TARGET_DIR": str(tmp_path / "oracle-target")},
        check=True,
    )
    return root


def test_removing_the_through_port_reopens_the_same_window(tmp_path, release_core, monkeypatch):
    root = _fixture(tmp_path, release_core, monkeypatch)
    frame = report(root)["frame"]
    assert frame["rules"][WINDOWS][1] == "PASS"
    assert frame["status"] == "PASS"
    [closed] = frame["windows"][WINDOWS]
    assert set(closed["no_effect"]) == {"CYCLES", "REQUIRES"}
    findings, for_review = read_windows(frame["windows"], {WINDOWS: False})
    assert len(findings[WINDOWS]) == 1
    assert for_review[WINDOWS] == ()

    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    caller = next(part for part in contract["components"] if part["label"] == "caller")
    caller["requires"][1].pop("through")
    path.write_text(json.dumps(contract))

    reopened = report(root)["frame"]
    assert reopened["rules"][WINDOWS][1] == "UNKNOWN"
    assert reopened["rules"]["REQUIRES"][1] == "PASS"
    [open_window] = reopened["windows"][WINDOWS]
    assert open_window["id"] == closed["id"]
    assert open_window["evidence"] == closed["evidence"]
    assert "no_effect" not in open_window


@pytest.mark.parametrize("clone_type", ["Other", "Foo"])
def test_a_symbol_port_needs_a_proven_implementation_symbol(
    tmp_path, release_core, monkeypatch, clone_type
):
    root = _fixture(tmp_path, release_core, monkeypatch, clone_type=clone_type)
    frame = report(root)["frame"]
    assert frame["rules"][WINDOWS][1] == "UNKNOWN"
    [window] = frame["windows"][WINDOWS]
    assert "no_effect" not in window
    assert frame["rule_windows"]["REQUIRES"]["ids"] == [window["id"]]
    assert_open_pair(frame, "REQUIRES", "native.app.caller", "native.app.b.api")


def test_second_target_outside_the_port_stays_open(tmp_path, release_core, monkeypatch):
    frame = report(_fixture(tmp_path, release_core, monkeypatch, second=True))["frame"]
    assert frame["rules"][WINDOWS][1] == "UNKNOWN"
    open_ids = [row["id"] for row in frame["windows"][WINDOWS] if "no_effect" not in row]
    assert len(open_ids) == 1
    assert frame["rule_windows"]["REQUIRES"]["ids"] == open_ids
    assert_open_pair(frame, "REQUIRES", "native.app.caller", "native.app.other")


@pytest.mark.parametrize(("user", "extra_item"), [(False, False), (True, False), (True, True)])
def test_each_public_item_needs_a_written_user(
    tmp_path, release_core, monkeypatch, user, extra_item
):
    root = _fixture(
        tmp_path, release_core, monkeypatch, public=True, user=user, extra_item=extra_item
    )
    frame = report(root)["frame"]
    [window] = frame["windows"][WINDOWS]
    all_items_used = user and not extra_item
    assert frame["rules"]["USERS"][1] == ("PASS" if all_items_used else "FAIL")
    assert ("no_effect" in window) is all_items_used
    if all_items_used:
        assert "USERS" in window["no_effect"]
    else:
        assert frame["rule_windows"]["USERS"]["ids"] == [window["id"]]


def test_a_written_interface_violation_still_fails(tmp_path, release_core, monkeypatch):
    root = _fixture(tmp_path, release_core, monkeypatch, user=True)
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    factory = next(part for part in contract["components"] if part["label"] == "factory")
    factory["public"] = ["native.app.factory:use_marker"]
    contract["rules"].append(rule("INTERFACE", "interface_boundary"))
    path.write_text(json.dumps(contract))

    frame = report(root)["frame"]
    assert frame["rules"]["INTERFACE"][1] == "FAIL"
    assert frame["status"] == "FAIL"
    [window] = frame["windows"][WINDOWS]
    assert window["no_effect"]["INTERFACE"] == "Execution alone adds no written name."
