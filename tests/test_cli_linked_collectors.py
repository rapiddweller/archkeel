# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Scan with the core alone and reject bytes from a failed execution."""

import json
import re
import shutil
import subprocess
from pathlib import Path

import pytest
from contract_projects import project as contract_project
from contract_projects import rule as contract_rule
from core_support import HONEST, SUFFIX, _cargo, build_environment, case_root, copy_native, run
from corpus_support import commit_tree
from rust_repository import repository, rule
from test_cli_core_only_scan import command
from test_cli_native_dart_imports import BASE as DART
from test_cli_native_python_imports import BASE as PYTHON

from archkeel.cli import core_only
from archkeel.exchange import native_scan
from archkeel.exchange import scan as scan_request

ASSIGN = contract_rule("ASSIGN", "complete_assignment", source="app")


@pytest.mark.parametrize("language", ["python", "dart", "rust", "typescript"])
def test_core_alone_collects_each_language(
    release_core: Path, tmp_path: Path, language: str
) -> None:
    binary = Path(shutil.copy2(release_core, tmp_path))
    project = tmp_path / "project"
    if language == "python":
        root = contract_project(project, "python", PYTHON, rules=[ASSIGN])
    elif language == "dart":
        root = contract_project(project, "dart", DART, rules=[ASSIGN])
    elif language == "rust":
        root = repository(
            project,
            binary,
            rules=(rule("ASSIGNED", "complete_assignment", source="native"),),
        )
    else:
        with case_root(HONEST) as fixture:
            root = shutil.copytree(fixture, project)

    done = command(binary, root, "--json")
    result = json.loads(done.stdout)
    assert "refusal" not in result, result
    frame = result["frame"]
    assert frame["self_test"]["collect"]["request"]["resolver"]["language"] == language
    assert frame["self_test"]["reply"]["files"] > 0
    assert frame["rules"]


@pytest.mark.parametrize("partial", [False, True])
def test_a_failed_execution_cannot_publish_frame_bytes(
    release_core: Path, monkeypatch: pytest.MonkeyPatch, partial: bool
) -> None:
    with case_root(HONEST) as root:
        monkeypatch.setattr(core_only, "locate_core", lambda: release_core)
        code, prior = run("validate", "--root", str(root))
        assert code == 0 and prior["status"] == "PASS"
        frame = json.dumps(prior["frame"]).encode()
        monkeypatch.setattr(
            scan_request, "exchange", lambda *_, **__: (frame[:20] if partial else frame, -6)
        )
        code, result = run("validate", "--root", str(root))
        assert code == 2 and result["outcome"] == "command_refused"
        assert result["status"] is None
        assert "frame" not in result and "rule_verdicts" not in result
        assert "signal 6" in result["refusal"]["message"]


@pytest.mark.slow
def test_a_release_collector_panic_fails_the_whole_run(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A panic of the collector of a later part refuses the whole run (D1: `parts_run`).

    The parts are collected one after the other and evaluated once, after the last one. The witness
    shows that the first part was collected before the panic of the second; the run publishes no
    frame and no report file, and the previous file stays.
    """
    cargo = _cargo()
    copy_native(tmp_path)
    native = tmp_path / "src/engine"
    library = native / "collection/collectors/typescript/src/lib.rs"
    source = library.read_text(encoding="utf-8")
    # The linked run reaches the collector through `typed_reply` (runner `producer.rs`); the
    # streaming `reply` of the verification oracle holds a similar line and is not on this path.
    body = "    let collected = collect::gather(request, provenance, mode, inventory)?;"
    assert source.count(body) == 1
    plant = (
        '    if request.resolver.tsconfig == "beta/tsconfig.json"\n'
        '        && std::env::var_os("ARCHKEEL_TEST_COLLECTOR_PANIC").is_some() {\n'
        '        panic!("planted linked collector panic");\n'
        "    }\n"
    )
    library.write_text(source.replace(body, plant + body), encoding="utf-8")
    scan = native / "core/src/scan_parts.rs"
    source = scan.read_text(encoding="utf-8")
    join_part = "                scans.push((id, scanned));"
    assert source.count(join_part) == 1
    witness = (
        "                if scans.is_empty() {\n"
        '                    eprintln!("first part collected");\n'
        "                }\n"
        "                scans.push((id, scanned));"
    )
    scan.write_text(source.replace(join_part, witness), encoding="utf-8")
    subprocess.run(
        [cargo, "build", "--release", "--locked", "-p", "archkeel-core"],
        cwd=native,
        env={**build_environment(), "CARGO_TARGET_DIR": str(native / "target")},
        check=True,
        timeout=2400,
    )
    binary = native / "target/release" / f"archkeel-core{SUFFIX}"
    monkeypatch.setattr(core_only, "locate_core", lambda: binary)
    monkeypatch.delenv("ARCHKEEL_TEST_COLLECTOR_PANIC", raising=False)
    # Two TypeScript parts in one tree: each component directory holds its own `archkeel.toml`.
    root = shutil.copytree(
        Path(__file__).resolve().parents[1] / "fixtures/U-two-ts", tmp_path / "p"
    )
    for config in root.rglob("archkeel.toml"):
        config.write_text(re.sub(r"^contract\s*=.*\n", "", config.read_text(), flags=re.M))
    commit_tree(root)
    target = tmp_path / "previous.json"
    args = (
        *("report", "--system", "--root", str(root)),
        *("--config", "alpha/src/a/archkeel.toml", "--output", str(target), "--format", "json"),
    )
    target.write_bytes(b"previous report\n")
    previous = target.read_bytes()
    exchanges: list[tuple[bytes, int, bytes]] = []

    def capture(path: str, kind: str, request: bytes, **limits: int) -> tuple[bytes, int]:
        stderr: list[bytes] = []
        answer = native_scan.exchange(path, kind, request, stderr_sink=stderr, **limits)
        exchanges.append((*answer, stderr[0]))
        return answer

    monkeypatch.setattr(scan_request, "exchange", capture)
    monkeypatch.setenv("ARCHKEEL_TEST_COLLECTOR_PANIC", "1")
    code, result = run(*args)
    assert len(exchanges) == 1, result
    [(stdout, core_code, stderr)] = exchanges
    assert core_code != 0 and not stdout
    assert b"first part collected" in stderr, stderr
    first = stderr.index(b"first part collected")
    assert first < stderr.index(b"planted linked collector panic")
    assert code != 0 and result["outcome"] == "command_refused"
    assert result["status"] is None
    assert "frame" not in result and "rule_verdicts" not in result
    assert result["refusal"]["kind"] == "core_error"
    assert "no report file was written" in result["refusal"]["message"]
    assert target.read_bytes() == previous
