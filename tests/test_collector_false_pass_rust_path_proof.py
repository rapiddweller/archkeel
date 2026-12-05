# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT

"""A path `T::m` is an edge only when no other item can have the name (#880, AD-544).

Each plant builds with rustc, and rustc does not call the member of the forbidden module.
"""

from __future__ import annotations

from pathlib import Path

from rust_repository import CRATE_RULES, claims, repository, rule, statuses, validate

A_TO_B = rule(
    "NO-A-TO-B",
    "forbidden_dependency",
    source="native.app.a",
    target="native.app.b",
    include_type_checking=True,
)
APP_TO_IMPL = rule(
    "NO-APP-TO-IMPL",
    "forbidden_dependency",
    source="native.app",
    target="native.base_crate.implementation",
    include_type_checking=True,
)
MEMBER = "impl crate::c::S { pub fn n(x: u8) -> u8 { x } }\n"
OTHER = "pub struct U;\nimpl U { pub fn n(x: u8) -> u8 { x } }\n"
HIDE = "macro_rules! hide {\n    () => {\n        use crate::d::U as S;\n    };\n}\n"
ITEMS = "macro_rules! items {\n    ($($t:tt)*) => {\n        $($t)*\n    };\n}\n"
KEEP = "use crate::c::S;\npub fn keep(_k: &S) {}\n"
GENERIC = "impl crate::c::G<{}> {{ pub fn n(x: u8) -> u8 {{ x }} }}\n"
DEFAULT = "#[derive(Default)]\npub struct S;\n"
USE_DEFAULT = "use crate::c::S;\npub fn f() -> u8 { let _v: S = S::default(); 0 }\n"


def test_a_relative_reexport_starts_at_its_module(tmp_path: Path, release_core: Path) -> None:
    one = "pub struct S;\nimpl S {\n    pub fn m(&self) -> u8 {\n        1\n    }\n}\n"
    sources = {
        "crates/base/src/lib.rs": (
            "pub mod model;\nmod hop;\nmod implementation;\npub use hop::S;\n"
        ),
        "crates/base/src/model.rs": "pub struct S;\n",
        "crates/base/src/hop.rs": "mod model;\npub use model::S;\n",
        "crates/base/src/hop/model.rs": one,
        "crates/base/src/implementation.rs": (
            "impl crate::model::S {\n    pub fn m(&self) -> u8 {\n        2\n    }\n}\n"
        ),
        "crates/app/src/lib.rs": "use base_crate::S;\npub fn run(s: &S) -> u8 {\n    s.m()\n}\n",
    }
    repository(tmp_path, release_core, sources, rules=(*CRATE_RULES, APP_TO_IMPL))
    result = validate(tmp_path)
    # The type is `hop::model::S`: no edge goes to the block of `crate::model::S`.
    assert statuses(result).get("NO-APP-TO-IMPL") != "FAIL", claims(result)
