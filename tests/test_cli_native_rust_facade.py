# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-2190: a component grant covers the identities the provider publishes."""

from pathlib import Path

import pytest
from rust_repository import CRATE_RULES, component, repository, validate
from rustc_dev_support import use_worker_facts_cache
from test_cli_native_rust_selected_eq_edge import FACADE_SOURCES, _facade_parts
from test_cli_native_rust_selected_eq_edge import pytestmark as pytestmark


@pytest.mark.parametrize(
    ("source", "expected"),
    [
        ("pub fn check(x: &crate::b::Shown) { x.read(); }", "PASS"),
        ("use crate::b::Shown as T;\npub fn check(x: &T) { x.read(); }", "PASS"),
        ("pub fn check(x: &crate::b::Shown) { let y = x; y.read(); }", "UNKNOWN"),
        ("pub fn check(x: &crate::b::Shown) { let x = x; x.read(); }", "UNKNOWN"),
        ("pub fn check((x,): (&crate::b::Shown,)) { x.read(); }", "UNKNOWN"),
    ],
)
def test_method_route_requires_the_written_parameter_binding(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, source: str, expected: str
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    parts = _facade_parts(("b",))
    parts[2]["requires"][0].pop("through")
    parts[3]["public"] = ["native.app.b:Shown"]
    parts[4]["public"] = ["native.app.d:Y"]
    root = repository(
        tmp_path / "parameter",
        release_core,
        {
            **FACADE_SOURCES,
            "crates/app/src/a.rs": source,
            "crates/app/src/b.rs": "pub use crate::d::Y as Shown;\n",
            "crates/app/src/d.rs": "pub struct Y;\nimpl Y { pub fn read(&self) {} }\n",
        },
        components=parts,
        rules=(CRATE_RULES[1],),
    )
    frame = validate(root)["frame"]
    assert frame["rules"]["REQUIRES"][1] == expected


@pytest.mark.parametrize(
    ("published", "denied"),
    [((), {2, 3}), (("Shown",), {3}), (("Shown", "Sibling"), set())],
)
def test_a_facade_grant_covers_only_its_published_identities(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    published: tuple[str, ...],
    denied: set[int],
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    parts = _facade_parts(("b",))
    parts[2]["requires"][0].pop("through")
    parts[3]["public"] = [f"native.app.b:{name}" for name in ("make", "sibling", *published)]
    parts[4]["public"] = ["native.app.d:Y", "native.app.d:Sibling"]
    root = repository(
        tmp_path / "facade",
        release_core,
        {
            **FACADE_SOURCES,
            "crates/app/src/a.rs": (
                "pub fn check() {\n    crate::b::make().read();\n"
                "    crate::b::sibling().read();\n}\n"
            ),
            "crates/app/src/b.rs": (
                "pub use crate::d::{Sibling, Y as Shown};\n"
                "pub fn make() -> Shown { Shown }\n"
                "pub fn sibling() -> Sibling { Sibling }\n"
            ),
            "crates/app/src/d.rs": (
                "pub struct Y;\nimpl Y { pub fn read(&self) {} }\n"
                "pub struct Sibling;\nimpl Sibling { pub fn read(&self) {} }\n"
            ),
        },
        components=parts,
        rules=(CRATE_RULES[1],),
    )
    frame = validate(root)["frame"]
    assert frame["rules"]["REQUIRES"][1] == ("FAIL" if denied else "PASS")
    sites = {
        (frame["locations"][key]["path"], frame["locations"][key]["line"], row["target"])
        for row in frame["details"].get("REQUIRES", [])
        for key in row["evidence"]
    }
    assert sites == {("crates/app/src/a/mod.rs", line, "native.app.d") for line in denied}


@pytest.mark.parametrize("written_route", [True, False])
def test_an_unrelated_facade_does_not_authorize_an_operation(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, written_route: bool
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    parts = _facade_parts(("b", "c"))
    parts[1]["requires"].append({"component": "c", "rationale": "Publish the facade."})
    for grant in parts[2]["requires"]:
        grant.pop("through")
    parts[3]["public"] = ["native.app.b:make"]
    parts[4]["public"] = ["native.app.d:Y"]
    unrelated = {
        **component("c", "app", ("d",)),
        "packages": [],
        "exact_modules": ["native.app.c"],
        "public": ["native.app.c:Shown"],
    }
    operation = (
        "crate::b::make().read();"
        if written_route
        else ("let value = crate::b::make(); value.read();")
    )
    root = repository(
        tmp_path / "facade",
        release_core,
        {
            **FACADE_SOURCES,
            "crates/app/src/lib.rs": "pub mod a;\npub mod b;\npub mod c;\npub mod d;\n",
            "crates/app/src/a.rs": f"pub fn check() {{\n    {operation}\n}}\n",
            "crates/app/src/b.rs": "pub fn make() -> crate::d::Y { crate::d::Y }\n",
            "crates/app/src/c.rs": "pub use crate::d::Y as Shown;\n",
            "crates/app/src/d.rs": "pub struct Y;\nimpl Y { pub fn read(&self) {} }\n",
        },
        components=(*parts, unrelated),
        rules=(CRATE_RULES[1],),
    )
    frame = validate(root)["frame"]
    findings = frame["details"].get("REQUIRES", [])
    assert frame["rules"]["REQUIRES"][1] == ("FAIL" if written_route else "UNKNOWN")
    if written_route:
        [finding] = findings
        assert finding["target"] == "native.app.d"
        [evidence] = finding["evidence"]
        location = frame["locations"][evidence]
        assert (location["path"], location["line"]) == ("crates/app/src/a/mod.rs", 2)
    else:
        assert not findings
        [hold] = [
            row
            for page in frame["explain"]["audit"]["pages"]
            for row in page
            if row["rule"] == "REQUIRES" and row.get("written_cause") == "cause_not_recorded"
        ]
        [evidence] = hold["evidence"]
        location = frame["locations"][evidence]
        assert (location["path"], location["line"]) == ("crates/app/src/a/mod.rs", 2)
