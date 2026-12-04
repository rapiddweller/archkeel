# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-2190: a component grant covers the identities the provider publishes."""

from pathlib import Path

import pytest
from rust_repository import CRATE_RULES, repository, validate
from rustc_dev_support import use_worker_facts_cache
from test_cli_native_rust_selected_eq_edge import FACADE_SOURCES, _facade_parts
from test_cli_native_rust_selected_eq_edge import pytestmark as pytestmark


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
        type_reach=True,
    )
    frame = validate(root)["frame"]
    assert frame["rules"]["REQUIRES"][1] == ("FAIL" if denied else "UNKNOWN")
    if not denied:
        assert (
            "rust_type_reach is declared but has no approved decision"
            in frame["explained"]["REQUIRES"]
        )
    sites = {
        (frame["locations"][key]["path"], frame["locations"][key]["line"], row["target"])
        for row in frame["details"].get("REQUIRES", [])
        for key in row["evidence"]
    }
    assert sites == {("crates/app/src/a.rs", line, "native.app.d") for line in denied}
