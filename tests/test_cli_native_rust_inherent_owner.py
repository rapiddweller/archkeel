# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A method call names the module of its resolved implementation (AD-2260 rule 1)."""

import hashlib
import json
from pathlib import Path

import pytest
from rust_repository import CRATE_RULES, repository, validate
from rustc_dev_support import use_worker_facts_cache
from test_cli_native_rust_selected_eq_edge import _facade_parts
from test_cli_native_rust_selected_eq_edge import pytestmark as pytestmark


def _call_owners(cache: Path, root: Path) -> set[tuple[str, str | None, str]]:
    sources = {
        f"crates/app/src/{name}": hashlib.sha256(
            (root / "crates/app/src" / name).read_bytes()
        ).hexdigest()
        for name in ("a/mod.rs", "b/mod.rs", "d/mod.rs")
    }
    owners = set()
    for path in cache.glob("work-v2/*/default/raw/app-*.jsonl"):
        rows = [json.loads(line) for line in path.read_text().splitlines()]
        header = rows[0]
        if header["test"] or not sources.items() <= dict(header["files"]).items():
            continue
        names = next(row["v"] for row in rows if row["k"] == "str")
        for row in rows:
            if (
                row["k"] == "door_site"
                and names[row["file"]] == "crates/app/src/a/mod.rs"
                and row["line"] == 3
                and row["site"] is not None
                and row["site"][0] == 1
            ):
                physical = row["site"][9]
                owners.add(
                    (
                        names[row["site"][1]],
                        names[physical[0]] if physical else None,
                        names[row["site"][3]],
                    )
                )
    return owners


# KNOWN FALSE FAIL (AD-2403: the impl of a third module is no caller door): the core judges the edge
# `a -> b` of the selected impl. v6 has no grant for an impl module (an impl names no operation), so
# the granted form `(True, "PASS")` cannot be written: it is dropped, and the FAIL stays pinned.
@pytest.mark.parametrize(("grant_b", "expected"), [(False, "FAIL")])
def test_a_concrete_trait_call_checks_the_selected_impl(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    grant_b: bool,
    expected: str,
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    parts = list(_facade_parts(("b", "d") if grant_b else ("d",)))
    for grant in parts[2]["requires"]:
        grant.pop("through", None)
    parts[4]["public"] = ["native.app.d:Thing", "native.app.d:Tr"]
    root = repository(
        tmp_path / "repo",
        release_core,
        files={
            "crates/app/src/lib.rs": "pub mod a;\npub mod b;\npub mod d;\n",
            "crates/app/src/a.rs": (
                "use crate::d::{Thing, Tr};\npub fn f(x: &Thing) -> u32 {\n    x.m()\n}\n"
            ),
            "crates/app/src/b.rs": (
                "impl crate::d::Tr for crate::d::Thing { fn m(&self) -> u32 { 1 } }\n"
            ),
            "crates/app/src/d.rs": "pub struct Thing;\npub trait Tr { fn m(&self) -> u32; }\n",
        },
        components=tuple(parts),
        rules=(CRATE_RULES[1],),
    )
    frame = validate(root)["frame"]
    assert frame["rules"]["REQUIRES"][1] == expected, frame["explained"]
    assert _call_owners(tmp_path.parent / "rustc-facts", root) == {("app::d", "app::b", "Thing")}
    if not grant_b:
        assert any(
            row["target"] == "native.app.b"
            and any(
                frame["locations"][key]["path"] == "crates/app/src/a/mod.rs"
                and frame["locations"][key]["line"] == 3
                for key in row["evidence"]
            )
            for row in frame["details"]["REQUIRES"]
        )
