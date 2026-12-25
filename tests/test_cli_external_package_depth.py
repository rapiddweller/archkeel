# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#3088, #3090: an import that ends above the banned name proves no absence of that name.

Consumer: `archkeel validate` through the release core. Rust and npm imports keep only the name of
an external package, so a ban on `std.process` read PASS in code that runs a process. A Python
import states the path in two parts, so a ban on `os.path` read PASS for `from os import path`. The
controls keep their verdict: a ban on the package itself, and a package that no source uses.
"""

from __future__ import annotations

import json
import shutil
from pathlib import Path
from typing import Any

import pytest
from contract_projects import project, rule
from core_support import run
from rust_repository import APP, repository, statuses, validate

from archkeel.cli import core_only

REASON = "an import ends at a module or package above the target"


def ban(source: str, target: str, **fields: Any) -> dict[str, Any]:
    return rule(
        f"{source}|{target}|{'|'.join(fields)}",
        "forbidden_dependency",
        source=source,
        target=target,
        target_kind="import_namespace",
        include_type_checking=True,
        **fields,
    )


def check(result: dict[str, Any], expected: list[tuple[dict[str, Any], str]]) -> None:
    found = statuses(result)
    reasons = result["frame"]["explained"]
    wrong = [
        f"{r['id']} ({r['kind']}): {found[r['id']]}, expected {status}: {reasons.get(r['id'])}"
        for r, status in expected
        if found[r["id"]] != status
    ]
    assert not wrong, "\n".join(wrong)
    unknown = [r["id"] for r, status in expected if status == "UNKNOWN"]
    assert all(REASON in reasons[name] for name in unknown), reasons


def crate(name: str) -> dict[str, str]:
    manifest = f'[package]\nname = "{name}"\nversion = "0.0.0"\nedition = "2021"\n[workspace]\n'
    return {
        f"outside/{name}/Cargo.toml": manifest,
        f"outside/{name}/src/lib.rs": "pub mod inner {\n    pub fn go() {}\n}\n",
    }


@pytest.mark.skipif(shutil.which("cargo") is None, reason="the compiler facts need cargo")
def test_a_rust_module_below_an_external_crate_is_unknown(
    release_core: Path, tmp_path: Path
) -> None:
    app = (
        "use std::process::Command;\n"
        "pub fn run(a: &mut u8, b: &mut u8) {\n"
        '    let _ = Command::new("true").status();\n'
        "    core::mem::swap(a, b);\n"
        "    leaf_long::inner::go();\n"
        "    ren::inner::go();\n"
        "    base_crate::make();\n"
        "}\n"
    )
    manifest = (
        APP + 'leaf-long = { path = "../../outside/leaf-long" }\n'
        'ren = { package = "outer", path = "../../outside/outer" }\n'
    )
    used, unused = "native.app", "native.base_crate"
    expected = [
        (ban(used, "std.process"), "UNKNOWN"),
        (ban(used, "std.process", target_match="exact"), "UNKNOWN"),
        (ban(used, "std.proces_typo"), "UNKNOWN"),
        (ban(used, "core.mem"), "UNKNOWN"),
        (ban(used, "leaf_long.inner"), "UNKNOWN"),
        # The evidence holds the name of the crate, not the name that the manifest gives it.
        (ban(used, "outer.inner"), "UNKNOWN"),
        (ban("native", "std.process"), "UNKNOWN"),
        (ban(used, "std"), "FAIL"),
        (ban(used, "leaf_long"), "FAIL"),
        (ban(used, "outer"), "FAIL"),
        (ban(used, "native.base_crate"), "FAIL"),
        # `leaf` is another package than `leaf_long`, and `tokio` is not used.
        (ban(used, "leaf.inner"), "PASS"),
        (ban(used, "tokio.process"), "PASS"),
        # `std` is used, but only outside the source of the rule or in an allowed source.
        (ban(unused, "std.process"), "PASS"),
        (ban("native", "std.process", allowed_sources=[used]), "PASS"),
    ]
    files = {
        "crates/app/Cargo.toml": manifest,
        "crates/app/src/lib.rs": app,
        **crate("leaf-long"),
        **crate("outer"),
    }
    root = repository(tmp_path, release_core, files, rules=tuple(r for r, _ in expected))
    check(validate(root), expected)


@pytest.mark.skipif(shutil.which("cargo") is None, reason="the compiler facts need cargo")
def test_a_module_below_the_alloc_crate_is_unknown(release_core: Path, tmp_path: Path) -> None:
    # Its own fixture: `extern crate alloc` gives a coverage gap, and the gap holds every PASS.
    app = "extern crate alloc;\npub fn run(_: &alloc::collections::BTreeMap<u8, u8>) {}\n"
    expected = [
        (ban("native.app", "alloc.collections"), "UNKNOWN"),
        (ban("native.app", "alloc"), "FAIL"),
    ]
    files = {"crates/app/src/lib.rs": app}
    root = repository(tmp_path, release_core, files, rules=tuple(r for r, _ in expected))
    check(validate(root), expected)


def test_a_file_below_an_npm_package_is_unknown(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    options = {"module": "nodenext", "moduleResolution": "nodenext", "strict": True, "types": []}
    files: dict[str, str | bytes] = {
        "tsconfig.json": json.dumps({"compilerOptions": options, "include": ["src"]}),
        "package.json": json.dumps(
            {
                "name": "fixture",
                "type": "module",
                "dependencies": {"@a/b": "1.0.0", "foobar": "1.0.0"},
            }
        ),
        "src/scoped.ts": 'import { x } from "@a/b/c";\nexport const y = x;\n',
        "src/plain.ts": 'import { x } from "foobar/c";\nexport const y = x;\n',
        "src/quiet.ts": "export const y = 1;\n",
    }
    for name in ("@a/b", "foobar"):
        exports = {
            path: {"types": f"./{file}.d.ts", "default": f"./{file}.js"}
            for path, file in ((".", "index"), ("./c", "c"))
        }
        manifest = {"name": name, "version": "1.0.0", "type": "module", "exports": exports}
        files[f"node_modules/{name}/package.json"] = json.dumps(manifest)
        for file in ("index", "c"):
            files[f"node_modules/{name}/{file}.d.ts"] = "export declare const x: number;\n"
            files[f"node_modules/{name}/{file}.js"] = "export const x = 1;\n"
    scoped, plain, quiet = (f"app.src.{name}_x2e_ts" for name in ("scoped", "plain", "quiet"))
    expected = [
        (ban(scoped, "@a/b/c"), "UNKNOWN"),
        (ban(scoped, "@a/b"), "FAIL"),
        (ban(scoped, "@a/bc"), "PASS"),
        (ban(plain, "foobar/c"), "UNKNOWN"),
        (ban(plain, "foobar/typo"), "UNKNOWN"),
        (ban(plain, "foobar"), "FAIL"),
        (ban(plain, "foo/c"), "PASS"),
        (ban(quiet, "foobar/c"), "PASS"),
    ]
    root = project(tmp_path, "typescript", files, rules=[r for r, _ in expected])
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    check(run("validate", "--root", str(root))[1], expected)


def test_dart_keeps_its_verdict_for_another_library_of_the_same_package(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    files: dict[str, str | bytes] = {
        "pubspec.yaml": "name: shop\nenvironment:\n  sdk: ^3.4.0\ndependencies:\n  path: ^1.9.0\n",
        "lib/a.dart": "import 'dart:io';\nimport 'package:path/path.dart';\n",
    }
    expected = [
        (ban("shop.a", "dart.io"), "FAIL"),
        (ban("shop.a", "dart.typo"), "PASS"),
        (ban("shop.a", "path.path"), "FAIL"),
        (ban("shop.a", "path.src"), "PASS"),
    ]
    root = project(tmp_path, "dart", files, rules=[r for r, _ in expected])
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    check(run("validate", "--root", str(root))[1], expected)


def test_a_python_import_names_its_target_in_two_parts(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    files: dict[str, str | bytes] = {
        "src/app/__init__.py": "",
        "src/app/whole.py": "import os\nJ = os.path.join\n",
        "src/app/named.py": "from os import path\nJ = path.join\n",
        "src/app/star.py": "from os import *\n",
        "src/app/other.py": "from os import getcwd\nJ = getcwd\n",
        "src/app/quiet.py": "J = 1\n",
    }
    expected = [
        (ban("app.whole", "os.path"), "UNKNOWN"),
        (ban("app.named", "os.path"), "FAIL"),
        (ban("app.star", "os.path"), "UNKNOWN"),
        (ban("app.other", "os.path"), "PASS"),
        (ban("app.quiet", "os.path"), "PASS"),
        (ban("app.whole", "os"), "FAIL"),
        (ban("app.whole", "tokoi"), "PASS"),
    ]
    root = project(tmp_path, "python", files, rules=[r for r, _ in expected])
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    check(run("validate", "--root", str(root))[1], expected)


def test_a_node_builtin_is_one_module_in_each_written_form(
    release_core: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    options = {"module": "nodenext", "moduleResolution": "nodenext", "strict": True, "types": []}
    files: dict[str, str | bytes] = {
        "tsconfig.json": json.dumps({"compilerOptions": options, "include": ["src"]}),
        "package.json": json.dumps({"name": "fixture", "type": "module"}),
        "src/prefix.ts": 'import "node:fs/promises";\nexport const y = 1;\n',
        "src/bare.ts": 'import "fs";\nexport const y = 1;\n',
        "src/tested.ts": 'import "node:test";\nexport const y = 1;\n',
    }
    prefix, bare, tested = (f"app.src.{name}_x2e_ts" for name in ("prefix", "bare", "tested"))
    expected = [
        (ban(prefix, "fs/promises"), "FAIL"),
        (ban(prefix, "node:fs/promises"), "FAIL"),
        (ban(prefix, "node:fs"), "FAIL"),
        (ban(prefix, "events"), "PASS"),
        (ban(bare, "node:fs"), "FAIL"),
        (ban(bare, "node:fs/promises"), "UNKNOWN"),
        (ban(tested, "node:test"), "FAIL"),
        (ban(tested, "test"), "PASS"),
    ]
    root = project(tmp_path, "typescript", files, rules=[r for r, _ in expected])
    monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
    check(run("validate", "--root", str(root))[1], expected)
