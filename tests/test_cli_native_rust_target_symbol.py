# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-668: a `target_symbol` rule sees each Rust form that names the item.

The crate `base` defines `enum Profile`; the rule forbids `app` to name it. rustc accepts each
plant.
Each form that names the item (by its name, by a `use ... as` alias, by a variant path, by a glob of
the enum, or by a re-export under another name) gives FAIL. A glob of a whole crate of the workspace
is read as a glob of its root module and gives FAIL too (AD-772). A route that the scan does not
prove beside a rename of the item gives UNKNOWN, never PASS. A type alias is an
item of its own, as a function that returns the type: a use of the alias names no `Profile`.
Such a use, and a call of `make` alone, still reach `base.vocab`, where the derived `PartialEq` of
`Profile` runs: the value flow cannot prove that `app` holds no `Profile`, so the rule is UNKNOWN
with the trait-dispatch gap `app -> base.vocab` (AD-806), never PASS.
"""

from __future__ import annotations

import json
import shutil
from pathlib import Path

import pytest
from core_support import runtime_statuses as statuses
from corpus_support import commit_tree
from rust_repository import component, repository, rule, validate
from test_cli_native_rust_interface import _rustc_accepts

pytestmark = pytest.mark.skipif(shutil.which("cargo") is None, reason="rustc is the oracle")

VOCAB = "#[derive(PartialEq)]\npub enum Profile {\n    Python,\n    Dart,\n}\n"
BASE = "mod vocab;\npub use vocab::Profile;\npub type Alias = vocab::Profile;\npub fn make() {}\n"
RENAMED = "mod vocab;\npub use vocab::Profile as Lang;\npub fn make() {}\n"
# An item-place macro call: the scan does not prove a route through this root to its end.
OPAQUE = "macro_rules! nothing {\n    () => {};\n}\nnothing!();\n"
# (name, root of base, source of app, status)
PLANTS = [
    (
        "use",
        BASE,
        "use base_crate::Profile;\npub fn f(p: Profile) -> bool {\n    p == Profile::Dart\n}\n",
        "FAIL",
    ),
    ("path", BASE, "pub fn f() {\n    let _x = base_crate::Profile::Dart;\n}\n", "FAIL"),
    (
        "use alias",
        BASE,
        "use base_crate::Profile as P;\npub fn f() {\n    let _x = P::Dart;\n}\n",
        "FAIL",
    ),
    (
        "variant",
        BASE,
        "use base_crate::Profile::Dart;\npub fn f() {\n    let _x = Dart;\n}\n",
        "FAIL",
    ),
    (
        "glob of the enum",
        BASE,
        "use base_crate::Profile::*;\npub fn f() {\n    let _x = Dart;\n}\n",
        "FAIL",
    ),
    (
        "local type alias",
        BASE,
        "type L = base_crate::Profile;\npub fn f() {\n    let _x = L::Dart;\n}\n",
        "FAIL",
    ),
    (
        "macro body",
        BASE,
        "macro_rules! d {\n    () => {\n        base_crate::Profile::Dart\n    };\n}\n"
        "pub fn f() {\n    let _x = d!();\n}\n",
        "FAIL",
    ),
    (
        "re-export under another name",
        RENAMED,
        "pub fn f() {\n    let _x = base_crate::Lang::Dart;\n}\n",
        "FAIL",
    ),
    (
        "glob of the crate",
        BASE,
        "use base_crate::*;\npub fn f() {\n    let _x = Profile::Dart;\n    make();\n}\n",
        "FAIL",
    ),
    (
        "unproven route beside a rename",
        OPAQUE + RENAMED,
        "pub fn f() {\n    let _x = base_crate::Lang::Dart;\n}\n",
        "UNKNOWN",
    ),
    (
        "unproven route and no rename",
        OPAQUE + BASE,
        "pub fn f() {\n    base_crate::make();\n}\n",
        "UNKNOWN",
    ),
    (
        "type alias of base",
        BASE,
        "pub fn f() {\n    let _x = base_crate::Alias::Dart;\n}\n",
        "UNKNOWN",
    ),
    ("no use of the item", BASE, "pub fn f() {\n    base_crate::make();\n}\n", "UNKNOWN"),
]
RULE = rule(
    "NO-PROFILE",
    "forbidden_dependency",
    source="native.app",
    target="native",
    target_symbol="Profile",
    include_type_checking=True,
)

FACTORY = BASE + (
    "pub struct Facts { pub profile: Profile }\n"
    "pub fn facts() -> Facts { Facts { profile: Profile::Rust } }\n"
    "pub fn profile() -> &'static Profile { &Profile::Rust }\n"
)
PROFILE_METHODS = """#[derive(PartialEq)]
pub enum Profile { Rust, Python }
impl Profile {
    pub fn make() -> Self { Self::Rust }
    pub fn label(&self) -> u8 {
        match self { Self::Rust => 1, Self::Python => 2 }
    }
}
pub struct Safe;
impl Safe { pub fn make() -> Self { Self } }
struct Stored;
impl Drop for Stored { fn drop(&mut self) {} }
pub fn allowed() {}
"""
ERASED_SOURCE = "static COUNT: u8 = 0;\npub fn f() -> u8 { COUNT }\n"


@pytest.mark.parametrize(
    ("base", "app", "status", "legacy"),
    [
        (
            FACTORY,
            "pub fn f() -> bool { base_crate::profile() != base_crate::profile() }\n",
            "PASS",
            "UNKNOWN",
        ),
        # AD-2260 D4: no written dependency on Profile exists in either no-use case.
        (
            BASE + "pub use vocab::Safe;\n",
            "use base_crate::Safe;\npub fn f() { let _ = Safe::make(); }\n",
            "PASS",
            "PASS",
        ),
        (
            RENAMED,
            "use base_crate::Lang;\npub fn f() { let _ = Lang::make(); }\n",
            "FAIL",
            "FAIL",
        ),
        (
            OPAQUE + BASE + "pub use vocab::Safe;\n",
            "use base_crate::Safe;\npub fn f() { let _ = Safe::make(); }\n",
            "UNKNOWN",
            "UNKNOWN",
        ),
        (
            FACTORY,
            "pub fn f() -> u8 { base_crate::facts().profile.label() }\n",
            "PASS",
            "UNKNOWN",
        ),
        (
            BASE,
            ERASED_SOURCE,
            "PASS",
            "PASS",
        ),
        (RENAMED, "pub fn f(_: base_crate::Lang) {}\n", "FAIL", "FAIL"),
        (BASE, "use base_crate::*;\npub fn f() { let _ = Profile::Rust; }\n", "FAIL", "FAIL"),
        (BASE, "use base_crate::*;\npub fn f(_: Profile) {}\n", "UNKNOWN", "UNKNOWN"),
        (
            BASE,
            "pub fn f() -> bool { None::<base_crate::Profile>.is_some() }\n",
            "FAIL",
            "FAIL",
        ),
        (
            FACTORY,
            "pub fn f() -> bool { let a = base_crate::profile(); "
            "let b = if true { a } else { a }; let _ = b.label(); "
            "a != base_crate::profile() }\n",
            "PASS",
            "UNKNOWN",
        ),
        (
            FACTORY.replace("mod vocab;", "pub mod vocab;"),
            "pub fn f() { base_crate::vocab::allowed(); let a = base_crate::profile(); "
            "let b = if true { a } else { a }; let _ = b.label(); }\n",
            "PASS",
            "PASS",
        ),
        (
            FACTORY,
            "pub fn f() -> bool { matches!(base_crate::profile(), base_crate::Profile::Rust) "
            "&& base_crate::profile() != base_crate::profile() }\n",
            "FAIL",
            "FAIL",
        ),
        (OPAQUE + RENAMED, "pub fn f(_: base_crate::Lang) {}\n", "UNKNOWN", "UNKNOWN"),
    ],
    ids=[
        "default-ne",
        "qualified-safe",
        "qualified-alias",
        "qualified-open-binding",
        "field",
        "erased-destructor",
        "alias",
        "glob",
        "unproved-glob",
        "type-arg",
        "dispatch-and-operator",
        "named-site-beside-known-edge",
        "written-pattern-and-operator",
        "open-route",
    ],
)
def test_source_names_do_not_read_execution(
    release_core: Path, tmp_path: Path, base: str, app: str, status: str, legacy: str
) -> None:
    files = {
        "crates/base/src/lib.rs": base,
        "crates/base/src/vocab.rs": PROFILE_METHODS,
        "crates/app/src/lib.rs": app,
    }
    parts = (component("base", "base_crate"), component("app", "app", ("base",)))
    named = {**RULE, "id": "SOURCE-NAMES", "source_symbol_only": True}
    repository(tmp_path, release_core, files, parts, (RULE, named))
    path = tmp_path / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["schema_version"] = "3.19.0"
    path.write_text(json.dumps(contract, indent=2))
    commit_tree(tmp_path)
    _rustc_accepts(tmp_path)
    result = validate(tmp_path)
    found = statuses(result)
    assert found["NO-PROFILE"] == legacy, result["frame"].get("explained")
    assert found["SOURCE-NAMES"] == status, result["frame"].get("explained")
    if legacy == "UNKNOWN":
        assert result["frame"]["collection_gaps"], result["frame"]
    if app == ERASED_SOURCE:
        # AD-2260 D4: an unheld value does not add a written dependency.
        assert not result["frame"]["collection_gaps"]


@pytest.mark.parametrize(("name", "base", "app", "status"), PLANTS, ids=[p[0] for p in PLANTS])
def test_each_rust_form_that_names_the_item_never_passes(
    core_binary: Path, tmp_path: Path, name: str, base: str, app: str, status: str
) -> None:
    files = {
        "crates/base/src/lib.rs": base,
        "crates/base/src/vocab.rs": VOCAB,
        "crates/app/src/lib.rs": app,
    }
    parts = (component("base", "base_crate"), component("app", "app", ("base",)))
    repository(tmp_path, core_binary, files, parts, (RULE,))
    path = tmp_path / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["schema_version"] = "3.14.0"
    path.write_text(json.dumps(contract, indent=2))
    commit_tree(tmp_path)
    _rustc_accepts(tmp_path)
    result = validate(tmp_path)
    assert statuses(result)["NO-PROFILE"] == status, (name, result["frame"].get("details"))
    if name == "unproven route beside a rename":
        frame = result["frame"]
        audit = frame["explain"]["audit"]
        rows = [row for page in audit["pages"] for row in page]
        assert len(rows) == audit["total"]
        [held] = [
            row
            for row in rows
            if row["rule"] == "NO-PROFILE" and "unproven publication route" in row["blocker"]
        ]
        assert held["blocker"] == "interface_boundary: unproven publication route: uncertain_hop"
        assert held["route"] == {
            "source": "native.app",
            "target": "native.base_crate",
            "name": "Lang",
            "withheld_at": "native.base_crate.Lang",
        }
        assert {frame["locations"][site]["path"] for site in held["evidence"]} == {
            "crates/app/src/lib.rs"
        }
        assert {frame["locations"][site]["line"] for site in held["evidence"]} == {2}
        assert held["first_action"] == "Provide the missing route evidence for the import."
