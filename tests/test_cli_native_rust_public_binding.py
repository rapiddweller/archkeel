# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A Rust public binding must lead to the declared item, not a same-name type."""

import json
from pathlib import Path

import pytest
from rust_repository import component, repository, rule, validate


@pytest.mark.parametrize(
    ("variants", "expected", "mismatch"),
    [
        ("Idle, Ready {}, Done()", "PASS", None),
        ("Idle, Ready { count: u8 }, Done()", "FAIL", "Ready"),
        ("Idle, Ready {}, Done(())", "FAIL", "Done"),
        ("Idle, Ready { #[cfg(unix)] count: u8 }, Done()", "UNKNOWN", None),
    ],
)
def test_plain_variants_require_zero_measured_fields(
    core_binary: Path, tmp_path: Path, variants: str, expected: str, mismatch: str | None
) -> None:
    base = component("base", "base_crate")
    base["types"] = [
        {
            "name": "State",
            "kind": "enumeration",
            "binding": "native.base_crate:State",
            "values": ["Idle", "Ready", "Done"],
        }
    ]
    files = {"crates/base/src/lib.rs": f"pub enum State {{ {variants} }}\npub fn make() {{}}\n"}
    parts = (base, component("app", "app", ("base",)))
    repository(tmp_path, core_binary, files, parts, (rule("SIG", "signature_conformity"),))
    frame = validate(tmp_path)["frame"]
    assert frame["rules"]["SIG"][1] == expected, frame["details"]
    if mismatch:
        (finding,) = [row for row in frame["verification"]["findings"] if row["rule"] == "SIG"]
        assert finding["target"].startswith(f"variant {mismatch}:")
        assert finding["contract_declaration"] == "component:base#types.State"
    if expected == "UNKNOWN":
        assert "partial" in frame["rule_holds"]["SIG"][0]["reason"]


@pytest.mark.parametrize(
    ("outer", "inner", "expected"),
    [
        ("#[cfg(any())]", "", "UNKNOWN"),
        ("", "#[cfg(any())]", "UNKNOWN"),
        ("", "#[cfg_attr(all(), cfg(any()))]", "UNKNOWN"),
        ("#[allow(dead_code)]", "#[inline]", "PASS"),
    ],
)
def test_operation_needs_an_unconditional_method(
    core_binary: Path, tmp_path: Path, outer: str, inner: str, expected: str
) -> None:
    source = (
        "pub fn make() {}\npub struct State;\n"
        f"{outer} impl State {{ {inner} pub fn read(&self) -> i32 {{ 2 }} }}\n"
    )
    parts = (component("base", "base_crate"), component("app", "app", ("base",)))
    repository(
        tmp_path,
        core_binary,
        {"crates/base/src/lib.rs": source},
        parts,
        (rule("SIG", "signature_conformity"),),
    )
    path = tmp_path / "crates/base/.archkeel.json"
    node = json.loads(path.read_text())
    operation = {
        "name": "read",
        "binding": "native.base_crate.State:read",
        "signature": {"parameters": [], "returns": "integer"},
    }
    node.setdefault("provides", []).append({"id": "state", "operations": [operation]})
    path.write_text(json.dumps(node))
    frame = validate(tmp_path)["frame"]
    assert frame["rules"]["SIG"][1] == expected, frame["details"]
    if expected == "UNKNOWN":
        assert "state.read" in frame["rule_holds"]["SIG"][0]["reason"]


def test_signature_findings_identify_the_declaring_surface(
    core_binary: Path, tmp_path: Path
) -> None:
    base = component("base", "base_crate")
    base["types"] = [
        {
            "name": "state",
            "kind": "opaque",
            "binding": "native.base_crate:State",
            "methods": [
                {
                    "name": "read",
                    "binding": "native.base_crate.State:read",
                    "signature": {"parameters": [], "returns": "integer"},
                }
            ],
        }
    ]
    files = {
        "crates/base/src/lib.rs": (
            "pub struct State;\nimpl State { pub fn read(&self) -> bool { true } }\n"
            "pub fn make() {}\npub fn read() -> bool { true }\n"
        )
    }
    parts = (base, component("app", "app", ("base",)))
    repository(tmp_path, core_binary, files, parts, (rule("SIG", "signature_conformity"),))
    path = tmp_path / "crates/base/.archkeel.json"
    node = json.loads(path.read_text())
    operation = {**node["types"][0]["methods"][0], "binding": "native.base_crate:read"}
    node.setdefault("provides", []).append({"id": "state", "operations": [operation]})
    path.write_text(json.dumps(node))
    frame = validate(tmp_path)["frame"]
    rows = [row for row in frame["verification"]["findings"] if row["rule"] == "SIG"]
    assert {(row["observed_binding"], row["contract_declaration"]) for row in rows} == {
        ("native.base_crate.State:read", "component:base#types.state.methods.read"),
        ("native.base_crate:read", "component:base#provides.state.read"),
    }
    assert len({row["id"] for row in rows}) == len(rows) == 2


@pytest.mark.parametrize(
    ("route", "expected"),
    [
        ("pub use inner::Item as Published;", "PASS"),
        ("pub use inner::Unit as Published;", "PASS"),
        ("pub use inner::{Item as Published, Other};", "PASS"),
        ("pub use inner::Other as Published;", "FAIL"),
        ("pub use inner::*;", "PASS"),
        ("pub use inner::*; pub struct Published { pub value: i64 }", "FAIL"),
        ("pub use inner::Item as Published; pub use inner::Item as Second;", "PASS"),
        (
            "#[cfg(debug_assertions)] pub struct Published {}\n"
            "#[cfg(not(debug_assertions))] pub use inner::Other as Published;",
            "UNKNOWN",
        ),
        (
            "#[cfg(debug_assertions)] pub use inner::Item as Published;\n"
            "#[cfg(not(debug_assertions))] pub use inner::Other as Published;",
            "UNKNOWN",
        ),
    ],
)
def test_public_type_uses_the_compiler_declaration(
    core_binary: Path, tmp_path: Path, route: str, expected: str
) -> None:
    base = component("base", "base_crate")
    base["types"] = [
        {"name": "Published", "kind": "opaque", "binding": "native.base_crate:Published"}
    ]
    files = {
        "crates/base/src/lib.rs": f"mod inner;\n{route}\npub fn make() {{}}\n",
        "crates/base/src/inner.rs": (
            "pub struct Item {}\npub struct Other { pub value: i64 }\npub struct Published {}\n"
            "pub struct Unit;\n"
        ),
    }
    parts = (base, component("app", "app", ("base",)))
    rules = (rule("SIG", "signature_conformity"),)
    repository(tmp_path, core_binary, files, parts, rules)
    frame = validate(tmp_path)["frame"]
    assert frame["rules"]["SIG"][1] == expected, frame["details"]
    if expected == "FAIL":
        assert "field value" in str(frame["details"]["SIG"])
    if expected == "UNKNOWN":
        reasons = str(frame["rule_holds"]["SIG"])
        assert "not_sole" in reasons and "release:default" in reasons and "EVD-" in reasons


@pytest.mark.parametrize(("kind", "expected"), [("alias", "PASS"), ("record", "UNKNOWN")])
def test_reexport_keeps_the_alias_declaration(
    core_binary: Path, tmp_path: Path, kind: str, expected: str
) -> None:
    base = component("base", "base_crate")
    base["types"] = [{"name": "Published", "kind": kind, "binding": "native.base_crate:Published"}]
    if kind == "record":
        base["types"][0]["fields"] = [{"name": "value", "type": "integer"}]
    files = {
        "crates/base/src/lib.rs": (
            "mod inner;\npub use inner::Alias as Published;\npub fn make() {}\n"
        ),
        "crates/base/src/inner.rs": "pub struct Item { pub value: i64 }\npub type Alias = Item;\n",
    }
    parts = (base, component("app", "app", ("base",)))
    repository(tmp_path, core_binary, files, parts, (rule("SIG", "signature_conformity"),))
    frame = validate(tmp_path)["frame"]
    assert frame["rules"]["SIG"][1] == expected
    if kind == "record":
        assert "record field inventory not measured" in str(frame["rule_holds"]["SIG"])


def test_unbuilt_route_keeps_its_source_evidence(core_binary: Path, tmp_path: Path) -> None:
    base = component("base", "base_crate")
    base["types"] = [{"name": "Item", "kind": "opaque", "binding": "native.base_crate:Item"}]
    files = {
        "crates/base/src/lib.rs": (
            "mod inner;\n"
            '#[cfg(not(feature="alt"))] pub use inner::Item;\n'
            '#[cfg(feature="alt")] pub use inner::Other as Item;\n'
            "pub fn make() {}\n"
        ),
        "crates/base/src/inner.rs": "pub struct Item {}\npub struct Other { pub value: i64 }\n",
    }
    parts = (base, component("app", "app", ("base",)))
    repository(tmp_path, core_binary, files, parts, (rule("SIG", "signature_conformity"),))
    frame = validate(tmp_path)["frame"]
    assert frame["rules"]["SIG"][1] == "UNKNOWN"
    reasons = str(frame["rule_holds"]["SIG"])
    assert "missing_compiler_evidence" in reasons and "EVD-" in reasons


def test_builtin_conformity_needs_evidence_for_a_reexport(
    core_binary: Path, tmp_path: Path
) -> None:
    base = component("base", "base_crate")
    base["types"] = [
        {
            "name": "Item",
            "kind": "record",
            "binding": "native.base_crate:Item",
            "fields": [{"name": "value", "type": "integer"}],
        }
    ]
    files = {
        "crates/base/src/lib.rs": "mod inner;\npub use inner::Item;\npub fn make() {}\n",
        "crates/base/src/inner.rs": "pub struct Item { pub value: i64 }\n",
    }
    repository(tmp_path, core_binary, files, (base, component("app", "app", ("base",))), ())
    assert validate(tmp_path)["frame"]["rules"]["S8-CONFORMITY"][1] == "PASS"
    denied = validate(tmp_path, allow_build=False)["frame"]
    assert denied["rules"]["S8-CONFORMITY"][1] == "UNKNOWN"


def test_variant_fields_use_compiler_bindings(core_binary: Path, tmp_path: Path) -> None:
    base = component("base", "base_crate")
    base["types"] = [
        {
            "name": "Event",
            "kind": "enumeration",
            "binding": "native.base_crate:Event",
            "values": [
                {"name": "Tick", "fields": [{"name": "value", "type": "integer"}]},
                {"name": "Move", "fields": [{"name": "x", "type": "text"}]},
            ],
        }
    ]
    path = "crates/base/src/lib.rs"
    source = "pub enum Event { Tick(u64), Move { x: String } }\npub fn make() {}\n"
    parts = (base, component("app", "app", ("base",)))
    repository(tmp_path, core_binary, {path: source}, parts, (rule("SIG", "signature_conformity"),))
    assert validate(tmp_path, allow_build=False)["frame"]["rules"]["SIG"][1] == "UNKNOWN"
    assert validate(tmp_path)["frame"]["rules"]["SIG"][1] == "PASS"
    (tmp_path / path).write_text(source.replace("String", "bool"))
    frame = validate(tmp_path)["frame"]
    assert frame["rules"]["SIG"][1] == "FAIL"
    assert "variant Move.x: declared text, measured bool" in str(frame["details"]["SIG"])
