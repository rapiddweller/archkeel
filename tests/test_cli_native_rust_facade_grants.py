# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The facade of a written Rust operation never lends a grant that the consumer does not hold.

Review of the facade fix (AD-2403): a facade that binds none of the owner's names does not decide
the operation, and the owner's own module decides with its own grant. Each case runs the real core
and has one verdict. A call through a returned `impl Trait` writes the module `c` (the facade), and
the trait `Run` lives in `b` (or `e`).
"""

from pathlib import Path
from typing import Any

import pytest
from rust_repository import component, repository, rule, validate
from rustc_dev_support import needs_rustc_dev, use_worker_facts_cache
from test_cli_native_rust_selected_eq_edge import FACADE_SOURCES, B, _facade_parts

pytestmark = needs_rustc_dev

RUN = "pub struct T;\npub trait Run { fn run(&self); }\nimpl Run for T { fn run(&self) {} }\n"
RULES = (rule("REQUIRES", "complete_requires"),)


def _part(name: str, needs: dict[str, list[str] | None], items: tuple[str, ...]) -> dict[str, Any]:
    module = f"native.app.{name}"
    found = {
        **component(name, "app", tuple(needs)),
        "packages": [],
        "exact_modules": [module],
        "public": [f"{module}:{item}" for item in items],
    }
    for entry in found["requires"]:
        if (through := needs[entry["component"]]) is not None:
            entry["through"] = through
    return found


def _frame(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    files: dict[str, str],
    parts: list[dict[str, Any]],
) -> dict[str, Any]:
    use_worker_facts_cache(tmp_path, monkeypatch)
    modules = "".join(f"pub mod {name};\n" for name in files)
    root = {
        **component("root", "app", tuple(part["label"] for part in parts)),
        "packages": [],
        "exact_modules": ["native.app", "native.app.cargo_toml"],
    }
    sources = {"crates/app/src/lib.rs": modules}
    sources |= {f"crates/app/src/{name}.rs": text for name, text in files.items()}
    repo = repository(
        tmp_path / "repo",
        release_core,
        sources,
        components=(component("base", "base_crate"), root, *parts),
        rules=RULES,
    )
    return validate(repo)["frame"]


@pytest.mark.parametrize(("binding", "expected"), [("*", "UNKNOWN"), ("Y", "PASS")])
def test_a_parent_import_cannot_supply_a_childs_route(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, binding: str, expected: str
) -> None:
    files = {
        "a": (
            f"use crate::b::Y;\npub mod inner {{\n    use crate::c::{binding};\n"
            "    pub fn check(x: &Y) {\n        x.read();\n    }\n}\n"
        ),
        "b": "pub use crate::d::Y;\n",
        "c": "pub use crate::d::Y;\n",
        "d": "pub struct Y;\nimpl Y { pub fn read(&self) {} }\n",
    }
    parts = [
        _part("a", {"b": None, "c": None}, ()),
        _part("b", {"d": None}, ("Y",)),
        _part("c", {"d": None}, ("Y",)),
        _part("d", {}, ("Y",)),
    ]
    frame = _frame(tmp_path, release_core, monkeypatch, files, parts)
    assert frame["rules"]["REQUIRES"][1] == expected, frame["details"]
    if expected == "UNKNOWN":
        decisions = frame["verification"]["access_conformance"]["items"]
        reason = "a grant matches another type path, but the written route is unproven"
        assert any(
            row["verdict"] == "undecided"
            and row["reason"] == reason
            and any(frame["locations"][key]["line"] == 5 for key in row["evidence"])
            for row in decisions
        ), decisions
        assert any(
            frame["locations"][key]["line"] == 5
            for page in frame["explain"]["audit"]["pages"]
            for row in page
            if row["rule"] == "REQUIRES"
            for key in row["evidence"]
        )


@pytest.mark.parametrize(
    ("route", "expected"),
    [
        ("Alias", "PASS"),
        ("crate::b::Y", "PASS"),
        ("crate::d::Y", "FAIL"),
        ("Y", "UNKNOWN"),
    ],
)
def test_associated_call_uses_the_written_type_route(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, route: str, expected: str
) -> None:
    files = {
        "a": (
            f"use crate::b::Y as Alias;\nuse crate::b::*;\npub fn check() {{ {route}::read(); }}\n"
        ),
        "b": "pub use crate::d::Y;\n",
        "d": "pub struct Y;\n",
        "f": "impl crate::d::Y { pub fn read() {} }\n",
    }
    parts = [
        _part("a", {"b": None}, ()),
        _part("b", {"d": None}, ("Y",)),
        _part("d", {}, ("Y",)),
        _part("f", {"d": None}, ()),
    ]
    frame = _frame(tmp_path, release_core, monkeypatch, files, parts)
    assert frame["rules"]["REQUIRES"][1] == expected, frame["details"]
    if expected == "UNKNOWN":
        assert any(
            row["verdict"] == "undecided"
            and any(frame["locations"][key]["line"] == 3 for key in row["evidence"])
            for row in frame["verification"]["access_conformance"]["items"]
        )


def test_associated_call_cannot_borrow_a_member_from_another_facade(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    files = {
        "a": "pub fn check() {\n    crate::b::Y::read();\n    crate::c::Y::read();\n}\n",
        "b": "pub use crate::d::Y;\n",
        "c": "pub use crate::d::Y;\n",
        "d": "pub struct Y;\n",
        "f": "impl crate::d::Y { pub fn read() {} pub fn other() {} }\n",
    }
    caller = _part("a", {"b": [], "c": []}, ())
    parts = [caller, _part("d", {}, ("Y",)), _part("f", {"d": None}, ())]
    for grant in caller["requires"]:
        name = grant["component"]
        facade = _part(name, {"d": None}, ("Y",))
        facade["types"] = [
            {
                "kind": "opaque",
                "name": "Y",
                "binding": f"native.app.{name}:Y",
                "methods": [{"name": "read"}, {"name": "other"}],
            }
        ]
        grant["uses"] = [{"type": "Y", "members": ["read" if name == "b" else "other"]}]
        parts.append(facade)
    frame = _frame(tmp_path, release_core, monkeypatch, files, parts)
    assert frame["rules"]["REQUIRES"][1] == "FAIL", frame["details"]
    (finding,) = frame["verification"]["findings"]
    assert finding["target_component"] == "c" and finding["locations"][0]["line"] == 3
    assert finding["requires_cause"]["member"] == "read"
    assert any(
        row["verdict"] == "covered"
        and row["contract_declaration"] == "component:a#requires.b"
        and row["observed_binding"].endswith(":uses:Y.read")
        and any(frame["locations"][key]["line"] == 2 for key in row["evidence"])
        for row in frame["verification"]["access_conformance"]["items"]
    )


def test_a_binding_facade_decides_a_parameter_call_with_a_separate_impl(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    files = {
        "a": "pub fn check(x: &crate::b::Shown) { x.read(); }\n",
        "b": "pub use crate::d::Y as Shown;\n",
        "d": "pub struct Y;\n",
        "f": "impl crate::d::Y { pub fn read(&self) {} }\n",
    }
    parts = [
        _part("a", {"b": None}, ()),
        _part("b", {"d": None}, ("Shown",)),
        _part("d", {}, ("Y",)),
        _part("f", {"d": None}, ()),
    ]
    frame = _frame(tmp_path, release_core, monkeypatch, files, parts)
    assert frame["rules"]["REQUIRES"][1] == "PASS", frame["details"]


def _kinds(frame: dict[str, Any]) -> set[str]:
    """The typed cause of each row: the one value of Eval, never read back from its text."""
    return {row["requires_cause"]["kind"] for row in frame["details"]["REQUIRES"]}


def _rows(frame: dict[str, Any]) -> set[tuple[str, str, str]]:
    return {(row["source"], row["target"], row["cause"]) for row in frame["details"]["REQUIRES"]}


def test_a_facade_that_a_has_no_grant_for_is_judged_and_never_passes(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """(1) `a` holds `b:T`, `b:Run`; `c` is a separate component that `a` does not require."""
    files = {
        "a": "use crate::b::Run;\npub fn run() { crate::c::opaque().run(); }\n",
        "b": RUN,
        "c": "pub fn opaque() -> impl crate::b::Run { crate::b::T }\n",
    }
    parts = [
        _part("a", {"b": ["native.app.b:T", "native.app.b:Run"]}, ("run",)),
        _part("b", {}, ("T", "Run")),
        _part("c", {"b": ["native.app.b:T", "native.app.b:Run"]}, ("opaque",)),
    ]
    frame = _frame(tmp_path, release_core, monkeypatch, files, parts)
    assert frame["rules"]["REQUIRES"][1] == "FAIL", frame["explained"]
    # The grant of `b` is whole: the judged edge is `a -> c`, and nothing is judged against `b`.
    assert _rows(frame) == {("native.app.a", "native.app.c", "undeclared component dependency")}
    assert _kinds(frame) == {"undeclared"}


def test_a_grant_for_another_trait_of_the_facade_does_not_cover_the_owner(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """(2) `c` binds the trait `Other` with a method `run`; `a` holds `c`, `b:T`, not `b:Run`."""
    files = {
        "a": "use crate::b::Run;\npub fn run() { crate::c::opaque().run(); }\n",
        "b": RUN,
        "c": (
            "pub trait Other { fn run(&self); }\nimpl Other for crate::b::T { fn run(&self) {} }\n"
            "pub fn opaque() -> impl crate::b::Run { crate::b::T }\n"
        ),
    }
    parts = [
        _part(
            "a",
            {"b": ["native.app.b:T"], "c": ["native.app.c:opaque", "native.app.c:Other"]},
            ("run",),
        ),
        _part("b", {}, ("T", "Run")),
        _part("c", {"b": ["native.app.b:T", "native.app.b:Run"]}, ("opaque", "Other")),
    ]
    frame = _frame(tmp_path, release_core, monkeypatch, files, parts)
    assert frame["rules"]["REQUIRES"][1] == "FAIL", frame["explained"]
    assert _rows(frame) == {("native.app.a", "native.app.b:Run", "missing dependency port")}
    assert _kinds(frame) == {"missing_port"}


def test_a_grant_for_one_of_two_modules_that_bind_a_trait_run_does_not_cover_the_other(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """(3) `b` and `e` each bind a trait `Run`; the call resolves to `e::Run`; `a` holds `b:Run`."""
    files = {
        "a": "use crate::e::Run;\npub fn run() { crate::c::opaque().run(); }\n",
        "b": RUN,
        "e": RUN,
        "c": "pub fn opaque() -> impl crate::e::Run { crate::e::T }\n",
    }
    parts = [
        _part("a", {"b": ["native.app.b:T", "native.app.b:Run"], "c": None}, ("run",)),
        _part("b", {}, ("T", "Run")),
        _part("e", {}, ("T", "Run")),
        _part("c", {"e": ["native.app.e:T", "native.app.e:Run"]}, ("opaque",)),
    ]
    frame = _frame(tmp_path, release_core, monkeypatch, files, parts)
    assert frame["rules"]["REQUIRES"][1] == "FAIL", frame["explained"]
    assert {row for row in _rows(frame) if row[1].startswith("native.app.e")} == {
        ("native.app.a", "native.app.e", "undeclared component dependency")
    }


@pytest.mark.parametrize(
    ("through", "impl_module", "expected"),
    [
        (["native.app.b:Y"], "d", "PASS"),
        # FINDING: AD-2403 says the caller reach into an impl of a third module is not checked, but
        # the core judges `a -> f` here (FAIL, never PASS). A false FAIL: pinned with its cause.
        (["native.app.b:Y"], "f", "FAIL"),
        (["native.app.b:make"], "d", "FAIL"),
    ],
    ids=["impl in the module of the type", "impl in a third module", "no port for the type"],
)
def test_the_operator_of_a_type_written_through_its_facade_is_decided_by_the_port_of_the_type(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    through: list[str],
    impl_module: str,
    expected: str,
) -> None:
    """(4) `Y` lives in `d`, `b` re-exports it. `a` holds a port for `b` and none for `d` or `f`.

    The impl lives in the module of the type: the port `b:Y` that covers the written path also
    covers the `==` (the code that a value of the type runs belongs to the type door, AD-2260 rule
    2). The impl lives in a third module: the core judges the edge to it (see the finding below).
    """
    d = B.replace(B[B.index("impl PartialEq") : B.index("pub fn hits")], "")
    impl = "impl PartialEq for crate::d::Y {\n    fn eq(&self, _other: &Self) -> bool { true }\n}\n"
    files = {
        "a": "pub fn same() -> bool { crate::b::Y == crate::b::Y }\n",
        "b": "pub use crate::d::{hits, Y};\npub fn make() -> Y { Y }\n",
        "d": d + (impl if impl_module == "d" else "").replace("crate::d::Y", "Y"),
        "f": impl if impl_module == "f" else "",
    }
    parts = _facade_parts(("b",))
    use_worker_facts_cache(tmp_path, monkeypatch)
    parts[2]["requires"][0]["through"] = through
    parts[1]["requires"].append({"component": "f", "rationale": "The root declares the module."})
    parts[3]["public"] = ["native.app.b:Y", "native.app.b:make"]
    root = repository(
        tmp_path / "repo",
        release_core,
        {
            **FACADE_SOURCES,
            "crates/app/src/lib.rs": "pub mod a;\npub mod b;\npub mod d;\npub mod f;\n",
            **{f"crates/app/src/{name}.rs": text for name, text in files.items()},
        },
        components=(
            *parts,
            {**component("f", "app", ("d",)), "packages": [], "exact_modules": ["native.app.f"]},
        ),
        rules=RULES,
    )
    frame = validate(root)["frame"]
    assert frame["rules"]["REQUIRES"][1] == expected, frame["explained"]


@pytest.mark.parametrize(
    ("through", "expected"),
    [([], "FAIL"), (["native.app.b:Y"], "UNKNOWN")],
    ids=["no port: the proven violation stays FAIL", "the port covers it: the gap decides UNKNOWN"],
)
def test_an_operator_violation_beside_an_unresolved_call_stays_fail(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    through: list[str],
    expected: str,
) -> None:
    """Proven + incomplete: `a` also calls through a `fn` pointer (an unresolved site,
    `closure_call`, AD-2616). The rules that read `a` hold UNKNOWN for that gap, but a violation
    that the compiler proved is not erased by it: FAIL > UNKNOWN (AD-2260 rule 9). With the port
    there is no violation, and the gap alone gives UNKNOWN: the exact verdict and its hold
    reason."""
    use_worker_facts_cache(tmp_path, monkeypatch)
    d = B.replace(B[B.index("impl PartialEq") : B.index("pub fn hits")], "")
    parts = _facade_parts(("b",))
    parts[2]["requires"][0]["through"] = through or ["native.app.b:make"]
    parts[3]["public"] = ["native.app.b:Y", "native.app.b:make"]
    files = {
        "crates/app/src/a.rs": (
            "pub fn same() -> bool { crate::b::Y == crate::b::Y }\n"
            "pub fn other(call: fn()) { call(); }\n"
        ),
        "crates/app/src/b.rs": "pub use crate::d::{hits, Y};\npub fn make() -> Y { Y }\n",
        "crates/app/src/d.rs": d
        + "impl PartialEq for Y {\n    fn eq(&self, _: &Y) -> bool { true }\n}\n",
    }
    root = repository(
        tmp_path / "repo",
        release_core,
        {**FACADE_SOURCES, **files},
        components=tuple(parts),
        rules=RULES,
    )
    frame = validate(root)["frame"]
    assert frame["rules"]["REQUIRES"][1] == expected, frame["explained"]
    held = {
        row["written_cause"]
        for page in frame["explain"].get("audit", {}).get("pages", [])
        for row in page
        if row["rule"] == "REQUIRES" and row.get("written_cause")
    }
    assert held == {"closure_call"}, held
    if expected == "FAIL":
        assert any(row["target"] == "native.app.b:Y" for row in frame["details"]["REQUIRES"])
