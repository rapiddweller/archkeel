# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A source replacement can change the code that an outside derive writes (#1518).

A `[source.crates-io] replace-with` takes `serde_derive` from a directory whose derive expands to
`crate::b::secret()` in `a`. Nobody expands an outside derive, so the rule that forbids `a -> b`
passes: a known limit (AD-4107). The premise names no registry identity.
"""

from __future__ import annotations

import json
import os
import shutil
import subprocess
from pathlib import Path
from typing import Any

import pytest
from rust_repository import CRATE_RULES, component, repository, rule, validate

pytestmark = pytest.mark.skipif(shutil.which("cargo") is None, reason="rustc is the oracle")

FIXTURE = json.loads(Path(__file__).with_name("rust_registry_replacement.json").read_text())
# AD-608, #1779: each Rust run states that the code compiles.
BASE = "the Rust code compiles (rustc accepts it)"
TEST_SCOPE = "test-only code (`cfg(test)`) is not part of the checked scope"
COMPILES = f"{BASE}; {TEST_SCOPE}"
PLATFORM = "; the checked platform is the host target "


def _premise(document: dict[str, Any]) -> str:
    """The premise without the host platform clause, which names the machine that ran the scan."""
    text = document["frame"]["premise"]
    return text.split(PLATFORM)[0]


NO_A_TO_B, NO_C_TO_B = (
    rule(
        f"NO-{source.upper()}-TO-B",
        "forbidden_dependency",
        source=f"native.app.{source}",
        target="native.app.b",
        include_type_checking=True,
    )
    for source in ("a", "c")
)


def _write(root: Path, files: dict[str, str]) -> None:
    for name, text in files.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)


def _config(replacement: Path) -> str:
    return (
        '[source.crates-io]\nreplace-with = "outside"\n'
        f'[source.outside]\ndirectory = "{replacement}"\n'
    )


def _plant(tmp_path: Path, core: Path, extra: dict[str, str] | None = None) -> Path:
    files = {
        "crates/app/Cargo.toml": FIXTURE["manifest"],
        "crates/Cargo.lock": FIXTURE["lock"],
        "crates/app/src/lib.rs": "pub mod a; pub mod b; pub mod c;\n",
        "crates/app/src/a.rs": "use serde::Serialize;\n#[derive(Serialize)]\npub struct S;\n",
        "crates/app/src/b.rs": "pub const fn secret() {}\n",
        "crates/app/src/c.rs": "pub fn run() { crate::b::secret(); }\n",
        **(extra or {}),
    }
    parts = (component("base", "base_crate"), component("app", "app"))
    root = repository(
        tmp_path / "repo",
        core,
        files,
        components=parts,
        rules=(*CRATE_RULES, NO_A_TO_B, NO_C_TO_B),
    )
    _write(tmp_path / "replacement", FIXTURE["vendor"])
    return root


def _cargo_builds(root: Path, home: Path) -> None:
    home.mkdir(exist_ok=True)
    env = {**os.environ, "CARGO_HOME": str(home), "CARGO_TARGET_DIR": str(root.parent / "target")}
    manifest = root / "crates/Cargo.toml"
    command = [
        "cargo",
        "check",
        "--quiet",
        "--locked",
        "--offline",
        "--manifest-path",
        str(manifest),
    ]
    # Cargo reads the configuration of the directory where it runs and of each directory above.
    done = subprocess.run(
        command, capture_output=True, text=True, env=env, check=False, cwd=root / "crates"
    )
    assert done.returncode == 0, done.stderr


def _verdicts(document: dict[str, Any]) -> tuple[str, str]:
    """The rule on the module with the derive, and on the module that writes the path itself."""
    rules = document["frame"]["rules"]
    return rules["NO-A-TO-B"][1], rules["NO-C-TO-B"][1]


@pytest.mark.parametrize("inside", [True, False], ids=["repository", "cargo-home"])
def test_the_code_of_a_replaced_derive_holds_no_rule(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch, inside: bool
) -> None:
    config = _config(tmp_path / "replacement")
    root = _plant(tmp_path, release_core, {"crates/.cargo/config.toml": config} if inside else None)
    home = tmp_path / "home"
    if not inside:
        _write(home, {"config.toml": config})
        monkeypatch.setenv("CARGO_HOME", str(home))
    document = validate(root)
    _cargo_builds(root, home)
    assert _verdicts(document) == ("PASS", "FAIL"), document["frame"]["collection_gaps"]
    assert _premise(document) == COMPILES


def test_a_nested_paths_override_holds_no_rule(tmp_path: Path, release_core: Path) -> None:
    override = {
        "docs/cache/CACHEDIR.TAG": "Signature: 8a477f597d28d172789f06886806bc55\n",
        "docs/cache/nested/.cargo/config.toml": 'paths = ["local-input"]\n',
    }
    document = validate(_plant(tmp_path, release_core, override))
    assert _verdicts(document) == ("PASS", "FAIL"), document["frame"]["collection_gaps"]
    assert _premise(document) == COMPILES
