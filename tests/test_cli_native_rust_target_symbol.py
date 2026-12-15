# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-668: a `target_symbol` rule sees each Rust form that names the item.

The crate `base` defines `enum Profile`; the rule forbids `app` to name it. rustc accepts each
plant.
Each form that names the item (by its name, by a `use ... as` alias, by a variant path, by a glob of
the enum, or by a re-export under another name) gives FAIL. A glob of a whole crate of the workspace
is read as a glob of its root module and gives FAIL too (AD-772). The compiler proves each route
(AD-2260 rule 5): a macro that writes a re-export is expanded, so a rename beside it is a door and
gives FAIL. A type alias is an item of its own, as a function that returns the type: a use of the
alias names no `Profile`, and a call of `make` alone writes no door to it. These give PASS
(AD-2260 rules 1 and 6; AD-806 is superseded). Without the compiler facts no plant passes: the
result is UNKNOWN.
"""

from __future__ import annotations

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
        # rustc expands the item macro and proves the re-export `Lang` of `Profile`: a door, FAIL.
        "FAIL",
    ),
    (
        "unproven route and no rename",
        OPAQUE + BASE,
        "pub fn f() {\n    base_crate::make();\n}\n",
        # rustc expands the empty item macro: no route to `Profile` is left open; no door
        # to it: PASS.
        "PASS",
    ),
    (
        "type alias of base",
        BASE,
        "pub fn f() {\n    let _x = base_crate::Alias::Dart;\n}\n",
        # A written path is a door of the item that its last segment binds, also through an alias.
        "FAIL",
    ),
    # No door to `Profile` is written; the call of `make` binds to `make` alone (AD-806 is
    # superseded).
    ("no use of the item", BASE, "pub fn f() {\n    base_crate::make();\n}\n", "PASS"),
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
    ("base", "app", "status", "plain"),
    [
        (
            FACTORY,
            "pub fn f() -> bool { base_crate::profile() != base_crate::profile() }\n",
            # AD-2260: the operator on references selects a core blanket impl, a door
            # to its provider;
            # no door to `Profile`. The trait-execution gap of AD-806 is superseded.
            "PASS",
            "PASS",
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
            # rustc expands the empty item macro: the route to `Safe` is proved; no
            # door to `Profile`.
            "PASS",
            "PASS",
        ),
        (
            FACTORY,
            "pub fn f() -> u8 { base_crate::facts().profile.label() }\n",
            # `.label()` resolves to the inherent impl of `Profile`: a door (AD-2260
            # rule 1, AD-2190), FAIL.
            "PASS",
            "FAIL",
        ),
        (
            BASE,
            ERASED_SOURCE,
            "PASS",
            "PASS",
        ),
        (RENAMED, "pub fn f(_: base_crate::Lang) {}\n", "FAIL", "FAIL"),
        (BASE, "use base_crate::*;\npub fn f() { let _ = Profile::Rust; }\n", "FAIL", "FAIL"),
        # rustc resolves the glob: `Profile` is written and bound (a door), so FAIL.
        (BASE, "use base_crate::*;\npub fn f(_: Profile) {}\n", "FAIL", "FAIL"),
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
            # `b.label()` is a door to the impl of `Profile`; the operator on a
            # reference is a core blanket impl.
            "PASS",
            "FAIL",
        ),
        (
            FACTORY.replace("mod vocab;", "pub mod vocab;"),
            "pub fn f() { base_crate::vocab::allowed(); let a = base_crate::profile(); "
            "let b = if true { a } else { a }; let _ = b.label(); }\n",
            # `b.label()` is a method call on a value: its resolved owner is the impl
            # of `Profile` (AD-2190).
            "PASS",
            "FAIL",
        ),
        (
            FACTORY,
            "pub fn f() -> bool { matches!(base_crate::profile(), base_crate::Profile::Rust) "
            "&& base_crate::profile() != base_crate::profile() }\n",
            "FAIL",
            "FAIL",
        ),
        # rustc expands the item macro: `Lang` is proved to be `Profile` (a written door):
        # FAIL, not UNKNOWN.
        (OPAQUE + RENAMED, "pub fn f(_: base_crate::Lang) {}\n", "FAIL", "FAIL"),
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
    release_core: Path, tmp_path: Path, base: str, app: str, status: str, plain: str
) -> None:
    files = {
        "crates/base/src/lib.rs": base,
        "crates/base/src/vocab.rs": PROFILE_METHODS,
        "crates/app/src/lib.rs": app,
    }
    parts = (component("base", "base_crate"), component("app", "app", ("base",)))
    named = {**RULE, "id": "SOURCE-NAMES", "source_symbol_only": True}
    repository(tmp_path, release_core, files, parts, (RULE, named))
    commit_tree(tmp_path)
    _rustc_accepts(tmp_path)
    result = validate(tmp_path)
    found = statuses(result)
    assert found["NO-PROFILE"] == plain, result["frame"].get("explained")
    assert found["SOURCE-NAMES"] == status, result["frame"].get("explained")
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
    commit_tree(tmp_path)
    _rustc_accepts(tmp_path)
    result = validate(tmp_path)
    assert statuses(result)["NO-PROFILE"] == status, (name, result["frame"].get("details"))
    if name in {"unproven route beside a rename", "type alias of base"}:
        frame = result["frame"]
        [row] = frame["details"]["NO-PROFILE"]
        # The door is the item that the last segment binds: the re-export `Lang` (the root of
        # `base`), and `Alias::Dart` through the alias (`Profile`, defined in `vocab`).
        door = "native.base_crate.vocab" if name == "type alias of base" else "native.base_crate"
        assert (row["source"], row["target"], row["evidence_origin"]) == (
            "native.app",
            door,
            "observed",
        )
        assert {frame["locations"][site]["path"] for site in row["evidence"]} == {
            "crates/app/src/lib.rs"
        }
        assert {frame["locations"][site]["line"] for site in row["evidence"]} == {2}


# The PASS plants of this file rest on the compiler facts: no PASS without them, a macro that writes
# the route is read, and an indirect call holds the rule (the counter-controls of AD-2260 rules 3,
# 12).
NO_DOOR = {
    "no use of the item": (BASE, "pub fn f() {\n    base_crate::make();\n}\n", VOCAB),
    "item macro that expands to nothing": (
        OPAQUE + BASE,
        "pub fn f() {\n    base_crate::make();\n}\n",
        VOCAB,
    ),
    "operator on references": (
        FACTORY,
        "pub fn f() -> bool { base_crate::profile() != base_crate::profile() }\n",
        PROFILE_METHODS,
    ),
    "route through an empty item macro": (
        OPAQUE + BASE + "pub use vocab::Safe;\n",
        "use base_crate::Safe;\npub fn f() { let _ = Safe::make(); }\n",
        PROFILE_METHODS,
    ),
}


def _decide(core_binary: Path, tmp_path: Path, base: str, app: str, vocab: str, **options: bool):
    files = {
        "crates/base/src/lib.rs": base,
        "crates/base/src/vocab.rs": vocab,
        "crates/app/src/lib.rs": app,
    }
    parts = (component("base", "base_crate"), component("app", "app", ("base",)))
    repository(tmp_path, core_binary, files, parts, (RULE,))
    result = validate(tmp_path, **options)
    return statuses(result)["NO-PROFILE"], result["frame"]


@pytest.mark.parametrize("name", sorted(NO_DOOR))
def test_a_pass_without_a_door_rests_on_the_compiler_facts(
    core_binary: Path, tmp_path: Path, name: str
) -> None:
    base, app, vocab = NO_DOOR[name]
    status, frame = _decide(core_binary, tmp_path / "with", base, app, vocab)
    assert status == "PASS", frame["details"]
    assert frame["rust_indirect_calls"]["complete"] is True
    assert frame["window_inventory"]["WINDOWS-ACCEPTED"] == {"count": 0, "complete": True}
    # Mutation: without the permission to build, the compiler facts are absent: UNKNOWN, never PASS.
    status, _ = _decide(core_binary, tmp_path / "without", base, app, vocab, allow_build=False)
    assert status == "UNKNOWN", name


def test_a_macro_that_writes_the_route_is_read_by_the_compiler(
    core_binary: Path, tmp_path: Path
) -> None:
    base = (
        "mod vocab;\nmacro_rules! route { () => { pub use vocab::Profile as Lang; } }\n"
        "route!();\npub fn make() {}\n"
    )
    status, frame = _decide(
        core_binary, tmp_path, base, "pub fn f(_: base_crate::Lang) {}\n", VOCAB
    )
    assert status == "FAIL"
    assert [(r["source"], r["target"]) for r in frame["details"]["NO-PROFILE"]] == [
        ("native.app", "native.base_crate")
    ]


def test_an_indirect_call_beside_no_door_holds_the_rule(core_binary: Path, tmp_path: Path) -> None:
    app = "pub fn f(callback: &dyn Fn()) { callback(); }\n"
    status, frame = _decide(core_binary, tmp_path, BASE, app, VOCAB)
    assert status == "UNKNOWN"
    assert len(frame["windows"]["WINDOWS-ACCEPTED"]) == 1
    verification = frame["verification"]
    [window] = [row for row in verification["windows"] if row["rule"] == "WINDOWS-ACCEPTED"]
    [finding] = [row for row in verification["findings"] if row["rule"] == "WINDOWS-ACCEPTED"]
    assert window["locations"] and window["locations"][0]["line"] == 1
    assert finding["locations"] == window["locations"]
