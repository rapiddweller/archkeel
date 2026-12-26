# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-564: a TypeScript and a Dart gap hold only the rules that read their effect.

Consumer: a user whose project has one gap that leaves the code of every module unknown. The rule
on the files (`ASSIGN`) still has its verdict; the rule that reads an import (`A-NO-B`) stays
UNKNOWN, and a violation that the scan sees stays FAIL beside the gap. A gap without an effect
holds every rule. Each tree has two components, `a` and `b`; `A-NO-B` forbids `a` to use `b`.
"""

from __future__ import annotations

import json
import os
from pathlib import Path
from typing import NamedTuple

import pytest
from contract_tree import node, write_tree
from corpus_support import commit_tree
from test_cli_native_python_imports import command, rows, verdict

TS_CONFIG = {
    "compilerOptions": {"target": "ES2022", "module": "esnext", "moduleResolution": "bundler"},
    "include": ["src"],
}
# A computed key that can name `constructor` can write any global, so no free standard name of
# any module is proven (`Math` below is such a name).
WRITES_ANY_GLOBAL = (
    "export const call = (o: any, k: string) => o[k]();\nexport const m = Math.min(1, 2);\n"
)


# An import that no file answers: the collector writes an unresolved import and a resolution gap.
UNRESOLVED = "import { q } from './missing';\nexport const x = q;\n"


class Language(NamedTuple):
    config: str
    files: dict[str, str]
    source: tuple[str, str]
    # The import of `b` from the file of `a`.
    uses_b: str


TYPESCRIPT = Language(
    config=(
        'language = "typescript"\nroots = ["src"]\nnamespace = "app"\ntsconfig = "tsconfig.json"\n'
    ),
    files={
        "tsconfig.json": json.dumps(TS_CONFIG),
        "package.json": '{"name": "app", "private": true, "type": "module"}\n',
        "src/b/y.ts": "export const y = 1;\n",
    },
    source=("src/a/x.ts", "export const x = 1;\n"),
    uses_b="import { y } from '../b/y';\nexport const z = y;\n",
)
DART = Language(
    config='language = "dart"\nroots = ["lib"]\nnamespace = "app"\n',
    files={
        "pubspec.yaml": "name: app\nenvironment:\n  sdk: ^3.5.0\n",
        "lib/src/b/y.dart": "const y = 1;\n",
    },
    source=("lib/src/a/x.dart", "const x = 1;\n"),
    uses_b="import '../b/y.dart';\nconst z = y;\n",
)
# A workspace key makes `package:` URIs resolve in packages that the survey does not read.
WORKSPACE = "name: app\nworkspace:\n  - other\nenvironment:\n  sdk: ^3.5.0\n"


def project(
    root: Path, language: Language, more: dict[str, str], *, extra_rules: tuple[dict, ...] = ()
) -> Path:
    rule = {"rationale": "r", "provenance": ["README.md"], "decided_by": "architect"}
    rules = [
        {**rule, "id": "ASSIGN", "kind": "complete_assignment", "source": "app"},
        {
            **rule,
            "id": "A-NO-B",
            "kind": "forbidden_dependency",
            "source": "app.src.a",
            "target": "app.src.b",
            "include_type_checking": True,
        },
    ]
    rules.extend({**rule, **extra} for extra in extra_rules)
    files = {
        "archkeel.toml": f"[scan]\n{language.config}",
        "README.md": "# Fixture\n",
        language.source[0]: language.source[1],
        **language.files,
        **more,
    }
    for name, text in files.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
    # `a` owns the directory of the first language file (`.../src/a`); `b` owns its sibling.
    directory = Path(language.source[0]).parent
    write_tree(
        root,
        node("app", rules=rules),
        {str(directory): node("a"), str(directory.parent / "b"): node("b")},
    )
    commit_tree(root)
    return root


PLANTS = {
    "typescript clean": (TYPESCRIPT, {}, {"ASSIGN": "PASS", "A-NO-B": "PASS"}),
    # A resolution gap without an effect (an unresolved import) leaves the edges unknown, not the
    # files and their owners: `ASSIGN` reads only the files. A gap on a file, and a file that no
    # component owns, still hold or fail it.
    "typescript unresolved import gap": (
        TYPESCRIPT,
        {"src/a/x.ts": UNRESOLVED},
        {"ASSIGN": "PASS", "A-NO-B": "UNKNOWN"},
    ),
    # v6 owns every file by a directory: a file outside `a` and `b` belongs to the root node, so
    # `ASSIGN` has nothing to fail (the flat plants read FAIL). The gap still holds only `A-NO-B`.
    "typescript unresolved import gap and a file of the root component": (
        TYPESCRIPT,
        {"src/a/x.ts": UNRESOLVED, "src/c/z.ts": "export const z = 1;\n"},
        {"ASSIGN": "PASS", "A-NO-B": "UNKNOWN"},
    ),
    "typescript unresolved import gap and a generated file of the root component": (
        TYPESCRIPT,
        {"src/a/x.ts": UNRESOLVED, "src/c/gen.d.ts": "export declare const g: number;\n"},
        {"ASSIGN": "PASS", "A-NO-B": "UNKNOWN"},
    ),
    "typescript unresolved import gap and a generated file of a component": (
        TYPESCRIPT,
        {"src/a/x.ts": UNRESOLVED, "src/a/gen.d.ts": "export declare const g: number;\n"},
        {"ASSIGN": "PASS", "A-NO-B": "UNKNOWN"},
    ),
    "typescript unresolved import gap and a syntax error gap": (
        TYPESCRIPT,
        {"src/a/x.ts": UNRESOLVED, "src/a/bad.ts": "export const = ;\n"},
        {"ASSIGN": "UNKNOWN", "A-NO-B": "UNKNOWN"},
    ),
    "dart clean": (DART, {}, {"ASSIGN": "PASS", "A-NO-B": "PASS"}),
    "dart gap": (DART, {"pubspec.yaml": WORKSPACE}, {"ASSIGN": "PASS", "A-NO-B": "UNKNOWN"}),
    "dart seen violation beside the gap": (
        DART,
        {"pubspec.yaml": WORKSPACE, "lib/src/a/x.dart": DART.uses_b},
        {"ASSIGN": "PASS", "A-NO-B": "FAIL"},
    ),
    # A second package in a scan root can own its files, so the gap states no effect.
    "dart gap without an effect": (
        DART,
        {"lib/src/b/pubspec.yaml": "name: other\n"},
        {"ASSIGN": "UNKNOWN", "A-NO-B": "UNKNOWN"},
    ),
}


@pytest.mark.parametrize("name", sorted(PLANTS))
def test_a_gap_holds_the_rules_that_read_its_effect(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    language, more, expected = PLANTS[name]
    result = verdict(release_core, project(tmp_path, language, more))
    fixed = "UNKNOWN" if expected["ASSIGN"] == "UNKNOWN" else "PASS"
    assert rows(result) == {
        **expected,
        "FIXED-RUNTIME-LOAD": fixed,
        "WINDOWS-ACCEPTED": fixed,
    }, result["frame"].get("explained")
    gaps = result["frame"]["collection_gaps"]
    assert bool(gaps) == ("gap" in name), gaps


@pytest.mark.skipif(os.name == "nt" or os.geteuid() == 0, reason="needs a file that cannot be read")
def test_an_unreadable_typescript_source_refuses_without_a_verdict(
    release_core: Path, tmp_path: Path
) -> None:
    root = project(tmp_path, TYPESCRIPT, {"src/a/x.ts": UNRESOLVED})
    (root / "src/a/x.ts").chmod(0)
    try:
        done = command(release_core, root, "--json", verb="validate")
    finally:
        (root / "src/a/x.ts").chmod(0o644)
    result = json.loads(done.stdout)
    assert done.returncode == 2 and result["status"] is None and "frame" not in result
    assert "Unreadable resolver input: src/a/x.ts" in result["refusal"]["message"]


@pytest.mark.skipif(os.name == "nt" or os.geteuid() == 0, reason="needs a file that cannot be read")
def test_typescript_reports_an_unreadable_gitignore(release_core: Path, tmp_path: Path) -> None:
    root = project(tmp_path, TYPESCRIPT, {"src/a/.gitignore": "!extra.ts\n"})
    # Git can skip the ignore file when it finds only tracked files in the directory.
    (root / "src/a/extra.ts").write_text("export const extra = 1;\n")
    assert rows(verdict(release_core, root))["A-NO-B"] == "PASS"
    ignore = root / "src/a/.gitignore"
    ignore.chmod(0)
    try:
        found = verdict(release_core, root)
    finally:
        ignore.chmod(0o644)
    assert rows(found)["A-NO-B"] == "UNKNOWN"
    assert any("src/a/.gitignore" in gap["reason"] for gap in found["frame"]["collection_gaps"])


@pytest.mark.parametrize(
    ("code", "external"),
    [
        ("export const size = window.innerWidth;", "PASS"),
        ("window.addEventListener('focus', () => {});", "PASS"),
        ("export const host = window;", "UNKNOWN"),
        ("declare const key: string; window[key];", "UNKNOWN"),
        ("window.require('pkg');", "UNKNOWN"),
        ("window['require']('pkg');", "UNKNOWN"),
        ("window.loader.require('pkg');", "UNKNOWN"),
        ("(window.loader).load('pkg');", "UNKNOWN"),
        ("window.loader!.load('pkg');", "UNKNOWN"),
        ("(window.loader as any).load('pkg');", "UNKNOWN"),
        ("(window.module).require('pkg');", "UNKNOWN"),
        ("window.module!.require('pkg');", "UNKNOWN"),
        ("window.innerHeight; import('missing');", "UNKNOWN"),
        ("import 'pkg'; window.innerHeight;", "FAIL"),
    ],
)
def test_global_reads_keep_component_uncertainty_separate_from_package_imports(
    release_core: Path, tmp_path: Path, code: str, external: str
) -> None:
    root = project(
        tmp_path,
        TYPESCRIPT,
        {
            "src/a/x.ts": code + "\nexport {};\n",
            "src/b/y.ts": "import 'pkg';\n",
            "node_modules/pkg/package.json": '{"name":"pkg","main":"index.js"}',
            "node_modules/pkg/index.js": "export {};\n",
        },
        extra_rules=(
            {
                "id": "PKG",
                "kind": "external_dependency_scope",
                "dependency": "pkg",
                "allowed_sources": ["app.src.b"],
            },
            {"id": "ALL-PACKAGES", "kind": "complete_external_scope", "source": "app"},
        ),
    )
    result = verdict(release_core, root)
    assert rows(result)["PKG"] == external
    assert rows(result)["ALL-PACKAGES"] == ("UNKNOWN" if external == "UNKNOWN" else "PASS")
    assert rows(result)["A-NO-B"] == "UNKNOWN"
    frame = result["frame"]
    gaps = frame["collection_gaps"]
    assert any(g["reason"] == "global access not decided" and g["evidence"] for g in gaps)


def test_missing_import_cites_its_own_site(release_core: Path, tmp_path: Path) -> None:
    root = project(tmp_path, TYPESCRIPT, {"src/a/x.ts": "window.innerHeight;\nimport 'missing';\n"})
    result = verdict(release_core, root)
    assert rows(result)["A-NO-B"] == "UNKNOWN"
    frame = result["frame"]
    [gap] = [g for g in frame["collection_gaps"] if g["reason"] == "Unresolved module: missing"]
    [site] = gap["evidence"]
    location = frame["locations"][site]
    assert (location["path"], location["line"]) == ("src/a/x.ts", 2)
    assert all("no gap names" not in h["reason"] for h in frame["rule_holds"]["A-NO-B"])


@pytest.mark.parametrize(
    ("code", "measured"),
    [
        ("export const size = window.innerWidth;", True),
        ("export function start() { window.addEventListener('focus', () => {}); }", True),
        ("export function size(window: Window) { return window.innerWidth; }", False),
        ("export const size = window.innerWidth; const {window} = host;", False),
        (r"export const size = window.innerWidth; const w\u0069ndow = host;", False),
        ("export const size = window[key];", False),
        ("export const size = window.require('pkg');", False),
        ("export const size = window.loader.value;", False),
        ("import A = Intl.DateTimeFormat; void window.innerWidth;", False),
        ("export function clear() { delete (window.name); }", False),
        ("export function clear() { delete (window.name as any); }", False),
    ],
)
def test_only_measured_browser_members_separate_written_dependencies(
    release_core: Path, tmp_path: Path, code: str, measured: bool
) -> None:
    root = project(
        tmp_path,
        TYPESCRIPT,
        {"src/a/x.ts": code + "\n"},
        extra_rules=(
            {"id": "CYCLES", "kind": "no_component_cycles"},
            {"id": "REQUIRES", "kind": "complete_requires"},
            {"id": "INTERFACE", "kind": "interface_boundary"},
        ),
    )
    frame = verdict(release_core, root)["frame"]
    assert frame["rules"]["A-NO-B"][1] == "UNKNOWN"
    for check in ("CYCLES", "REQUIRES", "INTERFACE"):
        assert frame["rules"][check][1] == ("PASS" if measured else "UNKNOWN"), (
            check,
            frame["rules"],
        )
    if measured:
        assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL"
        assert frame["window_inventory"]["WINDOWS-ACCEPTED"] == {"complete": True, "count": 1}
        [window] = frame["windows"]["WINDOWS-ACCEPTED"]
        assert window["window_kind"] == "typescript_runtime"
        assert window["runtime_site"]["path"] == "src/a/x.ts"
        assert "exact_operation" in window["runtime_site"]["witness"]
        for check in ("CYCLES", "REQUIRES", "INTERFACE"):
            assert frame["rule_windows"][check]["ids"] == [window["id"]]
        [site] = window["evidence"]
        assert frame["locations"][site]["line"] == 1


@pytest.mark.parametrize(
    "code",
    ["const size = window.innerWidth;", "function size() { return window.innerWidth; }"],
)
def test_a_script_declaration_is_one_measured_global_write_that_holds_its_browser_read(
    release_core: Path, tmp_path: Path, code: str
) -> None:
    root = project(
        tmp_path,
        TYPESCRIPT,
        {"src/a/x.ts": code + "\n"},
        extra_rules=({"id": "CYCLES", "kind": "no_component_cycles"},),
    )
    frame = verdict(release_core, root)["frame"]
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL"
    assert frame["window_inventory"]["WINDOWS-ACCEPTED"] == {"complete": True, "count": 1}
    [window] = frame["windows"]["WINDOWS-ACCEPTED"]
    assert window["runtime_site"]["path"] == "src/a/x.ts"
    assert "exact_operation" in window["runtime_site"]["witness"]
    assert frame["rules"]["CYCLES"][1] == "PASS"
