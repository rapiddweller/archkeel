# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""An approval binds one concrete operation, even when its target is unknown."""

import hashlib
import json
import subprocess
import sys
from pathlib import Path

import pytest
from corpus_support import commit_tree
from rust_repository import repository, validate
from rustc_dev_support import needs_rustc_dev, use_worker_facts_cache
from test_cli_native_dart_imports import BASE as DART_BASE
from test_cli_native_dart_imports import project as dart_project
from test_cli_native_python_imports import BASE as PYTHON_BASE
from test_cli_native_python_imports import project as python_project
from test_cli_native_python_imports import verdict
from test_collector_false_pass_sources import CONTRACT as TYPESCRIPT_CONTRACT
from test_collector_false_pass_ts_outside_script import _page_contract
from ts_validate import _validate

RULE = "WINDOWS-ACCEPTED"


def _approve(root: Path, kind: str, sites: list[dict]) -> None:
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    _add_pattern(contract, kind, sites)
    path.write_text(json.dumps(contract))
    commit_tree(root)


def _add_pattern(contract: dict, kind: str, sites: list[dict]) -> None:
    if contract["schema_version"] != "3.26.0":
        contract["schema_version"] = "3.25.0"
    patterns = []
    for index, site in enumerate(sites):
        pattern = {
            "id": "REVIEW-OPERATION" if index == 0 else f"REVIEW-OPERATION-{index}",
            "premise_id": "P-OPERATION" if index == 0 else f"P-OPERATION-{index}",
            "window_kind": kind,
            "site": {key: site[key] for key in ("path", "caller", "witness")},
            "decided_by": "architect",
            "authored_by": "agent",
            "approved_by": "Fixture reviewer",
            "rationale": "Accept the effect of this exact operation.",
        }
        encoded = json.dumps(pattern, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
        pattern["entry_digest"] = hashlib.sha256(encoded.encode()).hexdigest()
        patterns.append(pattern)
    contract.setdefault("declarations", {})["window_patterns"] = patterns


def _sites(frame: dict, path: str, kind: str) -> list[dict]:
    windows = frame["windows"][RULE]
    sites = [window for window in windows if window.get("runtime_site", {}).get("path") == path]
    assert sites and all(window["window_kind"] == kind for window in sites), windows
    witness = "python_writer" if kind == "python_writer" else "exact_operation"
    assert all(witness in window["runtime_site"]["witness"] for window in sites), windows
    return [window["runtime_site"] for window in sites]


def _edits(source: str, item: str, changed: str, comment: str):
    yield "blank", "\n" + source, "FAIL", 0
    yield "comment", comment + " Unrelated comment.\n" + source, "FAIL", 0
    yield "changed", source.replace(item, changed), "FAIL", 0
    yield "copy", source + "\n" + item.replace("run(", "copy("), "FAIL", 0
    yield "ambiguous", source + "\n" + item, "FAIL", 0


def _check(frame: dict, label: str, expected: str, approved: int) -> None:
    assert frame["rules"][RULE][1] == expected, (label, frame["rules"][RULE])
    windows = frame["windows"][RULE]
    assert sum("approval" in row for row in windows) == approved, label
    if label in {"blank", "comment"}:
        assert any(
            rejection["reason"] == "human_authorization_missing"
            for window in windows
            for rejection in window.get("rejected_approvals", [])
        ), label
    if label == "copy":

        def line(row: dict) -> int:
            evidence = next(iter(row["evidence"]), "")
            return row.get("line") or frame.get("locations", {}).get(evidence, {}).get("line", 0)

        assert "approval" not in max(windows, key=line)


@pytest.mark.parametrize(
    ("kind", "source", "changed"),
    [
        ("dynamic_import", "__import__(name)", "__builtins__.__import__(next_name)"),
        ("python_runtime", "eval(name, {})", "compile(next_name, '<test>', 'eval')"),
    ],
)
def test_python_requires_the_reviewed_expression(
    release_core: Path, tmp_path: Path, kind: str, source: str, changed: str
) -> None:
    path = "src/app/client.py"
    setup = "def run(name, next_name):\n    return "
    args = "'math', 'json'" if kind == "dynamic_import" else "'1', '2'"
    invoke = f"assert run({args}) is not None\n"
    original = setup + source + "\n"
    root = python_project(tmp_path, {**PYTHON_BASE, path: original}, contract_rules=[])
    subprocess.run([sys.executable, "-I", "-B", "-c", original + invoke], check=True)
    frame = verdict(release_core, root)["frame"]
    assert frame["rules"][RULE][1] == "FAIL"
    _approve(root, kind, _sites(frame, path, kind))
    changed = setup + changed + "\n"
    subprocess.run([sys.executable, "-I", "-B", "-c", changed + invoke], check=True)
    for label, code, expected, approved in _edits(original, original, changed, "#"):
        (root / path).write_text(code)
        commit_tree(root)
        _check(verdict(release_core, root)["frame"], label, expected, approved)
    (root / path).write_text("def broken(:\n")
    commit_tree(root)
    assert verdict(release_core, root)["frame"]["rules"][RULE][1] == "UNKNOWN"


@pytest.mark.parametrize(
    ("kind", "setup", "operation", "changed"),
    [
        (
            "python_import_system",
            "import sys",
            "sys.path.append('one')",
            "sys.path.extend(['two'])",
        ),
        (
            "python_writer",
            "from app import service",
            "service.VALUE = 'one'",
            "service.VALUE = 'two'",
        ),
    ],
)
def test_python_approval_survives_a_comment_but_reopens_after_an_operation_edit(
    release_core: Path, tmp_path: Path, kind: str, setup: str, operation: str, changed: str
) -> None:
    path = "src/app/client.py"
    item = f"def run():\n    {operation}\n"
    original = f"{setup}\n{item}"
    root = python_project(tmp_path, {**PYTHON_BASE, path: original}, contract_rules=[])
    before = verdict(release_core, root)["frame"]
    assert before["rules"][RULE][1] == "FAIL"
    _approve(root, kind, _sites(before, path, kind))

    for label, code, expected, approved in _edits(
        original, item, item.replace(operation, changed), "#"
    ):
        (root / path).write_text(code)
        commit_tree(root)
        _check(verdict(release_core, root)["frame"], label, expected, approved)


def test_python_reflective_write_binds_the_value(release_core: Path, tmp_path: Path) -> None:
    path = "src/app/client.py"
    code = "class Handler:\n    pass\nHandler.__call__ = lambda self: {}\n"
    root = python_project(tmp_path, {**PYTHON_BASE, path: code.format(1)}, contract_rules=[])
    frame = verdict(release_core, root)["frame"]
    assert frame["rules"][RULE][1] == "FAIL"
    _approve(root, "python_runtime", _sites(frame, path, "python_runtime"))
    (root / path).write_text("# Unrelated comment.\n\n" + code.format(1))
    commit_tree(root)
    assert verdict(release_core, root)["frame"]["rules"][RULE][1] == "FAIL"

    (root / path).write_text(code.format(2))
    commit_tree(root)
    assert verdict(release_core, root)["frame"]["rules"][RULE][1] == "FAIL"


def test_python_outside_writes_keep_individual_sites(release_core: Path, tmp_path: Path) -> None:
    path = "tools/patch.py"
    code = "import app.service as service\nservice.VALUE = 2; service.OTHER = {}\n"
    root = python_project(tmp_path, {**PYTHON_BASE, path: code.format(3)}, contract_rules=[])
    frame = verdict(release_core, root)["frame"]
    assert frame["rules"][RULE][1] == "FAIL"
    sites = _sites(frame, path, "python_runtime")
    assert len(sites) == 2
    _approve(root, "python_runtime", sites)
    assert verdict(release_core, root)["frame"]["rules"][RULE][1] == "FAIL"

    (root / path).write_text(code.format(4))
    commit_tree(root)
    changed = verdict(release_core, root)["frame"]
    assert changed["rules"][RULE][1] == "FAIL"
    assert sum("approval" in row for row in changed["windows"][RULE]) == 0


def test_python_outside_literal_load_binds_the_call(release_core: Path, tmp_path: Path) -> None:
    path = "tools/load.py"
    code = "__import__({!r})\n"
    root = python_project(
        tmp_path, {**PYTHON_BASE, path: code.format("app.service")}, contract_rules=[]
    )
    frame = verdict(release_core, root)["frame"]
    assert frame["rules"][RULE][1] == "FAIL"
    _approve(root, "dynamic_import", _sites(frame, path, "dynamic_import"))
    (root / path).write_text("# Unrelated comment.\n\n" + code.format("app.service"))
    commit_tree(root)
    assert verdict(release_core, root)["frame"]["rules"][RULE][1] == "FAIL"

    (root / path).write_text(code.format("app.client"))
    commit_tree(root)
    assert verdict(release_core, root)["frame"]["rules"][RULE][1] == "FAIL"


@pytest.mark.parametrize(
    ("kind", "source", "changed"),
    [
        ("dynamic_import", "return import(name);", "return require(name);"),
        ("typescript_runtime", 'globalThis.name = "one";', 'globalThis.name = "two";'),
    ],
)
def test_typescript_requires_the_reviewed_expression(
    release_core: Path, tmp_path: Path, kind: str, source: str, changed: str
) -> None:
    path = "src/a/a.cts"
    code = "export function run(name: string, next: string) {{ {} }}\n"
    frame = _validate(tmp_path / "open", release_core, {path: code.format(source)}, caller=path)[
        "frame"
    ]
    assert frame["rules"][RULE][1] == "FAIL"
    contract = {**TYPESCRIPT_CONTRACT}
    _add_pattern(contract, kind, _sites(frame, path, kind))
    original = code.format(source)
    for label, edited, expected, approved in _edits(original, original, code.format(changed), "//"):
        files = {"architecture-contract.json": json.dumps(contract), path: edited}
        observed = _validate(tmp_path / label, release_core, files, caller=path)["frame"]
        _check(observed, label, expected, approved)
    for label, sources, expected in [
        ("unparsed", {path: "export function bad( {\n"}, "UNKNOWN"),
        (
            "independent-gap",
            {path: code.format(source), "src/a/b.ts": "export function bad( {\n"},
            "FAIL",
        ),
    ]:
        files = {"architecture-contract.json": json.dumps(contract), **sources}
        result = _validate(tmp_path / label, release_core, files, caller=path)
        assert result["frame"]["rules"][RULE][1] == expected, result
        if label == "independent-gap":
            [window] = result["frame"]["windows"][RULE]
            assert window["rejected_approvals"][0]["reason"] == "human_authorization_missing"


def test_page_approval_binds_the_operation_in_its_item(release_core: Path, tmp_path: Path) -> None:
    path = "boot.js"
    source = 'export function run() { Reflect.set(globalThis, "counter", 7); }\n'
    changed = source.replace(
        'Reflect.set(globalThis, "counter", 7)',
        'Object.defineProperty(globalThis, "counter", {value: 7})',
    )
    contract = _page_contract(premise=True)
    files = {
        "architecture-contract.json": json.dumps(contract),
        "src/a/a.ts": "export const a = 1;\n",
        "src/index.html": '<script type="module" src="../boot.js"></script>',
    }
    before = _validate(tmp_path / "open", release_core, {**files, path: source})["frame"]
    assert before["rules"][RULE][1] == "FAIL"
    _add_pattern(
        contract, "typescript_outside_script", _sites(before, path, "typescript_outside_script")
    )
    files["architecture-contract.json"] = json.dumps(contract)
    for edit, code, expected, approved in _edits(source, source, changed, "//"):
        after = _validate(tmp_path / edit, release_core, {**files, path: code})["frame"]
        _check(after, edit, expected, approved)


@pytest.mark.parametrize(
    ("kind", "source", "changed"),
    [
        ("dart_isolate", "import 'dart:isolate' as p;", "import 'dart:isolate' as q;"),
        (
            "dart_isolate",
            "import 'dart:isolate' as p;\nimport 'dart:isolate' as q;\n"
            "void run(Uri a, Uri b) { p.Isolate.spawnUri(a, [], null); }\n",
            "void run(Uri a, Uri b) { q.Isolate.spawnUri(a, [], null); }\n",
        ),
        ("dart_mirror", "import 'dart:mirrors' as p;", "import 'dart:mirrors' as q;"),
        (
            "dart_mirror",
            "import 'dart:mirrors' as p;\nvoid run(Type a) { p.reflect(a); }\n",
            "void run(Type a) { p.reflectClass(a); }\n",
        ),
    ],
)
def test_dart_requires_the_reviewed_operation(
    release_core: Path, tmp_path: Path, kind: str, source: str, changed: str
) -> None:
    path = "lib/data/x.dart"
    root = dart_project(tmp_path, {**DART_BASE, path: source})
    frame = verdict(release_core, root)["frame"]
    assert frame["rules"][RULE][1] == "FAIL"
    sites = _sites(frame, path, kind)
    _approve(root, kind, sites)
    if "void run(" in source:
        item = "void run(" + source.split("void run(", 1)[1]
        for label, code, expected, approved in _edits(source, item, changed, "//"):
            (root / path).write_text(code)
            commit_tree(root)
            _check(verdict(release_core, root)["frame"], label, expected, approved)
        if kind == "dart_isolate":
            (root / path).write_text(source.replace("(a, [],", "(b, [],"))
            commit_tree(root)
            _check(verdict(release_core, root)["frame"], "argument", "FAIL", 0)
    else:
        for label, code, expected, approved in list(_edits(source, source, changed, "//"))[:3]:
            (root / path).write_text(code)
            commit_tree(root)
            _check(verdict(release_core, root)["frame"], label, expected, approved)
    (root / path).write_text("void f( {\n")
    commit_tree(root)
    assert verdict(release_core, root)["frame"]["rules"][RULE][1] == "UNKNOWN"


def test_dart_two_calls_on_one_line_need_two_approvals(release_core: Path, tmp_path: Path) -> None:
    path = "lib/data/x.dart"
    code = "import 'dart:mirrors' as p;\nvoid f(Object a) {{ p.reflect(a); {} }}\n"
    root = dart_project(tmp_path, {**DART_BASE, path: code.format("")})
    frame = verdict(release_core, root)["frame"]
    sites = _sites(frame, path, "dart_mirror")
    assert len(sites) == 2  # The import and the first call.
    _approve(root, "dart_mirror", sites)
    (root / path).write_text(code.format("p.reflect(a);"))
    commit_tree(root)
    changed = verdict(release_core, root)["frame"]
    assert changed["rules"][RULE][1] == "FAIL"
    assert len(_sites(changed, path, "dart_mirror")) == 3
    assert sum("approval" in row for row in changed["windows"][RULE]) == 0


def test_dart_part_uses_its_library_owner(release_core: Path, tmp_path: Path) -> None:
    library = "lib/data/x.dart"
    part = "lib/data/p.dart"
    root = dart_project(
        tmp_path,
        {
            **DART_BASE,
            library: "import 'dart:mirrors' as p;\npart 'p.dart';",
            part: "part of 'x.dart';\nObject run(Object a) => p.reflect(a);",
        },
    )
    frame = verdict(release_core, root)["frame"]
    assert frame["rules"][RULE][1] == "FAIL"
    [directive] = _sites(frame, library, "dart_mirror")
    [operation] = _sites(frame, part, "dart_mirror")
    assert operation["caller"] == directive["caller"]
    _approve(root, "dart_mirror", [directive, operation])
    assert verdict(release_core, root)["frame"]["rules"][RULE][1] == "FAIL"

    (root / library).write_text("import 'dart:mirrors' as p;\n")
    commit_tree(root)
    unowned = verdict(release_core, root)["frame"]
    assert unowned["rules"][RULE][1] == "FAIL"
    [window] = unowned["windows"][RULE]
    assert window["runtime_site"] == directive
    assert window["rejected_approvals"][0]["reason"] == "human_authorization_missing"
    assert unowned["window_inventory"][RULE]["complete"] is False
    gaps = unowned["collection_gaps"]
    [owner_gap] = [gap for gap in gaps if gap["detail"].startswith("DartPartUnowned:")]
    assert owner_gap["subjects"] == [f"{part}:1"]
    [operation_gap] = [gap for gap in gaps if gap["subjects"] == [f"{part}:2"]]
    assert any(operation_gap["id"] in hold["gap_ids"] for hold in unowned["rule_holds"][RULE])


RUST_CALLBACK = (
    "pub type Target = &'static dyn Fn() -> u32;\n"
    "pub type Pointer = fn() -> u8;\npub type Virtual = &'static dyn Fn() -> u8;\n"
    "pub trait First { fn call(&self) -> u32; }\npub trait Second { fn call(&self) -> u32; }\n"
    "pub trait Dispatch: First {}\n"
)


@needs_rustc_dev
@pytest.mark.parametrize(
    ("signature", "written", "edited", "dependency", "expected"),
    [
        pytest.param(
            "a: &dyn Fn() -> u32, b: &dyn Fn() -> u32", "a()", "b()", None, "FAIL", id="callee"
        ),
        pytest.param(
            "a: &dyn Fn(fn() -> u32) -> u32", "a(|| 1)", "a(|| 2)", None, "FAIL", id="closure"
        ),
        pytest.param("a: &dyn Fn() -> u32", "a()", None, None, "FAIL", id="comment"),
        pytest.param(
            "a: base_crate::Target",
            "a()",
            None,
            "pub type Target = fn() -> u32;\n",
            "FAIL",
            id="observed-kind",
        ),
        pytest.param(
            "a: base_crate::Pointer",
            "u32::from(a())",
            None,
            RUST_CALLBACK.replace("fn() -> u8", "fn() -> u16"),
            "FAIL",
            id="pointer-signature",
        ),
        pytest.param(
            "a: base_crate::Virtual",
            "u32::from(a())",
            None,
            RUST_CALLBACK.replace("dyn Fn() -> u8", "dyn Fn() -> u16"),
            "FAIL",
            id="virtual-receiver",
        ),
        pytest.param(
            "a: &dyn base_crate::Dispatch",
            "a.call()",
            None,
            RUST_CALLBACK.replace("Dispatch: First", "Dispatch: Second"),
            "FAIL",
            id="virtual-method",
        ),
        pytest.param(
            "a: base_crate::Target",
            "a()",
            None,
            RUST_CALLBACK + "pub const MARKER: u32 = 1;\n",
            "FAIL",
            id="unrelated-input",
        ),
    ],
)
def test_rust_approval_binds_the_expression_and_its_witness(
    release_core: Path,
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
    signature: str,
    written: str,
    edited: str | None,
    dependency: str | None,
    expected: str,
) -> None:
    use_worker_facts_cache(tmp_path, monkeypatch)
    path = "crates/app/src/lib.rs"
    base = "crates/base/src/lib.rs"
    original = f"pub fn run({signature}) -> u32 {{ {written} }}\n"
    root = repository(
        tmp_path / "repo", release_core, {path: original, base: RUST_CALLBACK}, type_reach=True
    )
    stability = edited is None and dependency is None
    if stability:
        manifest = root / "crates/app/Cargo.toml"
        manifest.write_text(manifest.read_text() + "\n[features]\nalternate = []\n")
        commit_tree(root)
    frame = validate(root)["frame"]
    assert frame["rules"][RULE][1] == "FAIL"
    sites = _sites(frame, path, "rust_dispatch")
    _approve(root, "rust_dispatch", sites)
    assert validate(root)["frame"]["rules"][RULE][1] == "FAIL"
    assert validate(root, allow_build=False)["frame"]["rules"][RULE][1] == "UNKNOWN"

    if dependency is not None:
        (root / base).write_text(dependency)
    else:
        updated = (
            original.replace(written, edited)
            if edited
            else "// An unrelated comment before the item.\n" + original
        )
        (root / path).write_text(updated)
    commit_tree(root)
    changed = validate(root)["frame"]
    assert changed["rules"][RULE][1] == expected

    def call(result: dict) -> dict:
        [dispatch] = [
            row
            for row in result["rust_indirect_calls"]["windows"]
            if row["kinds"] != ["callback_handover"]
        ]
        return dispatch

    before, after = call(frame), call(changed)
    if edited is not None or dependency is not None:
        assert before["site"] == after["site"]
    else:
        assert before["site"]["line"] != after["site"]["line"]
    same_witness = edited is None and dependency in (
        None,
        RUST_CALLBACK + "pub const MARKER: u32 = 1;\n",
    )
    assert (_sites(changed, path, "rust_dispatch") == sites) == same_witness
    assert (before["witness"] == after["witness"]) == same_witness
    if dependency is not None and signature != "a: base_crate::Target":
        assert before["kinds"] == after["kinds"]
    if stability:
        for label, source, verdict, approved in [
            ("blank", "\n" + original, "FAIL", 0),
            (
                "unrelated code",
                original.replace("{ a()", "{ let _other = 3; a()"),
                "FAIL",
                0,
            ),
            ("copy", original + original.replace("run(", "copy("), "FAIL", 0),
            ("same-item copy", original.replace("a()", "a(); a()"), "FAIL", 0),
            (
                "ambiguous",
                '#[cfg(feature = "alternate")]\n'
                + original
                + '#[cfg(not(feature = "alternate"))]\n'
                + original,
                "FAIL",
                0,
            ),
        ]:
            (root / path).write_text(source)
            commit_tree(root)
            _check(validate(root)["frame"], label, verdict, approved)
