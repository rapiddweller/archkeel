# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#3152: the last name of a Rust type does not prove which type a signature uses."""

from __future__ import annotations

import json
import shutil
from pathlib import Path

import pytest
from corpus_support import commit_tree
from rust_repository import component, repository, rule, statuses, validate

pytestmark = pytest.mark.skipif(shutil.which("cargo") is None, reason="the core reads Cargo")

OTHER = "pub struct Order;\npub struct Invoice;\npub mod deep { pub struct Order; }\n"
# (name, source of `api.rs`, declared return type, verdict)
CASES = [
    ("path", "pub fn load() -> crate::other::Order { todo!() }", "Order", "UNKNOWN"),
    ("use", "use crate::other::Order;\npub fn load() -> Order { todo!() }", "Order", "UNKNOWN"),
    (
        "renamed use",
        "use crate::other::Invoice as Order;\npub fn load() -> Order { todo!() }",
        "Order",
        "UNKNOWN",
    ),
    ("glob", "use crate::other::*;\npub fn load() -> Order { todo!() }", "Order", "UNKNOWN"),
    (
        "self",
        "pub struct Order;\npub fn load() -> self::Order { todo!() }",
        "Order",
        "UNKNOWN",
    ),
    (
        "nested module",
        "pub fn load() -> crate::other::deep::Order { todo!() }",
        "Order",
        "UNKNOWN",
    ),
    (
        "type alias",
        "type Order = crate::other::Invoice;\npub fn load() -> Order { todo!() }",
        "Order",
        "UNKNOWN",
    ),
    (
        "in a list",
        "pub fn load() -> Vec<crate::other::Order> { todo!() }",
        {"list": "Order"},
        "UNKNOWN",
    ),
    ("declared type", "pub fn load() -> crate::model::Order { todo!() }", "Order", "UNKNOWN"),
    ("builtin", "pub fn load() -> i64 { 0 }", "integer", "PASS"),
    ("other builtin", "pub fn load() -> String { todo!() }", "integer", "FAIL"),
    ("hidden", "pub struct String;\npub fn load() -> String { String }", "text", "UNKNOWN"),
    (
        "glob hides String",
        "mod other { pub struct String; }\nuse other::*;\npub fn load() -> String { String }",
        "text",
        "UNKNOWN",
    ),
    (
        "renamed",
        "use crate::other::Order as String;\npub fn load() -> String { String }",
        "text",
        "UNKNOWN",
    ),
    ("omitted unit", "pub fn load() {}", "unit", "PASS"),
    ("different unit", "pub fn load() {}", "integer", "FAIL"),
]
for item, annotation, declared in [
    ("pub struct Vec<T>(T);", "Vec::<u8>", "bytes"),
    ("pub struct Vec<'a,T>(&'a T);", "Vec<'static,u8>", "bytes"),
    ("pub struct Option<'a,T>(&'a T);", "Option<'static,String>", {"optional": "text"}),
    ("pub struct String<'a>(&'a bool);", "String<'static>", "text"),
]:
    source = (
        f"macro_rules! gen_type {{ () => {{ {item} }} }}\ngen_type!();\n"
        f"pub fn load() -> {annotation} {{ todo!() }}"
    )
    CASES.append((annotation, source, declared, "UNKNOWN"))


@pytest.mark.parametrize(
    ("source", "declared", "verdict"), [c[1:] for c in CASES], ids=[c[0] for c in CASES]
)
def test_a_named_rust_type_gives_no_pass_by_its_last_name(
    tmp_path: Path, core_binary: Path, source: str, declared: object, verdict: str
) -> None:
    files = {
        "crates/app/src/lib.rs": "pub mod api;\npub mod model;\npub mod other;\n",
        "crates/app/src/api.rs": source + "\n",
        "crates/app/src/model.rs": "pub struct Order;\n",
        "crates/app/src/other.rs": OTHER,
    }
    order = {"kind": "opaque", "name": "Order", "binding": "native.app.model:Order"}
    part = {**component("app", "app"), "public": ["native.app.api:load"], "types": [order]}
    root = repository(tmp_path, core_binary, files, (part,), (rule("SIG", "signature_conformity"),))
    path = root / "crates/app/.archkeel.json"
    node = json.loads(path.read_text())
    node["provides"][0]["operations"][0]["signature"] = {"parameters": [], "returns": declared}
    path.write_text(json.dumps(node))
    commit_tree(root)
    assert statuses(validate(root, allow_build=False))["SIG"] == verdict
