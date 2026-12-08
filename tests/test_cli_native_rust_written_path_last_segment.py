# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-2260 rule 1: a written path is a door of the item that its last segment binds.

The crate `base` defines `enum Profile` and the alias `type Alias = Profile`. The rule forbids `app`
the symbol `Profile`. A path whose last segment binds an item inside the type (a variant, an
associated function or constant) is a door of the type, also when it is reached through an alias, a
re-export or a `use` rename. The bare name of the alias (a type position) is a door of the alias
item only. A function that returns the type (`make`) is a door of the function. Each case runs the
real core and has one verdict.
"""

from __future__ import annotations

import shutil
from pathlib import Path

import pytest
from rust_repository import CRATE_RULES, component, repository, rule, statuses, validate
from rustc_dev_support import use_worker_facts_cache
from test_cli_native_rust_selected_eq_edge import FACADE_SOURCES, B, _facade_parts

pytestmark = pytest.mark.skipif(shutil.which("cargo") is None, reason="rustc is the oracle")

VOCAB = (
    "#[derive(PartialEq)]\npub enum Profile {\n    Python,\n    Dart,\n}\n"
    "impl Profile {\n    pub const DEFAULT: Profile = Profile::Dart;\n"
    "    pub fn from_label(_label: &str) -> Profile { Profile::Python }\n}\n"
)
BASE = (
    "mod vocab;\npub use vocab::Profile;\npub type Alias = vocab::Profile;\n"
    "pub fn make() -> Profile { Profile::Python }\npub fn other() {}\n"
)
RULE = rule(
    "NO-PROFILE",
    "forbidden_dependency",
    source="native.app",
    target="native",
    target_symbol="Profile",
    include_type_checking=True,
)
# (name, source of app, verdict of the rule alone)
PLANTS = [
    (
        "variant through the alias",
        "pub fn f() {\n    let _x = base_crate::Alias::Dart;\n}\n",
        "FAIL",
    ),
    (
        "associated function through the alias",
        'pub fn f() {\n    let _x = base_crate::Alias::from_label("x");\n}\n',
        "FAIL",
    ),
    (
        "associated constant through the alias",
        "pub fn f() {\n    let _x = base_crate::Alias::DEFAULT;\n}\n",
        "FAIL",
    ),
    (
        "variant through the name",
        "pub fn f() {\n    let _x = base_crate::Profile::Dart;\n}\n",
        "FAIL",
    ),
    (
        "variant through a renamed alias",
        "use base_crate::Alias as A;\npub fn f() {\n    let _x = A::Dart;\n}\n",
        "FAIL",
    ),
    (
        "the alias name in a type position",
        "pub fn f(_x: Option<base_crate::Alias>) {}\n",
        "PASS",
    ),
    (
        "a function that returns the type",
        "pub fn f() {\n    let _x = base_crate::make();\n}\n",
        "PASS",
    ),
    ("no path into the type", "pub fn f() {\n    base_crate::other();\n}\n", "PASS"),
]


@pytest.mark.parametrize(
    ("source", "expected"), [p[1:] for p in PLANTS], ids=[p[0] for p in PLANTS]
)
def test_a_path_is_a_door_of_the_item_that_its_last_segment_binds(
    tmp_path: Path, release_core: Path, source: str, expected: str
) -> None:
    files = {
        "crates/base/src/lib.rs": BASE,
        "crates/base/src/vocab.rs": VOCAB,
        "crates/app/src/lib.rs": source,
    }
    parts = (component("base", "base_crate"), component("app", "app", ("base",)))
    root = repository(tmp_path, release_core, files, parts, (RULE,))
    result = validate(root)
    assert statuses(result)["NO-PROFILE"] == expected, result["frame"]["explained"]


# A unit struct value through its facade (found in the type-port family): the facade is the module
# of the written path. A full path names it; a single name (`Alias`, `Y`) has it in the `use` that
# binds the name (the driver records that route, AD-2260 rule 1). The port `b:Y` decides: PASS with
# it, FAIL without it. The old hold (`missing_compiler_binding`) for the single names is gone.
FORMS = {
    "full path": "pub fn same() -> bool { crate::b::Y == crate::b::Y }\n",
    "renamed use": "use crate::b::Y as Alias;\npub fn same() -> bool { Alias == Alias }\n",
    "plain use": "use crate::b::Y;\npub fn same() -> bool { Y == Y }\n",
}


@pytest.mark.parametrize("form", FORMS)
@pytest.mark.parametrize(("through", "expected"), [(["native.app.b:Y"], "PASS"), ([], "FAIL")])
def test_a_unit_struct_operand_written_through_its_facade_is_decided_by_the_port(
    tmp_path: Path,
    release_core: Path,
    monkeypatch: pytest.MonkeyPatch,
    through: list,
    expected: str,
    form: str,
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    files = {
        **FACADE_SOURCES,
        "crates/app/src/d.rs": B + '\nimpl Y { pub fn as_str(&self) -> &\'static str { "" } }\n',
        "crates/app/src/a.rs": FORMS[form],
    }
    parts = _facade_parts(("b",))
    parts[3]["public"] = ["native.app.b:Y"]
    parts[2]["requires"][0]["through"] = through or ["native.app.b:make"]
    root = repository(tmp_path / "repo", release_core, files, parts, CRATE_RULES[1:])
    frame = validate(root)["frame"]
    assert frame["rules"]["REQUIRES"][1] == expected, frame["explained"]
