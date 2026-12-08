# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A method call names the module of its resolved implementation (AD-2260 rule 1)."""

import hashlib
import json
from pathlib import Path

import pytest
from rust_repository import CRATE_RULES, repository, rule, validate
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


IMPL = "impl crate::d::Tr for crate::d::Thing { fn m(&self) -> u32 { 1 } }\n"
NO_A_TO_D = rule(
    "NO-A-TO-D",
    "forbidden_dependency",
    source="native.app.a",
    target="native.app.d",
    include_type_checking=True,
)

# AD-2403, AD-2260 rule 2: the impl of a trait in a third module belongs to the door of the type.
# The caller is not judged against the module of the impl; the compiler still selects that impl.
CASES = {
    "no grant for the module of the impl": ("", IMPL, (), "PASS"),
    "the caller names the module of the impl": (
        "    crate::b::helper();\n",
        IMPL + "pub fn helper() {}\n",
        (),
        "FAIL",
    ),
    "a rule on the type still fails through the type door": ("", IMPL, (NO_A_TO_D,), "FAIL"),
}


@pytest.mark.parametrize("name", CASES)
def test_the_impl_of_a_third_module_is_no_caller_door(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, name: str
) -> None:
    extra, impl, rules, expected = CASES[name]
    use_worker_facts_cache(tmp_path, monkeypatch)
    parts = list(_facade_parts(("d",)))
    for grant in parts[2]["requires"]:
        grant.pop("through", None)
    parts[3]["public"] = ["native.app.b:helper"] if "helper" in impl else []
    parts[4]["public"] = ["native.app.d:Thing", "native.app.d:Tr"]
    if extra:
        parts[2]["requires"].append({"component": "b", "rationale": "The caller names the impl."})
        parts[2]["requires"][-1]["through"] = []
    root = repository(
        tmp_path / "repo",
        release_core,
        files={
            "crates/app/src/lib.rs": "pub mod a;\npub mod b;\npub mod d;\n",
            "crates/app/src/a.rs": (
                "use crate::d::{Thing, Tr};\n"
                f"pub fn f(x: &Thing) -> u32 {{\n{extra}    x.m()\n}}\n"
            ),
            "crates/app/src/b.rs": impl,
            "crates/app/src/d.rs": "pub struct Thing;\npub trait Tr { fn m(&self) -> u32; }\n",
        },
        components=tuple(parts),
        rules=(CRATE_RULES[1], *rules),
    )
    frame = validate(root)["frame"]
    found = {key: row[1] for key, row in frame["rules"].items()}
    assert found["REQUIRES"] == ("FAIL" if name.startswith("the caller names") else "PASS"), found
    assert found.get("NO-A-TO-D", "PASS") == ("FAIL" if rules else "PASS"), found
    if not extra:  # the compiler selects the impl of `b`, and the caller is not judged against it
        owners = _call_owners(tmp_path.parent / "rustc-facts", root)
        assert owners == {("app::d", "app::b", "Thing")}
    assert expected == ("FAIL" if "FAIL" in (found["REQUIRES"], found.get("NO-A-TO-D")) else "PASS")
