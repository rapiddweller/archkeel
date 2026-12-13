# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The model, evaluator and engine-frame barriers (AD-381, AD-388)."""

from __future__ import annotations

import json
import os
import re
import shutil
import subprocess
from pathlib import Path

import pytest
from core_support import ensure_target_dir
from filelock import FileLock

ROOT = Path(__file__).resolve().parents[1]
NATIVE = ROOT / "src" / "native"
MODEL_BARRIERS = [NATIVE / "model/src" / f"{name}.rs" for name in ("ids", "model")]
BARRIER_FILES = [*MODEL_BARRIERS, NATIVE / "report/src/lib.rs", NATIVE / "eval/src/lib.rs"]
CRATES = ("archkeel-model", "archkeel-report", "archkeel-eval")


def test_public_field_control_exposes_a_struct_update_false_guard(tmp_path: Path) -> None:
    """A private sibling rejects struct update even when the tested field is public."""
    rustc = shutil.which("rustc")
    if rustc is None:
        if os.environ.get("CI"):
            pytest.fail("CI must provide rustc for the model barriers.")
        pytest.skip("rustc is required for the model barriers.")
    source = tmp_path / "control.rs"
    prefix = (
        "mod owner {\n"
        "    pub struct Frame { pub status: bool, other: bool }\n"
        "    pub fn frame() -> Frame { Frame { status: false, other: false } }\n"
        "}\n"
    )
    command = [rustc, "--edition=2021", str(source), "-o", str(tmp_path / "control")]
    source.write_text(
        prefix + "fn main() { let mut frame = owner::frame(); frame.status = true; }\n"
    )
    direct = subprocess.run(command, cwd=NATIVE, capture_output=True, text=True, check=False)
    assert direct.returncode == 0, direct.stderr
    source.write_text(
        prefix + "fn main() { let frame = owner::frame(); "
        "let _ = owner::Frame { status: true, ..frame }; }\n"
    )
    update = subprocess.run(command, cwd=NATIVE, capture_output=True, text=True, check=False)
    assert "error[E0451]" in update.stderr, update.stderr


def test_each_barrier_attempt_of_ad_381_fails_with_its_error_code() -> None:
    """S2 of the review of #1080: a stable rustdoc does not check the error code of a
    `compile_fail` test. `RUSTC_BOOTSTRAP=1` makes it check: rustdoc compiles each attempt on
    its own and fails when the named code is not the error. Each attempt of AD-381 names one."""
    for path in BARRIER_FILES:
        fences = re.findall(
            r"^[ \t]*//[!/][ \t]*```(compile_fail\S*)$",
            path.read_text(encoding="utf-8"),
            re.M,
        )
        assert fences and all(re.fullmatch(r"compile_fail,E\d{4}", fence) for fence in fences), path
    cargo = shutil.which("cargo")
    if cargo is None and os.environ.get("CI"):
        pytest.fail("CI must provide cargo for the native report tests.")
    if cargo is None:
        pytest.skip("cargo is not installed; install Rust to test changes in native/.")
    command = [cargo, "test", "--locked", "-q", "--doc"]
    for crate in CRATES:
        command += ["-p", crate]
    ensure_target_dir(NATIVE)
    with FileLock(str(NATIVE / "target" / ".pytest-native-build.lock")):
        done = subprocess.run(
            command,
            cwd=NATIVE,
            env={**os.environ, "RUSTC_BOOTSTRAP": "1"},
            capture_output=True,
            text=True,
            check=False,
        )
    assert done.returncode == 0, done.stdout + done.stderr


def test_barriers_have_no_missing_name_errors(tmp_path: Path) -> None:
    """An expected privacy error must not hide an unrelated missing-name error."""
    cargo, rustc = shutil.which("cargo"), shutil.which("rustc")
    if cargo is None or rustc is None:
        if os.environ.get("CI"):
            pytest.fail("CI must provide cargo and rustc for the model barriers.")
        pytest.skip("cargo and rustc are required for the model barriers.")
    env = {**os.environ, "CARGO_TARGET_DIR": str(tmp_path / "target")}
    build = subprocess.run(
        [
            cargo,
            "build",
            "--locked",
            "--message-format=json",
            "-p",
            "archkeel-report",
        ],
        cwd=NATIVE,
        env=env,
        capture_output=True,
        text=True,
        check=False,
    )
    assert build.returncode == 0, build.stderr
    artifacts = {}
    dependency_dirs = set()
    for line in build.stdout.splitlines():
        message = json.loads(line)
        if message.get("reason") == "compiler-artifact":
            name = message["target"]["name"]
            for filename in message["filenames"]:
                if filename.endswith((".rlib", ".so", ".dylib", ".dll")):
                    dependency_dirs.add(str(Path(filename).parent))
                if name in (
                    "archkeel_model",
                    "archkeel_contract",
                    "archkeel_eval",
                    "archkeel_report",
                    "serde_json",
                ) and filename.endswith(".rlib"):
                    artifacts[name] = filename
    assert set(artifacts) == {
        "archkeel_model",
        "archkeel_contract",
        "archkeel_eval",
        "archkeel_report",
        "serde_json",
    }
    for path in BARRIER_FILES:
        text = path.read_text(encoding="utf-8")
        blocks = re.findall(
            r"(?m)^[ \t]*//[!/][ \t]*```compile_fail,(E\d{4})\n(.*?)^[ \t]*//[!/][ \t]*```$",
            text,
            re.S,
        )
        assert blocks, path
        for index, (expected, block) in enumerate(blocks):
            code = re.sub(r"(?m)^[ \t]*//[!/][ \t]?", "", block)
            source = tmp_path / "probe.rs"
            source.write_text("fn main() {\n" + code + "\n}\n", encoding="utf-8")
            command = [
                rustc,
                "--edition=2021",
                "--crate-name=barrier_probe",
                "--emit=link",
                str(source),
                "-L",
                f"dependency={tmp_path / 'target' / 'debug' / 'deps'}",
                "-o",
                str(tmp_path / "probe"),
            ]
            for directory in sorted(dependency_dirs):
                command.extend(["-L", f"dependency={directory}"])
            for name, filename in artifacts.items():
                command.extend(["--extern", f"{name}={filename}"])
            result = subprocess.run(
                command, cwd=NATIVE, capture_output=True, text=True, check=False
            )
            errors = set(re.findall(r"error\[(E\d{4})\]", result.stderr))
            missing = {"E0412", "E0422", "E0425", "E0432", "E0433", "E0463"}
            assert result.returncode != 0 and expected in errors and errors.isdisjoint(missing), (
                path,
                index,
                result.stderr,
            )
