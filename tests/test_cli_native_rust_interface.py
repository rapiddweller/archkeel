# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-604: the core decides `interface_boundary` for Rust from the item and route of each import.

Each plant is a small Cargo workspace that rustc accepts (`cargo check`), so a FAIL is a use of a
name that the contract does not publish, not code that cannot build. A use of a public name passes,
also through a re-export or a binding of its module. A use of another name fails. A form whose name
the scan does not know (a glob), a name that a macro may publish further, and a method call whose
receiver the scan does not know are UNKNOWN, never PASS.
"""

from __future__ import annotations

import json
import os
import shutil
import subprocess
from hashlib import sha256
from pathlib import Path
from typing import Any

import pytest
from corpus_support import commit_tree
from rust_repository import (
    claims,
    report,
    repository,
    rule,
    statuses,
    validate,
)

pytestmark = pytest.mark.skipif(shutil.which("cargo") is None, reason="rustc is the oracle")

BASE = {
    "crates/base/src/lib.rs": (
        "pub mod shapes;\npub mod relay;\npub mod gated;\nmod inner;\nmod extra;\npub mod made;\n"
        "pub use inner::Thing;\n"
        "pub fn make() {}\npub fn secret() {}\npub struct Tool;\n"
    ),
    "crates/base/src/inner.rs": "pub struct Thing;\n",
    "crates/base/src/shapes.rs": "pub struct Circle;\npub struct Square;\n",
    # AD-614: one name, two definitions under `cfg`: each is a definition of `gated`.
    "crates/base/src/gated.rs": (
        "#[cfg(test)]\npub fn skip() -> bool {\n    true\n}\n"
        "#[cfg(not(test))]\npub fn skip() -> bool {\n    false\n}\n"
    ),
    # AD-608: a macro whose expansion writes `pub use` may publish its name further.
    "crates/base/src/relay.rs": (
        "macro_rules! pass {\n    () => {\n        pub use std::string::String as Text;\n"
        "    };\n}\n"
        "pass!();\n"
    ),
    "crates/base/src/made.rs": (
        "macro_rules! def {\n    ($n:ident) => {\n        pub struct $n;\n    };\n}\ndef!(Gen);\n"
    ),
    "crates/base/src/extra.rs": (
        "impl crate::Tool {\n    pub fn build() -> Self {\n        crate::Tool\n    }\n}\n"
    ),
}
PUBLIC = ["native.base_crate:make", "native.base_crate:Thing", "native.base_crate.shapes:Circle"]
VIOLATION = "BOUNDARY: native.app -> {}: missing provider publication"
# (name, source of the app crate, more public entries, status of the rule, the claim of the rule)
PLANTS = [
    ("public", "use base_crate::make;\npub fn run() { make(); }\n", [], "PASS", None),
    (
        "private",
        "use base_crate::secret;\npub fn run() { secret(); }\n",
        [],
        "FAIL",
        VIOLATION.format("native.base_crate:secret"),
    ),
    ("reexport", "use base_crate::Thing;\npub fn run() -> Thing { Thing }\n", [], "PASS", None),
    (
        "deep path",
        "pub fn run() -> base_crate::shapes::Square { base_crate::shapes::Square }\n",
        [],
        "FAIL",
        VIOLATION.format("native.base_crate.shapes:Square"),
    ),
    (
        "module binding",
        "use base_crate::shapes;\npub fn run() -> shapes::Circle { shapes::Circle }\n",
        [],
        "PASS",
        None,
    ),
    (
        "use through a module binding",
        "use base_crate::shapes;\npub fn run() -> shapes::Square { shapes::Square }\n",
        [],
        "FAIL",
        VIOLATION.format("native.base_crate.shapes:Square"),
    ),
    (
        "crate alias",
        "use base_crate as b;\npub fn run() { b::secret(); }\n",
        [],
        "FAIL",
        VIOLATION.format("native.base_crate:secret"),
    ),
    (
        "glob",
        "use base_crate::*;\npub fn run() { make(); }\n",
        [],
        "UNKNOWN",
        "BOUNDARY: incomplete scope: interface_boundary: unread import binding",
    ),
    (
        "item that a macro defines",
        "use base_crate::made::Gen;\npub fn run() -> Gen { Gen }\n",
        [],
        "FAIL",
        VIOLATION.format("native.base_crate.made:Gen"),
    ),
    (
        "name with two definitions under cfg",
        "pub fn run() -> bool { base_crate::gated::skip() }\n",
        [],
        "FAIL",
        VIOLATION.format("native.base_crate.gated:skip"),
    ),
    (
        "listed name with two definitions under cfg",
        "pub fn run() -> bool { base_crate::gated::skip() }\n",
        ["native.base_crate.gated:skip"],
        "PASS",
        None,
    ),
    (
        "item that a macro may publish further",
        "pub fn run() -> base_crate::relay::Text { base_crate::relay::Text::new() }\n",
        [],
        "UNKNOWN",
        "BOUNDARY: incomplete scope: interface_boundary: unproven publication route",
    ),
    (
        "macro item at a public hop",
        "use base_crate::made::Gen;\npub fn run() -> Gen { Gen }\n",
        ["native.base_crate.made:Gen"],
        "PASS",
        None,
    ),
    (
        "method of an unknown receiver",
        "pub fn run() -> base_crate::Tool { base_crate::Tool::build() }\n",
        ["native.base_crate:Tool", "native.base_crate.extra:Tool"],
        "UNKNOWN",
        "BOUNDARY: incomplete scope: 1 module pair with gaps that the contract does not allow: "
        "native.app -> native.base_crate.extra",
    ),
]


def _rustc_accepts(root: Path) -> None:
    manifest = root / "crates/Cargo.toml"
    env = {**os.environ, "CARGO_TARGET_DIR": str(root / "target")}
    done = subprocess.run(
        ["cargo", "check", "--quiet", "--offline", "--manifest-path", str(manifest)],
        capture_output=True,
        text=True,
        env=env,
    )
    assert done.returncode == 0, done.stderr


def _run(root: Path, binary: Path, files: dict[str, str], parts: tuple[dict[str, Any], ...]) -> Any:
    rules = (
        rule("BOUNDARY", "interface_boundary"),
        rule("ASSIGNED", "complete_assignment", source="native"),
    )
    repository(root, binary, files, parts, rules)
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["schema_version"] = "3.14.0"
    path.write_text(json.dumps(contract, indent=2))
    commit_tree(root)
    _rustc_accepts(root)
    result = validate(root)
    found = [c for c in claims(result) if c.startswith("BOUNDARY")]
    return statuses(result)["BOUNDARY"], found


ROOT_PUBLIC = ["native.base_crate:Circle", "native.base_crate:Thing", "native.base_crate:make"]
# AD-608: the root of `base` publishes `Circle`; its one public path is the root.
ROOT_PLANTS = [
    ("root path", "use base_crate::Circle;\npub fn run() -> Circle { Circle }\n", "PASS"),
    (
        "deeper path of a root name",
        "use base_crate::shapes::Circle;\npub fn run() -> Circle { Circle }\n",
        "FAIL",
    ),
    (
        "path through a module binding",
        "use base_crate::shapes;\npub fn run() -> shapes::Circle { shapes::Circle }\n",
        "FAIL",
    ),
]


PUBLISHED = (
    "BOUNDARY: native.base_crate -> native.base_crate:Square: "
    "publication outside the public interface"
)
# AD-608: a `pub use` at the root of a library crate publishes its name to other crates.
PUBLICATIONS = [
    ("unlisted publication", "pub use shapes::Square;\n", [], "FAIL"),
    ("listed publication", "pub use shapes::Square;\n", ["native.base_crate:Square"], "PASS"),
    ("restricted re-export", "pub(crate) use shapes::Square;\n", [], "PASS"),
    ("published glob", "pub use shapes::*;\n", [], "UNKNOWN"),
]


# AD-604: the Rust collector names the item and the route of each import, so the core decides the
# rule. `make` is a definition of the root of `base`; a glob names no known name.
INTERFACE_PLANTS = [
    ("the whole root is public", ["native.base_crate"], "use base_crate::make;\n", "PASS"),
    ("the name is public", ["native.base_crate:make"], "use base_crate::make;\n", "PASS"),
    ("another name is public", ["native.base_crate:other"], "use base_crate::make;\n", "FAIL"),
    ("a glob", ["native.base_crate:make"], "use base_crate::*;\n", "UNKNOWN"),
]


@pytest.mark.parametrize("separator", [" ", "\n    "], ids=["same-line", "separate-lines"])
def test_a_glob_keeps_both_trait_call_positions(
    release_core: Path, tmp_path: Path, separator: str
) -> None:
    child = "crates/app/src/child.rs"
    source = (
        "use super::*;\nuse crate::api::allowed;\n"
        f"pub fn run(value: u8) {{ allowed(); value.touch();{separator}value.touch(); }}\n"
    )
    repository(
        tmp_path,
        release_core,
        {
            "crates/app/src/lib.rs": "pub mod api;\nmod child;\nuse api::Touch;\n",
            "crates/app/src/api.rs": (
                "pub trait Touch { fn touch(&self) {} }\n"
                "impl Touch for u8 {}\npub fn allowed() {}\n"
            ),
            child: source,
        },
    )
    _rustc_accepts(tmp_path)
    locations = report(tmp_path)["frame"]["locations"]
    expected = {}
    for line, text in enumerate(source.splitlines(), 1):
        for column in range(len(text)):
            if text.startswith("touch()", column):
                identity = f"{child}\x1f{line}\x1f{line}\x1f{column}"
                evidence = f"EVD-{sha256(identity.encode()).hexdigest()[:16]}"
                expected[evidence] = {"path": child, "line": line}
    assert len(expected) == 2
    assert {evidence: locations.get(evidence) for evidence in expected} == expected
