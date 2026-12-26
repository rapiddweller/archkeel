# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-670: `unused_public` names each public item that no other component uses.

Rust (rustc accepts each plant): `base` publishes items, `app` uses some of them. A function or a
constant with no user in `app` is FAIL. A use through a re-export, a use by the binary of the
package (AD-622) and an item listed in `external_users` are no violation. A type with no user and
an item of a module that `app` takes by a glob are undecided, so this run without a violation
is UNKNOWN. The Rust collector states each public item since AD-718 (#1450), so a run without an
undecided item can PASS (`test_cli_native_unused_public_constructs.py`).

Python (python3.12 runs each plant): its collector states every public symbol, so a run where
each public name has a user is PASS. Python is judged by name (owner decision): an unused function
and an unused class without a leading underscore are FAIL; a name with one is private.
"""

from __future__ import annotations

import json
import shutil
import subprocess
from pathlib import Path
from typing import Any

import pytest
from contract_projects import project
from contract_projects import rule as project_rule
from contract_tree import node, provides, write_tree
from core_support import run
from corpus_support import commit_tree
from discovery_support import discover
from rust_repository import APP as APP_MANIFEST
from rust_repository import component, repository, rule, statuses, validate
from rustc_dev_support import needs_rustc_dev
from test_cli_core_only_scan import command
from test_cli_native_rust_interface import _rustc_accepts

from archkeel.cli import core_only

BASE = """mod inner;
pub mod globbed;
pub use inner::reexported;
pub fn used() {}
pub fn unused_fn() {}
pub const UNUSED: u8 = 1;
pub struct UnusedType;
pub fn only_in_base() {}
pub(crate) fn hidden() {}
pub fn bin_only() {}
pub fn external() {}
pub fn twice() {
    only_in_base();
    hidden();
}
"""
INNER = "pub fn reexported() {}\n"
GLOBBED = "pub fn taken_by_glob() {}\n"
APP = """use base_crate::globbed::*;
pub fn run() {
    base_crate::used();
    base_crate::reexported();
    base_crate::twice();
    taken_by_glob();
}
"""
MAIN = "fn main() {\n    base_crate::bin_only();\n}\n"
USER = {
    "symbol": "native.base_crate:external",
    "consumer": "a plugin that loads the library",
    "rationale": "The plugin is not in the scan.",
}


def _rust(root: Path, binary: Path, files: dict[str, str], **fields: Any) -> dict[str, Any]:
    sources = {
        "crates/base/src/lib.rs": BASE,
        "crates/base/src/inner.rs": INNER,
        "crates/base/src/globbed.rs": GLOBBED,
        "crates/base/src/main.rs": MAIN,
        "crates/app/src/lib.rs": APP,
        **files,
    }
    unused = rule("UNUSED", "unused_public", source="native.base_crate", **fields)
    parts = (component("base", "base_crate"), component("app", "app", ("base",)))
    repository(root, binary, sources, parts, (unused,))
    _rustc_accepts(root)
    return validate(root)


def _targets(result: dict[str, Any]) -> list[str]:
    return sorted(row["target"] for row in result["frame"].get("details", {}).get("UNUSED", []))


pytestmark = pytest.mark.skipif(shutil.which("cargo") is None, reason="rustc is the oracle")


@needs_rustc_dev
def test_each_unused_function_and_constant_fails_and_each_proven_use_passes(
    core_binary: Path, tmp_path: Path
) -> None:
    result = _rust(tmp_path, core_binary, {}, external_users=[USER])
    assert statuses(result)["UNUSED"] == "FAIL"
    assert _targets(result) == [
        "native.base_crate:UNUSED",
        "native.base_crate:only_in_base",
        "native.base_crate:unused_fn",
    ]


@needs_rustc_dev
def test_item_kinds_limit_the_rule_and_an_unlisted_external_user_fails(
    core_binary: Path, tmp_path: Path
) -> None:
    result = _rust(tmp_path, core_binary, {}, item_kinds=["function"])
    assert _targets(result) == [
        "native.base_crate:external",
        "native.base_crate:only_in_base",
        "native.base_crate:unused_fn",
    ]


@needs_rustc_dev
def test_a_rust_run_without_a_violation_is_unknown_and_never_passes(
    core_binary: Path, tmp_path: Path
) -> None:
    files = {
        "crates/base/src/lib.rs": "pub mod globbed;\npub fn used() {}\npub struct UnusedType;\n",
        "crates/base/src/main.rs": "fn main() {}\n",
        "crates/app/src/lib.rs": "use base_crate::globbed::*;\n"
        "pub fn run() {\n    base_crate::used();\n    taken_by_glob();\n}\n",
    }
    result = _rust(tmp_path, core_binary, files)
    assert statuses(result)["UNUSED"] == "UNKNOWN"
    assert _targets(result) == []


@needs_rustc_dev
def test_a_malformed_external_user_refuses_the_contract(core_binary: Path, tmp_path: Path) -> None:
    bad = {**USER, "symbol": "native.base_crate.external"}
    result = _rust(tmp_path, core_binary, {}, external_users=[bad])
    assert "module:Name" in json.dumps(result), result


@needs_rustc_dev
def test_a_build_script_counts_but_a_test_target_does_not(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    cache = tmp_path / "compiler-cache"
    monkeypatch.setenv("ARCHKEEL_FACTS_CACHE", str(cache))
    base = {
        **component("base", "base_crate"),
        "public": ["native.base_crate:build_only", "native.base_crate:test_only"],
    }
    app = component("app", "app", ("base",))
    unused = rule("UNUSED", "unused_public", source="native.base_crate")
    root = repository(
        tmp_path / "repo",
        release_core,
        {
            "crates/base/src/lib.rs": (
                "mod inner;\npub use inner::build_only;\npub fn test_only() {}\n"
            ),
            "crates/base/src/inner.rs": "pub fn build_only() {}\n",
            "crates/base/tests/consumer.rs": (
                "#[test] fn uses_item() { base_crate::test_only(); }\n"
            ),
            "crates/app/Cargo.toml": APP_MANIFEST
            + '[build-dependencies]\nbase-crate = { path = "../base" }\n',
            "crates/app/build.rs": "fn main() { base_crate::build_only(); }\n",
            "crates/app/src/lib.rs": "",
        },
        (base, app),
        (unused,),
    )
    subprocess.run(
        [
            "cargo",
            "check",
            "--all-targets",
            "--locked",
            "--offline",
            "--target-dir",
            str(tmp_path / "target"),
        ],
        cwd=root / "crates",
        check=True,
        capture_output=True,
    )
    result = validate(root)
    assert statuses(result)["UNUSED"] == "FAIL"
    assert _targets(result) == ["native.base_crate:test_only"]
    assert not list(cache.glob("work-v2/*/*/raw/consumer-*.jsonl"))
    [script] = cache.glob("work-v2/*/default/raw/build_script_build-*.jsonl")
    assert json.loads(script.read_text().splitlines()[0])["target_kind"] == "build_script"

    # AD-4099: only the code index requests the test target.
    monkeypatch.setenv("ARCHKEEL_ALLOW_BUILD", "1")
    discover(root, release_core, code_index=True)
    [receipt] = cache.glob("work-v2/*/default/raw/consumer-*-test.jsonl")
    build, table, *records = map(json.loads, receipt.read_text().splitlines())
    assert build["target_kind"] == "test"
    assert any(
        row["k"] == "door_site"
        and (site := row["site"])
        and site[0] == 0
        and site[3] is not None
        and table["v"][site[3]] == "test_only"
        for row in records
    )


PY_BASE = (
    "def used():\n    return 1\n\n\ndef unused():\n    return 2\n\n\n"
    "def _private():\n    return 3\n\n\nclass Shape:\n    pass\n\n\nclass _Hidden:\n    pass\n"
)
PY_APP_ALL = "from pkg.base import Shape, unused, used\n\nX = (used() + unused(), Shape)\n"
PY_APP_ONE = "from pkg.base import used\n\nX = used()\n"


def _python(root: Path, binary: Path, app: str, users: tuple[str, ...] = ()) -> dict[str, Any]:
    files = {
        "pkg/__init__.py": "",
        "pkg/base/__init__.py": PY_BASE,
        "pkg/app/__init__.py": app,
        "docs/target.md": "# Target\n",
        "archkeel.toml": '[scan]\nlanguage = "python"\nroots = ["pkg"]\nnamespace = "pkg"\n'
        'python = "3.12"\n',
    }
    for name, text in files.items():
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        (root / name).write_text(text)
    unused = rule("UNUSED", "unused_public", source="pkg.base")
    unused["provenance"] = ["docs/target.md"]
    if users:
        unused["external_users"] = [{**USER, "symbol": symbol} for symbol in users]
    public = {name: f"pkg.base:{name}" for name in ("used", "unused", "Shape")}
    write_tree(
        root,
        node("pkg", rules=[unused]),
        {"pkg/base": node("base", provides=provides(public)), "pkg/app": node("app")},
    )
    commit_tree(root)
    truth = subprocess.run(
        ["python3.12", "-I", "-c", "import sys; sys.path.insert(0, '.'); import pkg.app"],
        cwd=root,
        capture_output=True,
        text=True,
        check=False,
    )
    assert truth.returncode == 0, truth.stderr
    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(core_only, "locate_core", lambda: binary)
        return run("validate", "--root", str(root))[1]


@pytest.mark.skipif(shutil.which("python3.12") is None, reason="python3.12 is the oracle")
@pytest.mark.parametrize(
    ("app", "status", "targets"),
    [(PY_APP_ALL, "PASS", []), (PY_APP_ONE, "FAIL", ["pkg.base:Shape", "pkg.base:unused"])],
    ids=["each function has a user", "one function has no user"],
)
def test_python_states_every_public_symbol_so_a_run_can_pass(
    core_binary: Path, tmp_path: Path, app: str, status: str, targets: list[str]
) -> None:
    result = _python(tmp_path, core_binary, app)
    assert result["frame"]["rules"]["UNUSED"][1] == status, result["frame"].get("explained")
    assert _targets(result) == targets


@pytest.mark.skipif(shutil.which("python3.12") is None, reason="python3.12 is the oracle")
def test_stated_external_users_without_approval_do_not_make_a_pass(
    core_binary: Path, tmp_path: Path
) -> None:
    """A declared external user is not proof of an approved decision."""
    users = ("pkg.base:Shape", "pkg.base:unused", "pkg.base:used")
    result = _python(tmp_path, core_binary, PY_APP_ONE, users)
    frame = result["frame"]
    assert frame["rules"]["UNUSED"][1] == "UNKNOWN", frame.get("explained")
    assert "UNUSED" not in frame.get("premises", {})
    assert "external_user has no approved decision" in frame["explained"]["UNUSED"]


@pytest.mark.parametrize(
    "shape",
    [
        "class Shape:\n    pass\n",
        "class _Meta(type):\n    pass\n\n\nclass Shape(metaclass=_Meta):\n    pass\n",
        "import os\n\nif os.name:\n    class Shape:\n        pass\n",
        "class Shape:\n    pass\n\n\nclass Shape:\n    pass\n",
    ],
    ids=["plain", "metaclass", "if", "written twice"],
)
@pytest.mark.parametrize(("used", "status"), [(False, "FAIL"), (True, "PASS")])
def test_each_written_class_of_a_public_module_needs_a_user(
    release_core: Path, tmp_path: Path, shape: str, used: bool, status: str
) -> None:
    """#3207: the collector omitted a class with a metaclass, so its missing user was not seen."""
    names = "Shape, used" if used else "used"
    root = project(
        tmp_path,
        "python",
        {
            "src/app/__init__.py": "",
            "src/app/lib/__init__.py": shape + "\n\ndef used() -> int:\n    return 1\n",
            "src/app/client/__init__.py": f"from app.lib import {names}\n\nX = ({names},)\n",
        },
        rules=[project_rule("UNUSED", "unused_public", source="app.lib")],
        nodes={
            "src/app/lib": node("lib", modules=["app.lib"]),
            "src/app/client": node("client"),
        },
    )
    result = json.loads(command(release_core, root, "--no-init", "--json").stdout)
    assert result["frame"]["rules"]["UNUSED"][1] == status, result
    assert set(_targets(result)) == (set() if used else {"app.lib:Shape"})
