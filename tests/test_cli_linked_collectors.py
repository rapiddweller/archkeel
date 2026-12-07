# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Scan with the core alone and reject bytes from a failed execution."""

import json
import shutil
import subprocess
from pathlib import Path

import pytest
from core_support import HONEST, SUFFIX, _cargo, build_environment, case_root, copy_native, run
from rust_repository import repository, rule
from test_cli_core_only_scan import command
from test_cli_native_dart_imports import BASE as DART
from test_cli_native_dart_imports import project as dart_project
from test_cli_native_python_imports import BASE as PYTHON
from test_cli_native_python_imports import project as python_project
from v6_projects import replace_once

from archkeel.cli import core_only, native_scan


@pytest.mark.parametrize("language", ["python", "dart", "rust", "typescript"])
def test_core_alone_collects_each_language(
    release_core: Path, tmp_path: Path, language: str
) -> None:
    binary = Path(shutil.copy2(release_core, tmp_path))
    project = tmp_path / "project"
    if language == "python":
        root = python_project(project, PYTHON)
    elif language == "dart":
        root = dart_project(project, DART)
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
            core_only, "exchange", lambda *_, **_kw: (frame[:20] if partial else frame, -6)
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
    cargo = _cargo()
    copy_native(tmp_path)
    native = tmp_path / "native"
    library = native / "typescript/src/lib.rs"
    source = library.read_text(encoding="utf-8")
    body = "    let (facts, pending) = collect::gather(request, provenance, true);"
    assert source.count(body) == 1
    plant = (
        '    if request.resolver.tsconfig == "second.tsconfig.json"\n'
        '        && std::env::var_os("ARCHKEEL_TEST_COLLECTOR_PANIC").is_some() {\n'
        '        panic!("planted linked collector panic");\n'
        "    }\n"
    )
    library.write_text(source.replace(body, plant + body), encoding="utf-8")
    scan = native / "core/src/scan.rs"
    source = scan.read_text(encoding="utf-8")
    join_part = "        frames.push(answered.frame);"
    assert source.count(join_part) == 1
    witness = (
        '        if frames.is_empty() && answered.frame["status"] == "PASS" {\n'
        '            eprintln!("first part completed with PASS");\n'
        "        }\n"
    )
    scan.write_text(source.replace(join_part, witness + join_part), encoding="utf-8")
    subprocess.run(
        [cargo, "build", "--release", "--locked", "-p", "archkeel-core"],
        cwd=native,
        env={**build_environment(), "CARGO_TARGET_DIR": str(native / "target")},
        check=True,
        timeout=1200,
    )
    binary = native / "target/release" / f"archkeel-core{SUFFIX}"
    monkeypatch.setattr(core_only, "locate_core", lambda: binary)
    monkeypatch.delenv("ARCHKEEL_TEST_COLLECTOR_PANIC", raising=False)
    with case_root(HONEST) as root:
        contract = json.loads((root / "architecture-contract.json").read_text())
        for rule_row in contract["rules"]:
            rule_row["id"] = f"SECOND-{rule_row['id']}"
        (root / "second-contract.json").write_text(json.dumps(contract))
        shutil.copyfile(root / "tsconfig.json", root / "second.tsconfig.json")
        config = (root / "archkeel.toml").read_text()
        second = replace_once(config, "architecture-contract.json", "second-contract.json")
        (root / "second.toml").write_text(
            replace_once(second, "tsconfig.json", "second.tsconfig.json")
        )
        system = {
            "schema_version": "archkeel-system-contract-1",
            "kind": "system",
            "title": "Collector crash probe",
            "parts": [
                {
                    "id": name,
                    "title": name,
                    "config": config,
                    "responsibilities": ["Scan its configured sources."],
                    "forbidden_responsibilities": ["Scan another part."],
                    "provides": ["Architecture evidence."],
                }
                for name, config in [("first", "archkeel.toml"), ("second", "second.toml")]
            ],
            "interfaces": [],
            "rules": [],
        }
        (root / "system.json").write_text(json.dumps(system))
        target = tmp_path / "previous.json"
        args = (
            "report",
            "--root",
            str(root),
            "--config",
            "system.json",
            "--output",
            str(target),
            "--format",
            "json",
        )
        code, before = run(*args)
        assert code == 0 and before["status"] == "PASS", before
        parts = before["frame"]["system"]["parts"]
        assert [(part["id"], part["status"]) for part in parts] == [
            ("first", "PASS"),
            ("second", "PASS"),
        ]
        previous = target.read_bytes()
        exchanges: list[tuple[bytes, int, bytes]] = []

        def capture(path: str, kind: str, request: bytes, **_kw) -> tuple[bytes, int]:
            stderr: list[bytes] = []
            answer = native_scan.exchange(path, kind, request, stderr_sink=stderr)
            exchanges.append((*answer, stderr[0]))
            return answer

        monkeypatch.setattr(core_only, "exchange", capture)
        monkeypatch.setenv("ARCHKEEL_TEST_COLLECTOR_PANIC", "1")
        code, result = run(*args)
        [(stdout, core_code, stderr)] = exchanges
        assert core_code != 0 and not stdout
        first = stderr.index(b"first part completed with PASS")
        assert first < stderr.index(b"planted linked collector panic")
        assert code != 0 and result["outcome"] == "command_refused"
        assert result["status"] is None
        assert "frame" not in result and "rule_verdicts" not in result
        assert result["refusal"]["kind"] == "core_error"
        assert "no report file was written" in result["refusal"]["message"]
        assert target.read_bytes() == previous
