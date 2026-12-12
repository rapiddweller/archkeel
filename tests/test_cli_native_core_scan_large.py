# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-420: large ordinary source is not deep source, and repeated reads retain one input.

The frame of a linked scan was once compared with the frame of the same collector reply through
the `check` request of a standalone collector binary. That binary is gone (commit 0be594a8c, one
native executable): the test keeps the part that still holds: the core gives a decided frame for
large honest source and refuses by name only above the operator work limit. The refusal of a
forged or unverified collector reply is tested in `native/core/src/check_tests.rs`
(`an_unverified_reply_cannot_prove_a_violation`,
`a_reply_of_another_adapter_with_the_digest_of_this_build_is_not_verified`,
`a_request_that_states_trust_is_refused`).
"""

from __future__ import annotations

import json
import subprocess
import time
from pathlib import Path

import pytest
from core_support import EMPTY_GRAPH, ROOT
from test_cli_native_core_scan_work import (
    generate_lock,
    input_measurement,
    measured_scan,
    project,
)

from archkeel.cli import native_scan


def assert_refusal(done: subprocess.CompletedProcess[bytes], kind: str, reason: str) -> None:
    """A refusal is a frame without a verdict: outcome `refused`, its kind and reason, exit 3."""
    assert done.returncode == 3, done.stderr
    frame = json.loads(done.stdout)["frame"]
    assert frame["outcome"] == "refused", frame
    assert frame["refusal_kind"] == kind, frame
    assert reason in frame["reason"], frame
    assert "rules" not in frame and "status" not in frame, frame


@pytest.mark.parametrize("shape", ["addition", "casts"])
def test_a_flat_rust_expression_refuses_without_aborting(
    release_core: Path, tmp_path: Path, shape: str
) -> None:
    root = tmp_path / "project"
    request = project(root, 1, 0, "rust")
    expression = "1+" * 2_000_000 + "1" if shape == "addition" else "1" + " as u8" * 600_000
    (root / "src/deep0.rs").write_text(f"pub fn value() -> u8 {{ {expression} }}")
    done, peak = measured_scan(release_core, request)
    assert_refusal(done, "parse_work_limit", "Rust operator-work units")
    assert peak is None or peak < 1 << 30


def test_a_rust_expression_below_the_work_limit_keeps_a_frame(
    release_core: Path, tmp_path: Path
) -> None:
    root = tmp_path / "project"
    request = project(root, 1, 0, "rust")
    (root / "src/deep0.rs").write_text("pub fn value() -> u32 { " + "1+" * 8_000 + "1 }")
    done, peak = measured_scan(release_core, request)
    assert done.returncode in (0, 3), done.stderr
    assert json.loads(done.stdout)["frame"]["self_test"]["collect"]["request"]
    assert peak is None or peak < 1 << 30


@pytest.mark.parametrize("language", ["typescript", "rust"])
@pytest.mark.usefixtures("typescript_compiler")
def test_oversized_source_names_the_gap(release_core: Path, tmp_path: Path, language: str) -> None:
    root = tmp_path / "project"
    request = project(root, 1, 0, language)
    suffix = "rs" if language == "rust" else "ts"
    (root / f"src/deep0.{suffix}").write_text("x" * 50_000_000)
    contract = root / ".archkeel.json"
    data = json.loads(contract.read_text())
    data["rules"] = [rule for rule in data["rules"] if rule["id"] == "MODULE-CYCLES"]
    contract.write_text(json.dumps(data))
    done, peak = measured_scan(release_core, request)
    frame = json.loads(done.stdout)["frame"]
    if language == "typescript":
        assert frame["outcome"] == "refused" and "status" not in frame
        assert "src/deep0.ts" in frame["reason"] and "over the size limit" in frame["reason"]
    else:
        assert frame["status"] == "UNKNOWN"
        assert "over the size limit" in json.dumps(frame["collection_gaps"])
    assert peak is None or peak < 1 << 30


@pytest.mark.parametrize("language", ["typescript", "rust"])
@pytest.mark.usefixtures("typescript_compiler")
def test_two_hundred_thousand_tiny_files_hit_the_survey_budget(
    release_core: Path, tmp_path: Path, language: str
) -> None:
    root = tmp_path / "project"
    request = project(root, 0, 0, language)
    for group in range(200):
        directory = root / "src" / f"group{group:03}"
        directory.mkdir()
        for number in range(1000):
            (directory / f"file{number:04}.ts").touch()
    done, peak = measured_scan(release_core, request)
    assert_refusal(done, "unsupported", "more than 100000 entries")
    assert peak is None or peak < 1 << 30


# #1570: the core refuses a flat Rust expression over 8192 active operator-work units by name.
# A Rust file of a million bytes of `x + 1` bodies, or ten thousand flat concatenations, holds more
# operator work than that, so the scan has no frame: the expected result is the named refusal.
# The refusal is by design; a test that wanted a frame here would test the old limit.
OPERATOR_WORK_REFUSED = {
    ("rust", "functions", 1_000_000),
    ("rust", "functions", (4 << 20) - 1),
    ("rust", "concat", 10_000),
}


def assert_refused_by_operator_work(core: Path, request: dict) -> None:
    done, _ = measured_scan(core, request)
    assert_refusal(done, "parse_work_limit", "8192 active Rust operator-work units")


def complete_contract(root: Path) -> None:
    """One root node with the one rule: the generated source is all observed."""
    path = root / ".archkeel.json"
    contract = json.loads(path.read_text())
    contract["rules"] = [
        {
            "id": "LARGE-COMPLETE",
            "kind": "complete_assignment",
            "source": "shop",
            "rationale": "All generated source is observed.",
            "provenance": ["docs/architecture/shop.md"],
            "decided_by": "architect",
        }
    ]
    contract.pop("requires", None)
    contract.pop("declarations", None)
    path.write_text(json.dumps(contract))
    (root / "docs/architecture/shop.md").write_text(EMPTY_GRAPH)


def honest_source(language: str, shape: str, size: int) -> str:
    rows = []
    length = 0
    prefix, suffix = "", ""
    if shape == "table":
        prefix, suffix = (
            ("export const table = [\n", "];\n")
            if language == "typescript"
            else ("pub static TABLE: &[(u32, &str)] = &[\n", "];\n")
        )
    for index in range(size):
        if shape == "functions":
            row = (
                f"export function f{index}(x: number) {{ return x + 1; }}\n"
                if language == "typescript"
                else f"pub fn f{index}(x: u32) -> u32 {{ x + 1 }}\n"
            )
        else:
            row = (
                f'[{index}, "item{index}"],\n'
                if language == "typescript"
                else f'({index}, "item{index}"),\n'
            )
        if len(prefix) + length + len(row) + len(suffix) > size:
            break
        rows.append(row)
        length += len(row)
    text = prefix + "".join(rows) + suffix
    return text + " " * (size - len(text))


@pytest.mark.parametrize("size", [100_000, 1_000_000, (4 << 20) - 1])
@pytest.mark.parametrize("shape", ["functions", "table"])
@pytest.mark.parametrize("language", ["typescript", "rust"])
@pytest.mark.usefixtures("typescript_compiler")
def test_large_honest_source_keeps_a_decided_frame(
    release_core: Path,
    tmp_path: Path,
    language: str,
    shape: str,
    size: int,
) -> None:
    root = tmp_path / "project"
    request = project(root, 0, 0, language)
    complete_contract(root)
    path = root / ("src/large.ts" if language == "typescript" else "src/lib.rs")
    path.write_text(honest_source(language, shape, size))
    assert path.stat().st_size == size
    if language == "rust":
        generate_lock(root)
    if (language, shape, size) in OPERATOR_WORK_REFUSED:
        return assert_refused_by_operator_work(release_core, request)
    stdout, code = native_scan.exchange(str(release_core), "scan", json.dumps(request).encode())
    frame = json.loads(stdout)["frame"]
    assert code == 0, frame["unsupported"]
    assert frame["rules"]["LARGE-COMPLETE"][1] == "PASS"


@pytest.mark.usefixtures("typescript_compiler")
def test_repeated_package_reads_do_not_refuse_a_small_distinct_project(
    release_core: Path, tmp_path: Path
) -> None:
    root = tmp_path / "project"
    request = project(root, 0, 0)
    complete_contract(root)
    (root / "tsconfig.json").write_text(
        json.dumps(
            {
                "compilerOptions": {"module": "NodeNext", "moduleResolution": "NodeNext"},
                "include": ["src/**/*.ts"],
            }
        )
    )
    (root / "package.json").write_text(
        json.dumps({"type": "module", "description": "x" * (1 << 20)})
    )
    for index in range(80):
        (root / f"src/m{index}.ts").write_text(f"export const value{index} = {index};\n")
    measured = input_measurement(root, tmp_path / "inputs.json")
    print("Repeated manifest:", json.dumps(measured))
    # #1556: the measurement no longer carries `reads`. The premise is arithmetic: 80 modules read
    # the one-megabyte manifest, 80 MiB of reads in all, over the cap of 64 MiB; the charge counts
    # each input once and stays below it.
    assert 80 * (1 << 20) > 64 << 20
    assert measured["charged"] == measured["distinct"] < 64 << 20
    stdout, code = native_scan.exchange(str(release_core), "scan", json.dumps(request).encode())
    frame = json.loads(stdout)["frame"]
    assert code == 0, frame["unsupported"]


def test_ad420_states_linear_units_distinct_input_and_the_way_back() -> None:
    text = (
        ROOT
        / "docs/architecture/decisions"
        / "ad-420-bound-parse-work-before-an-in-process-collector-reads-bytes.md"
    ).read_text()
    for required in ["bytes + tokens", "64 MiB", "once", "**Way back.**"]:
        assert required in text


def chain_source(language: str, shape: str, count: int) -> str:
    if shape == "branches":
        clauses = " else ".join(
            f"if (x == {index}) {{ return {index}; }}" for index in range(count)
        )
        return (
            f"export function chain(x: number) {{ {clauses} else {{ return -1; }} }}\n"
            if language == "typescript"
            else f"pub fn chain(x: i32) -> i32 {{ {clauses} else {{ return -1; }} }}\n"
        )
    if shape == "concat":
        expression = " + ".join(['"a"'] * count)
        return (
            f"export const chain = {expression};\n"
            if language == "typescript"
            else f"pub fn chain() -> String {{ String::new() + {expression} }}\n"
        )
    expression = "a" + "".join(".b()" if index % 2 == 0 else ".c()" for index in range(count))
    return (
        "class A { b() { return this; } c() { return this; } }\n"
        f"export function chain(a: A) {{ return {expression}; }}\n"
        if language == "typescript"
        else "pub struct A;\n"
        "impl A { pub fn b(self) -> Self { self } pub fn c(self) -> Self { self } }\n"
        f"pub fn chain(a: A) -> A {{ {expression} }}\n"
    )


@pytest.mark.parametrize("language", ["typescript", "rust"])
@pytest.mark.parametrize(
    ("shape", "count", "compiler_depth_exceeded"),
    [
        ("branches", 300, False),
        ("branches", 1000, True),
        ("branches", 5000, True),
        ("concat", 1000, True),
        ("concat", 10_000, True),
        ("methods", 2000, True),
    ],
)
@pytest.mark.usefixtures("typescript_compiler")
def test_flat_chains_respect_the_parse_budget(
    release_core: Path,
    tmp_path: Path,
    language: str,
    shape: str,
    count: int,
    compiler_depth_exceeded: bool,
) -> None:
    root = tmp_path / "project"
    request = project(root, 0, 0, language)
    complete_contract(root)
    path = root / ("src/chain.ts" if language == "typescript" else "src/lib.rs")
    path.write_text(chain_source(language, shape, count))
    if (language, shape, count) in OPERATOR_WORK_REFUSED:
        return assert_refused_by_operator_work(release_core, request)
    if language == "typescript" and compiler_depth_exceeded:
        done, _ = measured_scan(release_core, request)
        assert_refusal(done, "parse_work_limit", "src/chain.ts")
        return
    stdout, code = native_scan.exchange(str(release_core), "scan", json.dumps(request).encode())
    frame = json.loads(stdout)["frame"]
    assert code == 0, frame["unsupported"]


@pytest.mark.parametrize("language", ["typescript", "rust"])
@pytest.mark.usefixtures("typescript_compiler")
def test_six_hundred_brackets_still_refuse_without_a_frame(
    release_core: Path, tmp_path: Path, language: str
) -> None:
    request = project(tmp_path / "project", 1, 600, language)
    done = subprocess.run(
        [str(release_core), "scan"],
        input=json.dumps(request).encode(),
        capture_output=True,
        check=False,
        timeout=60,
    )
    assert_refusal(done, "parse_work_limit", "nesting levels")


@pytest.mark.parametrize(
    ("links", "depth_exceeded"), [(100, False), (20_000, True), (200_000, True)]
)
@pytest.mark.usefixtures("typescript_compiler")
def test_a_call_chain_without_an_import_respects_the_depth_budget(
    release_core: Path, tmp_path: Path, links: int, depth_exceeded: bool
) -> None:
    root = tmp_path / "project"
    request = project(root, 1, 0, "typescript")
    (root / "src/deep0.ts").write_text("export const v = a" + ".b()" * links + ";\n")
    restrict_to_cycles(root)
    started = time.monotonic()
    done, peak = measured_scan(release_core, request)
    elapsed = time.monotonic() - started
    if depth_exceeded:
        assert_refusal(done, "parse_work_limit", "src/deep0.ts")
    else:
        frame = json.loads(done.stdout)["frame"]
        assert frame["status"] == "PASS" and frame["scope"] == "complete"
        assert frame["collection_gaps"] == []
    assert peak is None or peak < 1 << 30
    assert elapsed < 10, elapsed


@pytest.mark.parametrize(
    ("links", "where", "call", "depth_exceeded"),
    [
        (100, "last", "import", False),
        (100, "middle", "import", False),
        (100, "last", "require", False),
        (100, "middle", "require", False),
        (20_000, "last", "import", True),
        (20_000, "middle", "import", True),
        (200_000, "last", "import", True),
        (20_000, "last", "require", True),
        (20_000, "middle", "require", True),
    ],
)
@pytest.mark.usefixtures("typescript_compiler")
def test_a_call_chain_with_an_import_respects_the_depth_budget(
    release_core: Path, tmp_path: Path, links: int, where: str, call: str, depth_exceeded: bool
) -> None:
    """The cycle exists only through the hidden import, so the scan must never return PASS."""
    root = tmp_path / "project"
    request = project(root, 1, 0, "typescript")
    chain = [".b()"] * links
    chain[links - 1 if where == "last" else links // 2] = f".b({call}('./other'))"
    (root / "src/deep0.ts").write_text("export const v = a" + "".join(chain) + ";\n")
    (root / "src/other.ts").write_text("import './deep0';\nexport const o = 1;\n")
    restrict_to_cycles(root)
    done, _ = measured_scan(release_core, request)
    if depth_exceeded:
        assert_refusal(done, "parse_work_limit", "src/deep0.ts")
        return
    frame = json.loads(done.stdout)["frame"]
    assert frame["rules"]["MODULE-CYCLES"] == ["no_component_cycles", "FAIL"]
    assert frame["status"] == "FAIL"


def restrict_to_cycles(root: Path) -> None:
    contract = root / ".archkeel.json"
    data = json.loads(contract.read_text())
    data["rules"] = [rule for rule in data["rules"] if rule["id"] == "MODULE-CYCLES"]
    contract.write_text(json.dumps(data))
