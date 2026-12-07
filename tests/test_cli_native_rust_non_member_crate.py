# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-1047, #1989: a crate under the scan root that is no workspace member is foreign code.

`crates/vendor/erdep` is excluded from the workspace and is a path dependency of `app`.
The test runs `cargo run` as the oracle: the foreign function runs, and the scan must read no
module of it.
"""

from __future__ import annotations

import os
import shutil
import subprocess
from pathlib import Path
from typing import Any

import pytest
from rust_repository import component, repository, rule, validate

pytestmark = pytest.mark.skipif(
    shutil.which("cargo") is None or shutil.which("git") is None,
    reason="the scan needs cargo and git",
)

WORKSPACE = '[workspace]\nmembers = ["base", "app"]\nexclude = ["vendor/erdep"]\n'
APP = (
    '[package]\nname = "app"\nversion = "0.0.0"\nedition = "2021"\n'
    '[dependencies]\nerdep = { path = "../vendor/erdep", package = "%s" }\n'
)
# Another version: Cargo refuses two path packages with one name and one version in a lock file.
FOREIGN = '[package]\nname = "%s"\nversion = "0.0.1"\nedition = "2021"\n'
APP_SOURCE = "pub fn run() { erdep::erase_any(1u8); }\n"
APP_MAIN = "fn main() { app::run(); }\n"
FOREIGN_SOURCE = (
    "pub fn erase_any<T: std::any::Any>(t: T) -> Box<dyn std::any::Any> {\n"
    '    println!("foreign code ran");\n    Box::new(t)\n}\n'
)


PARTS = (component("base", "base_crate"), component("app", "app"))


def _layout(name: str) -> dict[str, str]:
    return {
        "crates/Cargo.toml": WORKSPACE,
        "crates/app/Cargo.toml": APP % name,
        "crates/app/src/lib.rs": APP_SOURCE,
        "crates/app/src/main.rs": APP_MAIN,
        "crates/vendor/erdep/Cargo.toml": FOREIGN % name,
        "crates/vendor/erdep/src/lib.rs": FOREIGN_SOURCE,
    }


def _counter(root: Path) -> str:
    """What `cargo run` prints: the proof that the non-member crate runs."""
    done = subprocess.run(
        ["cargo", "run", "--offline", "-q", "--manifest-path", str(root / "crates/app/Cargo.toml")],
        capture_output=True,
        text=True,
        check=False,
        env={"PATH": os.environ["PATH"], "CARGO_TARGET_DIR": str(root.parent / "target")},
    )
    assert done.returncode == 0, done.stderr
    return str(done.stdout)


def _reasons(result: dict[str, Any]) -> list[str]:
    return [gap["reason"] for gap in result["frame"]["collection_gaps"]]


def test_a_non_member_manifest_inside_a_member_keeps_the_targets_of_the_member(
    tmp_path: Path, release_core: Path
) -> None:
    layout = {
        "crates/Cargo.toml": '[workspace]\nmembers = ["base", "app"]\nexclude = ["app/src"]\n',
        "crates/app/Cargo.toml": '[package]\nname = "app"\nversion = "0.0.0"\nedition = "2021"\n',
        "crates/app/src/lib.rs": "pub fn run() {}\n",
        "crates/app/src/Cargo.toml": (
            '[package]\nname = "other"\nversion = "0.0.1"\nedition = "2021"\n'
            '[lib]\npath = "foreign.rs"\n'
        ),
        "crates/app/src/foreign.rs": "pub fn f() {}\n",
    }
    root = repository(tmp_path / "repo", release_core, files=layout, components=PARTS)
    result = validate(root)
    assert result["outcome"] == "verdict", result["gaps"]
    # The member keeps its library, and the foreign file is named as unclaimed.
    assert not any("package_unscanned" in gap["kind"] for gap in result["gaps"]), result["gaps"]
    assert any(r.startswith("Source file is in no module tree") for r in _reasons(result))


def _forbid(indirect: bool) -> tuple[dict[str, Any], ...]:
    forbid = rule(
        "FORBID",
        "forbidden_dependency",
        source="native.app",
        target="native.base_crate",
        indirect=indirect,
        include_type_checking=True,
    )
    return (forbid,)


def _recommit(root: Path) -> None:
    """The contract needs the schema of the `indirect` key."""
    contract = root / "architecture-contract.json"
    # The fixture default is 3.22.0 (the bridge of `rust_repository`); the old test fixtures
    # start at 2.1.0.
    text = contract.read_text().replace('"2.1.0"', '"3.21.0"').replace('"3.22.0"', '"3.21.0"')
    contract.write_text(text)
    # The resolve graph needs a lock file: `cargo metadata --locked` writes none into the repo.
    lock = [
        "cargo",
        "generate-lockfile",
        "--offline",
        "--manifest-path",
        str(root / "crates/Cargo.toml"),
    ]
    subprocess.run(lock, check=False, capture_output=True)
    subprocess.run(["git", "-C", str(root), "add", "-A"], check=True)
    identity = ["-c", "user.name=t", "-c", "user.email=t@t"]
    subprocess.run(["git", "-C", str(root), *identity, "commit", "-qam", "3.21"], check=True)


def _run_marker(root: Path, manifest: str) -> str:
    done = subprocess.run(
        ["cargo", "run", "--offline", "-q", "--manifest-path", str(root / manifest)],
        capture_output=True,
        text=True,
        check=False,
        env={"PATH": os.environ["PATH"], "CARGO_TARGET_DIR": str(root.parent / "target")},
    )
    assert done.returncode == 0, done.stderr
    return str(done.stdout)


MEMBER = '[package]\nname = "base-crate"\nversion = "0.0.0"\nedition = "2021"\n'
APP_SRC = "pub fn run() { base_crate::make(); x::f(); }\n"
MARKED_MAIN = 'fn main() { app::run(); println!("app ran"); }\n'
FOREIGN_X = '[package]\nname = "x"\nversion = "0.0.0"\nedition = "2021"\n'


def _app(extra: str) -> str:
    head = '[package]\nname = "app"\nversion = "0.0.0"\nedition = "2021"\n[dependencies]\n'
    return head + extra


def test_a_member_that_is_a_symlink_to_an_excluded_directory_stays_in_the_scan(
    tmp_path: Path, release_core: Path
) -> None:
    layout = {
        "crates/Cargo.toml": (
            '[workspace]\nmembers = ["base", "zapp"]\nexclude = ["app", "vendor/x"]\n'
        ),
        "crates/app/Cargo.toml": _app(
            'base-crate = { path = "../base" }\nx = { path = "../vendor/x" }\n'
        ),
        "crates/app/src/lib.rs": APP_SRC,
        "crates/app/src/main.rs": MARKED_MAIN,
        "crates/vendor/x/Cargo.toml": FOREIGN_X,
        "crates/vendor/x/src/lib.rs": "pub fn f() {}\n",
    }
    parts = (component("base", "base_crate"), component("app", "app"))
    root = repository(
        tmp_path / "repo", release_core, files=layout, components=parts, rules=_forbid(False)
    )
    (root / "crates/zapp").symlink_to("app")
    subprocess.run(["git", "-C", str(root), "add", "-A"], check=True)
    _recommit(root)
    assert _run_marker(root, "crates/zapp/Cargo.toml") == "app ran\n"
    result = validate(root)
    assert result["frame"]["rules"]["FORBID"][1] == "FAIL", result["frame"]["rules"]


def test_an_excluded_crate_does_not_hide_an_edge_that_passes_through_it(
    tmp_path: Path, release_core: Path
) -> None:
    layout = {
        "crates/Cargo.toml": '[workspace]\nmembers = ["app", "base"]\nexclude = ["vendor/x"]\n',
        "crates/app/Cargo.toml": _app('x = { path = "../vendor/x" }\n'),
        "crates/app/src/lib.rs": "pub fn run() { x::f(); }\n",
        "crates/app/src/main.rs": MARKED_MAIN,
        "crates/vendor/x/Cargo.toml": (
            FOREIGN_X + '[dependencies]\nbase-crate = { path = "../../base" }\n'
        ),
        "crates/vendor/x/src/lib.rs": "pub fn f() { base_crate::make(); }\n",
    }
    parts = (component("base", "base_crate"), component("app", "app"))
    root = repository(
        tmp_path / "repo", release_core, files=layout, components=parts, rules=_forbid(True)
    )
    _recommit(root)
    assert _run_marker(root, "crates/app/Cargo.toml") == "app ran\n"
    result = validate(root)
    # The chain app -> x -> base is not read: the rule must not PASS.
    assert result["frame"]["rules"]["FORBID"][1] != "PASS", result["frame"]["rules"]
    assert any("depends on x, a crate that is no workspace member" in r for r in _reasons(result))


def test_two_dependency_keys_that_differ_by_dash_do_not_hide_a_foreign_crate(
    tmp_path: Path, release_core: Path
) -> None:
    app = _app(
        'x-foo = { path = "../vendor/x", package = "x" }\n'
        '[build-dependencies]\nx_foo = { path = "../helper", package = "helper" }\n'
    )
    layout = {
        "crates/Cargo.toml": (
            '[workspace]\nmembers = ["app", "base", "helper"]\nexclude = ["vendor/x"]\n'
        ),
        "crates/helper/Cargo.toml": (
            '[package]\nname = "helper"\nversion = "0.0.0"\nedition = "2021"\n'
        ),
        "crates/helper/src/lib.rs": "pub fn h() {}\n",
        "crates/app/Cargo.toml": app,
        "crates/app/build.rs": "fn main() {}\n",
        "crates/app/src/lib.rs": "pub fn run() { x_foo::f(); }\n",
        "crates/app/src/main.rs": MARKED_MAIN,
        "crates/vendor/x/Cargo.toml": (
            FOREIGN_X + '[dependencies]\nbase-crate = { path = "../../base" }\n'
        ),
        "crates/vendor/x/src/lib.rs": "pub fn f() { base_crate::make(); }\n",
    }
    parts = (component("base", "base_crate"), component("app", "app"))
    root = repository(
        tmp_path / "repo", release_core, files=layout, components=parts, rules=_forbid(True)
    )
    _recommit(root)
    assert _run_marker(root, "crates/app/Cargo.toml") == "app ran\n"
    result = validate(root)
    assert result["frame"]["rules"]["FORBID"][1] != "PASS", result["frame"]["rules"]


def test_an_excluded_crate_with_an_unreadable_manifest_does_not_pass(
    tmp_path: Path, release_core: Path
) -> None:
    deep = "[" * 70 + "]" * 70
    layout = {
        "crates/Cargo.toml": '[workspace]\nmembers = ["app", "base"]\nexclude = ["vendor/x"]\n',
        "crates/app/Cargo.toml": _app('x = { path = "../vendor/x" }\n'),
        "crates/app/src/lib.rs": "pub fn run() { x::f(); }\n",
        "crates/app/src/main.rs": MARKED_MAIN,
        "crates/vendor/x/Cargo.toml": (
            FOREIGN_X
            + f"[package.metadata]\ndeep = {deep}\n"
            + '[dependencies]\nbase-crate = { path = "../../base" }\n'
        ),
        "crates/vendor/x/src/lib.rs": "pub fn f() { base_crate::make(); }\n",
    }
    parts = (component("base", "base_crate"), component("app", "app"))
    root = repository(
        tmp_path / "repo", release_core, files=layout, components=parts, rules=_forbid(True)
    )
    _recommit(root)
    assert _run_marker(root, "crates/app/Cargo.toml") == "app ran\n"
    result = validate(root)
    assert result["frame"]["rules"]["FORBID"][1] != "PASS", result["frame"]["rules"]
