# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A trait call with an open type parameter is a door of its trait and its type (AD-2260 rule 2)."""

from pathlib import Path

import pytest
from rust_repository import CRATE_RULES, component, repository, validate
from rustc_dev_support import use_worker_facts_cache
from test_cli_native_rust_selected_eq_edge import _facade_parts
from test_cli_native_rust_selected_eq_edge import pytestmark as pytestmark

WRAPPED = (
    "pub struct Wrapper<T>(pub T);\n"
    "pub trait Tr { fn go(&self) -> u32; }\n"
    "impl<T> Tr for Wrapper<T> { fn go(&self) -> u32 { 1 } }\n"
)


def _generic(tmp_path, release_core, monkeypatch, source, ports):  # noqa: ANN001, ANN202
    use_worker_facts_cache(tmp_path, monkeypatch)
    parts = list(_facade_parts(("b", "d")))
    parts[2]["requires"][0]["through"] = ["native.app.b:opaque"]
    parts[2]["requires"][1]["through"] = [f"native.app.d:{port}" for port in ports]
    parts[3]["public"] = ["native.app.b:opaque"]
    parts[4]["public"] = ["native.app.d:Wrapper", "native.app.d:Tr"]
    root = repository(
        tmp_path / "generic",
        release_core,
        {
            "crates/app/src/lib.rs": "pub mod a;\npub mod b;\npub mod d;\n",
            "crates/app/src/a.rs": source,
            "crates/app/src/b.rs": "pub fn opaque() -> u32 { 1 }\n",
            "crates/app/src/d.rs": WRAPPED,
        },
        components=tuple(parts),
        rules=(CRATE_RULES[1],),
    )
    return validate(root)["frame"]


GENERIC_CALL = "use crate::d::{Tr, Wrapper};\npub fn f<T>(x: Wrapper<T>) -> u32 {\n    x.go()\n}\n"


def test_a_generic_trait_call_needs_the_grant_of_the_trait(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """The type is granted and the trait is not: the call is still a door of the trait."""
    denied = _generic(tmp_path / "denied", release_core, monkeypatch, GENERIC_CALL, ["Wrapper"])
    assert denied["rules"]["REQUIRES"][1] == "FAIL", denied["explained"]
    assert any(
        denied["locations"][key]["path"] == "crates/app/src/a/mod.rs"
        and denied["locations"][key]["line"] == 3
        for row in denied["details"]["REQUIRES"]
        for key in row["evidence"]
    )
    granted = _generic(
        tmp_path / "granted", release_core, monkeypatch, GENERIC_CALL, ["Wrapper", "Tr"]
    )
    assert granted["rules"]["REQUIRES"][1] == "PASS", granted["explained"]


@pytest.mark.parametrize(
    "source",
    [
        "pub fn f<I: Iterator<Item = u32>>(x: I) -> Vec<u32> { x.filter(|y| *y > 1).collect() }\n",
        "#[derive(Hash, PartialOrd, PartialEq)]\npub struct W<T>(pub T);\n",
    ],
)
def test_an_adapter_chain_and_a_derive_in_generic_code_leave_no_gap(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, source: str
) -> None:
    frame = _generic(tmp_path, release_core, monkeypatch, source, [])
    assert frame["rules"]["REQUIRES"][1] == "PASS", frame["explained"]


def test_a_dyn_call_is_one_window_and_no_gap(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """The written call binds to the trait; the run-time choice is the window, never a PASS."""
    source = "use crate::d::Tr;\npub fn f(x: &dyn Tr) -> u32 { x.go() }\n"
    frame = _generic(tmp_path, release_core, monkeypatch, source, ["Tr"])
    assert frame["rules"]["REQUIRES"][1] == "PASS", frame["explained"]
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", frame["rules"]


def _impl_elsewhere(tmp_path, release_core, monkeypatch, impl_needs):  # noqa: ANN001, ANN202
    """Trait in `ta`, type in `ty`, impl in `im`, caller in `ca`: four modules of one crate."""
    use_worker_facts_cache(tmp_path, monkeypatch)

    def part(label, modules, needs, public=()):  # noqa: ANN001, ANN202
        found = {**component(label, "app", needs), "packages": [], "exact_modules": modules}
        module = modules[0]
        return {**found, "public": [f"{module}:{name}" for name in public]}

    parts = (
        component("base", "base_crate"),
        part("root", ["native.app", "native.app.cargo_toml"], ("base", "ta", "ty", "im", "ca")),
        part("ta", ["native.app.ta"], (), ("Tr",)),
        part("ty", ["native.app.ty"], (), ("Wrapper",)),
        part("im", ["native.app.im"], impl_needs),
        part("ca", ["native.app.ca"], ("ta", "ty")),
    )
    root = repository(
        tmp_path / "elsewhere",
        release_core,
        {
            "crates/app/src/lib.rs": "pub mod ta;\npub mod ty;\npub mod im;\npub mod ca;\n",
            "crates/app/src/ta.rs": "pub trait Tr { fn go(&self) -> u32; }\n",
            "crates/app/src/ty.rs": "pub struct Wrapper<T>(pub T);\n",
            "crates/app/src/im.rs": (
                "use crate::ta::Tr;\nuse crate::ty::Wrapper;\n"
                "impl<T> Tr for Wrapper<T> { fn go(&self) -> u32 { 1 } }\n"
            ),
            "crates/app/src/ca.rs": (
                "use crate::ta::Tr;\nuse crate::ty::Wrapper;\n"
                "pub fn f<T>(x: Wrapper<T>) -> u32 {\n    x.go()\n}\n"
            ),
        },
        components=parts,
        rules=(CRATE_RULES[1],),
    )
    return validate(root)["frame"]


@pytest.mark.parametrize(
    ("impl_needs", "expected"),
    [(("ta", "ty"), "PASS"), (("ty",), "FAIL"), (("ta",), "FAIL")],
)
def test_an_impl_in_a_third_module_is_the_door_of_its_type_and_names_its_own_grants(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    impl_needs: tuple[str, ...],
    expected: str,
) -> None:
    """AD-2260 rules 1 and 2; AD-516 is superseded (the model decides, no pair gap).

    Rule 1: the owner is the resolved one. With `T` open, rustc resolves the call to the trait `ta`.
    Rule 2: generic instantiation belongs to the door of the type `ty`. The call is no door of `im`.
    The impl names the trait and the type, so `im` needs both grants of its own.
    """
    frame = _impl_elsewhere(tmp_path, release_core, monkeypatch, impl_needs)
    assert frame["rules"]["REQUIRES"][1] == expected, frame["explained"]
    paths = {
        frame["locations"][key]["path"]
        for row in frame["details"].get("REQUIRES", [])
        for key in row["evidence"]
    }
    # The module `ca` and the module `im` have their own directories, so the paths below are real:
    # an old path (`ca.rs`) would make the negative check vacuous.
    selected = frame["coverage"][0]["selected_files"]
    assert {"crates/app/src/ca/mod.rs", "crates/app/src/im/mod.rs"} <= set(selected), selected
    assert ("crates/app/src/im/mod.rs" in paths) == (expected == "FAIL"), paths
    assert "crates/app/src/ca/mod.rs" not in paths, paths
