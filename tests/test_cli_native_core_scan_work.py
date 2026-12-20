# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-420: release scan refusals bound parse work before any syntax tree exists."""

from __future__ import annotations

import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

import pytest
from core_support import HONEST, ROOT, SUFFIX, case_root, ensure_target_dir, run
from filelock import FileLock
from test_cli_core_heartbeat import _core

from archkeel.cli import core_only
from archkeel.exchange import native_scan
from archkeel.exchange import scan as scan_request
from archkeel.exchange.core_frame import CoreError, GapKind, read_frame
from archkeel.exchange.core_json import CoreRefused

PEAK_BOUND = 128 * 1024 * 1024


def test_the_printed_core_error_uses_its_typed_gap() -> None:
    from archkeel.exchange.core_frame import Gap

    error = CoreError("untyped message", gap=Gap(GapKind.PARSE_WORK_LIMIT, "source", "too deep"))
    assert "parse_work_limit" in str(error)
    assert "source" in str(error)
    assert "too deep" in str(error)


def test_the_shell_refusal_names_the_typed_gap_not_the_opaque_message(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    from archkeel.exchange.core_frame import Gap

    def refused(*args: object, **kwargs: object) -> None:
        raise CoreError("opaque message", gap=Gap(GapKind.PARSE_WORK_LIMIT, "source", "too deep"))

    monkeypatch.setattr(core_only, "locate_core", lambda: Path("core"))
    monkeypatch.setattr(scan_request, "exchange", refused)
    # The shell reads the project before it asks the core: give it one that it accepts.
    root = tmp_path / "project"
    project(root, 1, 0)
    code, result = run("validate", "--root", str(root))
    assert code == 2 and result["status"] is None
    assert "frame" not in result
    assert result["outcome"] == "command_refused"
    assert result["refusal"]["kind"] == "parse_work_limit"  # AD-735
    assert "parse_work_limit" in result["refusal"]["message"]
    assert "source: too deep" in result["refusal"]["message"]


def canonical(root: Path) -> Path:
    text = str(root.resolve())
    # Rust canonicalize keeps the Windows verbatim prefix in a scan identity.
    if os.name == "nt" and not text.startswith("\\\\?\\"):
        text = "\\\\?\\UNC\\" + text[2:] if text.startswith("\\\\") else "\\\\?\\" + text
    return Path(text)


def project(root: Path, files: int, depth: int, language: str = "typescript") -> dict[str, object]:
    shutil.copytree(ROOT / "fixtures/H-typescript", root)
    contract_path = root / ".archkeel.json"
    contract = json.loads(contract_path.read_text())
    if language == "rust":
        # The TypeScript nodes of the fixture name TypeScript modules: a Rust crate has none.
        for node in (root / "src").glob("*/.archkeel.json"):
            node.unlink()
        contract.pop("requires", None)
        contract["rules"] = [
            rule
            for rule in contract["rules"]
            if rule["kind"] in {"complete_assignment", "root_layout"}
        ]
    contract_path.write_text(json.dumps(contract))
    for args in [
        ["init", "-q"],
        ["add", "."],
        [
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-qm",
            "fixture",
        ],
    ]:
        subprocess.run(["git", *args], cwd=root, check=True, capture_output=True)
    suffix = "ts"
    if language == "rust":
        suffix = "rs"
        (root / "Cargo.toml").write_text(
            '[package]\nname="budget-probe"\nversion="0.1.0"\nedition="2021"\n'
        )
        (root / "src/lib.rs").write_text("".join(f"mod deep{number};\n" for number in range(files)))
        (root / "archkeel.toml").write_text(
            '[scan]\nlanguage="rust"\nroots=["."]\nnamespace="shop"\n'
        )
    text = "(" * depth + "0" + ")" * depth + ";\n"
    for number in range(files):
        if depth == 0:
            text = "/*" + "x" * 1_000_000 + f"*/\nexport const v{number} = 1;\n"
        if language == "rust":
            text = (
                "/*" + "x" * 1_000_000 + f"*/\npub const V{number}: u8 = 1;\n"
                if depth == 0
                else "pub fn value() {" + "(" * depth + "0" + ")" * depth + ";}\n"
            )
        (root / f"src/deep{number}.{suffix}").write_text(text)
    return {
        "protocol": "archkeel-core-scan-2",
        "mode": "verification",
        "root": str(canonical(root)),
        "config": "archkeel.toml",
    }


def generate_lock(root: Path) -> None:
    """No lock file: no facts, so a Rust run reads UNKNOWN. Cargo never writes one into a scan."""
    subprocess.run(
        ["cargo", "generate-lockfile", "--offline", "--manifest-path", str(root / "Cargo.toml")],
        check=False,
        capture_output=True,
    )


def measured_scan(
    release_core: Path, request: dict[str, object]
) -> tuple[subprocess.CompletedProcess[bytes], int | None]:
    command = [str(release_core), "scan"]
    if sys.platform == "darwin":
        command = ["/usr/bin/time", "-l", *command]
    elif sys.platform.startswith("linux"):
        command = ["/usr/bin/time", "-f", "peak_kib=%M", *command]
    done = subprocess.run(
        command, input=json.dumps(request).encode(), capture_output=True, timeout=60, check=False
    )
    if sys.platform == "darwin":
        found = re.search(rb"(\d+)\s+maximum resident set size", done.stderr)
        assert found is not None, done.stderr
        peak = int(found[1])
    elif sys.platform.startswith("linux"):
        found = re.search(rb"peak_kib=(\d+)", done.stderr)
        assert found is not None, done.stderr
        peak = int(found[1]) * 1024
    else:
        return done, None
    return done, peak


@pytest.mark.parametrize(("files", "depth"), [(6, 1_992_294), (1, 1_500_000), (400, 0)])
@pytest.mark.parametrize("language", ["typescript", "rust"])
def test_release_scans_refuse_without_a_verdict_under_the_rss_bound(
    release_core: Path, tmp_path: Path, files: int, depth: int, language: str
) -> None:
    request = project(tmp_path / "project", files, depth, language)
    done, peak = measured_scan(release_core, request)
    assert done.returncode == 3, done.stderr.decode()
    frame = json.loads(done.stdout)["frame"]
    assert frame["outcome"] == "refused"
    assert "status" not in frame
    assert "parse_work_limit" in frame["reason"]
    bound = 300 << 20 if depth == 0 else PEAK_BOUND
    print(f"{language}: {files} files, depth {depth}: peak {peak} bytes; bound {bound} bytes")
    assert peak is None or peak < bound


RUNNER_TESTS = ROOT / "src" / "engine" / "target" / "release" / f"archkeel-runner-tests{SUFFIX}"


def input_measurement(root: Path, manifest: Path) -> dict:
    manifest.write_text(json.dumps([("at-bound", str(canonical(root)), "archkeel.toml")]))
    env = {**os.environ, "ARCHKEEL_SCAN_INPUT_ROOTS": str(manifest)}
    if os.environ.get("ARCHKEEL_REQUIRE_PREBUILT"):
        if not (RUNNER_TESTS.is_file() and os.access(RUNNER_TESTS, os.X_OK)):
            pytest.fail(
                f"{RUNNER_TESTS} is missing or not executable "
                "(ARCHKEEL_REQUIRE_PREBUILT is set): run `make runner-tests` before the tests; "
                "refusing to invoke cargo test"
            )
        done = subprocess.run(
            [str(RUNNER_TESTS), "measure_scan_input_from_public_corpus_roots", "--nocapture"],
            cwd=ROOT / "src" / "engine",
            env=env,
            capture_output=True,
            text=True,
            timeout=180,
            check=False,
        )
    else:
        ensure_target_dir(ROOT / "src" / "engine")
        # The build lock of all workers: cargo must not build in the shared target at the same time.
        with FileLock(str(ROOT / "src/engine/target/.pytest-native-build.lock")):
            done = subprocess.run(
                [
                    "cargo",
                    "test",
                    "--locked",
                    "-p",
                    "archkeel-runner",
                    "--lib",
                    "measure_scan_input_from_public_corpus_roots",
                    "--",
                    "--nocapture",
                ],
                cwd=ROOT / "src" / "engine",
                env={**env, "CARGO_TARGET_DIR": str(ROOT / "src/engine/target/shell")},
                capture_output=True,
                text=True,
                timeout=180,
                check=False,
            )
    assert done.returncode == 0, done.stdout + done.stderr
    [row] = [
        json.loads(line.removeprefix("SCAN_INPUT "))
        for line in done.stdout.splitlines()
        if line.startswith("SCAN_INPUT ")
    ]
    assert row["bound"] == 64 << 20
    return row


def test_input_measurement_fails_fast_without_cargo_when_prebuilt_is_required(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """C1: with ARCHKEEL_REQUIRE_PREBUILT=1, a missing runner test binary never invokes cargo."""
    missing = tmp_path / "archkeel-runner-tests"
    root = tmp_path / "project"
    project(root, 1, 0)
    manifest = tmp_path / "roots.json"
    monkeypatch.setenv("ARCHKEEL_REQUIRE_PREBUILT", "1")
    monkeypatch.setattr(sys.modules[__name__], "RUNNER_TESTS", missing)

    def forbidden(*args: object, **kwargs: object) -> subprocess.CompletedProcess[str]:
        raise AssertionError(f"subprocess.run must not be called: {args}")

    monkeypatch.setattr(subprocess, "run", forbidden)
    with pytest.raises(pytest.fail.Exception, match="refusing to invoke cargo test"):
        input_measurement(root, manifest)

    missing.write_text("#!/bin/sh\nexit 0\n")
    missing.chmod(0o644)
    with pytest.raises(pytest.fail.Exception, match="missing or not executable"):
        input_measurement(root, manifest)


def test_input_measurement_runs_cargo_when_prebuilt_is_not_required(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """C1: without ARCHKEEL_REQUIRE_PREBUILT, never silently reuse a possibly stale binary."""
    present = tmp_path / "archkeel-runner-tests"
    present.write_text("#!/bin/sh\nexit 0\n")
    present.chmod(0o755)
    root = tmp_path / "project"
    project(root, 1, 0)
    manifest = tmp_path / "roots.json"
    monkeypatch.delenv("ARCHKEEL_REQUIRE_PREBUILT", raising=False)
    monkeypatch.setattr(sys.modules[__name__], "RUNNER_TESTS", present)
    called: list[list[str]] = []

    def fake_run(cmd: list[str], **kwargs: object) -> subprocess.CompletedProcess[str]:
        called.append(cmd)
        return subprocess.CompletedProcess(
            cmd,
            0,
            'SCAN_INPUT {"case":"at-bound","charged":1,"bound":67108864}\n',
            "",
        )

    monkeypatch.setattr(subprocess, "run", fake_run)
    row = input_measurement(root, manifest)
    assert row["charged"] == 1
    assert len(called) == 1 and called[0][:2] == ["cargo", "test"]


@pytest.mark.parametrize("language", ["typescript", "rust"])
def test_release_scan_at_64_mib_keeps_a_full_frame_under_300_mib(
    release_core: Path, tmp_path: Path, language: str
) -> None:
    root = tmp_path / "project"
    request = project(root, 64, 0, language)
    manifest = tmp_path / "roots.json"
    padding = (64 << 20) - input_measurement(root, manifest)["charged"]
    suffix = "rs" if language == "rust" else "ts"
    path = root / f"src/deep0.{suffix}"
    text = path.read_text()
    text = text[:2] + "x" * padding + text[2:]
    assert 0 < padding and len(text) <= 4 << 20
    path.write_text(text)
    assert input_measurement(root, manifest)["charged"] == 64 << 20
    done, peak = measured_scan(release_core, request)
    assert done.returncode in (0, 3), done.stderr
    assert "request" in json.loads(done.stdout)["frame"]["self_test"]["collect"]
    print(f"{language}: exactly 64 MiB input; peak {peak} bytes")
    assert peak is None or peak < 300 << 20


@pytest.mark.parametrize("shape", ["template", "jsx", "type"])
def test_nested_grammar_constructs_stay_under_300_mib(
    release_core: Path, tmp_path: Path, shape: str
) -> None:
    root = tmp_path / "project"
    request = project(root, 0, 0)
    depth = 60_000
    text = {
        "template": "const value = `text ${" + "(" * depth + "0" + ")" * depth + "}`;\n",
        "jsx": "const value = " + "<div>" * depth + "text" + "</div>" * depth + ";\n",
        "type": "type Value = " + "Array<" * depth + "number" + ">" * depth + ";\n",
    }[shape]
    suffix = "tsx" if shape == "jsx" else "ts"
    (root / f"src/nested.{suffix}").write_text(text)
    (root / "tsconfig.json").write_text(json.dumps({"include": ["src/**/*.ts", "src/**/*.tsx"]}))
    done, peak = measured_scan(release_core, request)
    assert done.returncode == 3, done.stderr
    frame = json.loads(done.stdout)["frame"]
    assert frame["mode"] == "verification" and frame["outcome"] == "refused"
    assert frame["refusal_kind"] == "parse_work_limit"
    assert "status" not in frame and "rules" not in frame
    assert peak is None or peak < 300 << 20


@pytest.mark.parametrize("command", ["validate", "report"])
def test_a_real_scan_work_refusal_has_no_verdict_on_the_default_path(
    core_binary: Path, monkeypatch: pytest.MonkeyPatch, command: str
) -> None:
    monkeypatch.setattr(core_only, "locate_core", lambda: core_binary)
    with case_root(HONEST) as root:
        code, honest = run(command, "--root", str(root))
        assert (code, honest["status"]) == (0, "PASS")
        (root / "src/deep.ts").write_text("(" * 50_000 + "0" + ")" * 50_000 + ";\n")
        code, result = run(command, "--root", str(root))
    assert code == 2 and result["status"] is None
    assert "frame" not in result
    assert result["outcome"] == "command_refused"
    # The shell types the core refusal by its kind, not as a general core error.
    assert result["refusal"]["kind"] == "parse_work_limit"
    assert "parse_work_limit" in result["refusal"]["message"]


@pytest.mark.parametrize("language", ["typescript", "rust"])
def test_the_shell_refuses_a_stopped_frame_without_a_verdict(
    release_core: Path, tmp_path: Path, language: str
) -> None:
    request = project(tmp_path / "project", 1, 1_500_000, language)
    stdout, code = native_scan.exchange(str(release_core), "scan", json.dumps(request).encode())
    frame = json.loads(stdout)["frame"]
    assert code == 3
    assert frame["mode"] == "verification" and frame["outcome"] == "refused"
    assert "status" not in frame and "rules" not in frame
    assert "parse_work_limit" in frame["reason"]
    with pytest.raises(CoreRefused):
        read_frame(stdout, code, scan=True, require_protocol=True, request=request)


@pytest.mark.parametrize(
    "stderr",
    [
        b"parse_work_limit: planted text",
        b'{"kind":"parse_work_limit"}',
        b'{"kind":"parse_work_limit","subject":"scan","reason":"x"}',
        b'{"protocol":"archkeel-core-refusal-1","kind":"unsupported","subject":"s"}',
        b'{"protocol":"archkeel-core-refusal-1","kind":"unsupported","subject":"s","reason":"x","reason":"y"}',
        b'{"protocol":"wrong","kind":"parse_work_limit","subject":"scan","reason":"x"}',
        b'{"protocol":"archkeel-core-refusal-1","kind":"other","subject":"scan","reason":"x"}',
    ],
)
def test_a_text_prefix_or_an_incomplete_object_cannot_set_the_kind(
    tmp_path: Path, stderr: bytes
) -> None:
    core = _core(tmp_path, f"sys.stderr.buffer.write({stderr!r}); sys.exit(2)")
    received: list[bytes] = []
    with pytest.raises(CoreError) as error:
        native_scan.exchange(core, "scan", b"{}", received)
    assert received == [stderr]
    assert error.value.gap is None


@pytest.mark.parametrize(
    "kind, expected",
    [("parse_work_limit", GapKind.PARSE_WORK_LIMIT), ("unsupported", GapKind.COLLECT)],
)
def test_core_refusal_preserves_the_typed_gap(tmp_path: Path, kind: str, expected: GapKind) -> None:
    stderr = json.dumps(
        {"protocol": "archkeel-core-refusal-1", "kind": kind, "subject": "scan", "reason": "x"}
    )
    core = _core(tmp_path, f"sys.stderr.write({stderr!r}); sys.exit(2)")
    with pytest.raises(CoreRefused) as refused:
        native_scan.exchange(core, "scan", b"{}")
    gap = refused.value.gap
    assert gap is not None
    assert (gap.kind, gap.subject, gap.reason) == (expected, "scan", "x")
