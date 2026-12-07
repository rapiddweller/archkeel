# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check the bound system frame of the candidate wheel before the final 5.0 release."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import subprocess
import sys
import tempfile
import tomllib
import zipfile
from pathlib import Path

from archkeel.cli.core_binding import parse_scan_toml
from archkeel.cli.core_exit import ACCEPTED_STATUSES, EXIT_TABLE
from tools.release_inputs import Object, array, loads, obj, require, text

BUILT_IN_RULES = {
    "FIXED-RUNTIME-LOAD": "fixed_runtime_load",
    "WINDOWS-ACCEPTED": "windows_accepted",
}
SYSTEM = "docs/architecture/architecture-system.json"
MEMBER = "archkeel/_native/archkeel-core"
FACTS_TOOLCHAIN = "tools/rustc-facts/rust-toolchain.toml"
ALLOW_BUILD = "ARCHKEEL_ALLOW_BUILD"
CE_CONFIG = "archkeel.toml"
INVALID_EVIDENCE = (
    KeyError,
    TypeError,
    OSError,
    ValueError,
    subprocess.TimeoutExpired,
    zipfile.BadZipFile,
)


def _core_bytes(wheel: Path) -> bytes:
    with zipfile.ZipFile(wheel) as archive:
        return archive.read(MEMBER)


def verify_wheel(wheel: Path, expected: str) -> None:
    """Bind the selected wheel to the hash supplied by the release operator."""
    require(hashlib.sha256(wheel.read_bytes()).hexdigest() == expected, "wheel hash differs")


def _verify_core(result: dict[str, object], binary: bytes) -> None:
    core_path = obj(result["core"])["path"]
    if not isinstance(core_path, str):
        raise ValueError("invalid core path")
    core = Path(core_path)
    require(core.name == "archkeel-core" and core.parent.name == "_native", "wrong core path")
    require(core.read_bytes() == binary, "core differs from wheel")


def contract_rules(contract: Object, part: str) -> dict[str, str]:
    """The rule IDs and kinds that one complete part must report."""
    rules = {f"{name}/{part}" if part else name: kind for name, kind in BUILT_IN_RULES.items()}
    for raw in array(contract["rules"]):
        row = obj(raw)
        name = text(row["id"])
        require(
            name not in rules
            and not any(name == b or name.startswith(f"{b}/") for b in BUILT_IN_RULES),
            f"duplicate or reserved rule ID: {name}",
        )
        rules[name] = text(row["kind"])
    return rules


def check(result: object, root: Path, document: str, wheel: Path, commit: str) -> list[str]:
    """Read decisions, not a badge or exit code. A malformed or unbound frame is refused."""
    try:
        envelope = obj(result)
        require("refusal" not in envelope, "no accepted frame")
        frame = obj(envelope["frame"])
        require(text(frame["engine"]).startswith("archkeel-core "), "wrong engine")
        require(frame["status"] in ACCEPTED_STATUSES, "system status not accepted")
        _verify_core(envelope, _core_bytes(wheel))
        collect = obj(obj(frame["self_test"])["collect"])
        snapshot = obj(collect["request"])["snapshot"]
        require(
            snapshot == {"root": str(root), "git_head": commit, "dirty": False}, "snapshot differs"
        )
        files = obj(collect["contract_files"])

        def bound(name: str) -> bytes:
            path = root / name
            require(
                path.resolve(strict=True).is_relative_to(root) and path.is_file(), "unsafe file"
            )
            data = path.read_bytes()
            require(files[name] == hashlib.sha256(data).hexdigest(), f"unbound file: {name}")
            return data

        system = obj(loads(bound(document).decode()))
        require(system["kind"] == "system" and not system["rules"], "unsupported system contract")
        require(frame["contract_digest"] == files[document], "system digest differs")
        actual = obj(frame["system"])
        require(actual["document"] == document, "wrong system document")
        expected: dict[str, str] = {}
        for raw, reported in zip(array(system["parts"]), array(actual["parts"]), strict=True):
            declared, part = obj(raw), obj(reported)
            require(
                (part["id"], part["config"]) == (declared["id"], declared["config"]), "wrong part"
            )
            config = parse_scan_toml((root / text(declared["config"])).read_bytes())
            contract = obj(loads(bound(text(obj(config["scan"])["contract"])).decode()))
            require(
                not any(
                    obj(component).get("inside") for component in array(contract["components"])
                ),
                "inside contracts need explicit rule identity support",
            )
            rules = contract_rules(contract, text(part["id"]))
            require(not (rules.keys() & expected.keys()), "duplicate contract rule")
            part_rules = list(map(text, array(part["rules"])))
            require(
                len(part_rules) == len(rules) and set(part_rules) == set(rules),
                f"part {part['id']} has missing, repeated or foreign rules",
            )
            expected.update(rules)
        rows = obj(frame["rules"])
        require(
            bool(expected) and set(rows) == set(expected), "system rule IDs differ from contracts"
        )
        failed = []
        for name, kind in expected.items():
            row = rows[name]
            if (
                not isinstance(row, list)
                or len(row) != 2
                or row[0] != kind
                or row[1] not in ACCEPTED_STATUSES
            ):
                failed.append(name)
        require(not failed, f"rules not accepted: {failed}")
        return []
    except (AssertionError, KeyError, TypeError, ValueError, OSError, zipfile.BadZipFile) as error:
        return [str(error) or f"invalid system evidence: {type(error).__name__}"]


def rustc_version(root: Path) -> str | None:
    """Read the compiler version from the same pin that the facts producer uses."""
    pin = tomllib.loads((root / FACTS_TOOLCHAIN).read_text())["toolchain"]["channel"]
    try:
        run = subprocess.run(
            ["rustup", "run", pin, "rustc", "-vV"], capture_output=True, text=True, check=False
        )
    except FileNotFoundError:
        return None
    return run.stdout.strip() if run.returncode == 0 else None


def compiler_facts(frame: object, allow_build: bool) -> str:
    if not allow_build:
        return "compiler facts unavailable: type reach not allowed by the operator"
    # The compiler inventory of the scan names the compiler that produced it (`provenance`).
    parts = frame.get("coverage") if isinstance(frame, dict) else None
    if isinstance(parts, list) and any(
        isinstance(part, dict)
        and isinstance(part.get("source_observations"), dict)
        and isinstance(part["source_observations"].get("compiler_indirect_calls"), dict)
        and part["source_observations"]["compiler_indirect_calls"].get("provenance")
        for part in parts
    ):
        return "compiler facts used"
    return "compiler facts not confirmed by the frame"


def read_scan_result(stdout: str, returncode: int) -> Object:
    result = obj(loads(stdout))
    require(
        returncode in EXIT_TABLE
        and type(result.get("exit_code")) is int
        and result["exit_code"] == returncode,
        f"scan process exit {returncode} differs from a valid envelope exit",
    )
    return result


def _capture(
    wheel: Path,
    root: Path,
    config: str,
    *,
    topology: bool = False,
    python: str | None = None,
    allow_build: bool | None = None,
) -> object:
    command = [
        "uv",
        "run",
        "--isolated",
        "--no-project",
        "--with",
        str(wheel.resolve()),
        "python",
        "-m",
        "archkeel.cli",
        "report" if topology else "validate",
        "--root",
        str(root),
        "--config",
        config,
        "--json",
    ]
    if topology:
        command.append("--topology")
    env = os.environ.copy()
    env.pop("PYTHONPATH", None)
    env.pop("PYTHONHOME", None)
    if python is not None:
        env["UV_PYTHON"] = python
    if allow_build is not None:
        env[ALLOW_BUILD] = "1" if allow_build else "0"
    with tempfile.TemporaryDirectory() as directory:
        run = subprocess.run(command, cwd=directory, env=env, capture_output=True, text=True)
    if not run.stdout.strip():
        raise ValueError(f"core produced no frame: {run.stderr.strip()}")
    return read_scan_result(run.stdout, run.returncode)


def main(wheel: Path, commit: str) -> int:
    root = Path.cwd().resolve()
    head = subprocess.run(
        ["git", "rev-parse", "HEAD"], capture_output=True, text=True, check=True
    ).stdout.strip()
    if head != commit:
        print("release refused: checkout commit differs from release commit", file=sys.stderr)
        return 2
    wheel_sha256 = hashlib.sha256(wheel.read_bytes()).hexdigest()
    print(f"release commit: {commit}; wheel sha256: {wheel_sha256}")
    try:
        result = _capture(wheel, root, SYSTEM)
        evidence = root / "test-artifacts" / "release-system.json"
        evidence.parent.mkdir(parents=True, exist_ok=True)
        frame = result.get("frame") if isinstance(result, dict) else None
        facts = compiler_facts(frame, os.environ.get(ALLOW_BUILD) == "1")
        print(facts)
        if isinstance(result, dict):
            result["release"] = {
                "commit": commit,
                "wheel_sha256": wheel_sha256,
                "core_sha256": hashlib.sha256(_core_bytes(wheel)).hexdigest(),
                "rustc": rustc_version(root),
                "compiler_facts": facts,
            }
        evidence.write_text(json.dumps(result))
        if isinstance(frame, dict):
            keys = ("premise", "premises", "assuming", "assumed", "trojan_horse_reach")
            print(json.dumps({key: frame.get(key) for key in keys}))
        problems = check(result, root, SYSTEM, wheel, commit)
    except INVALID_EVIDENCE as error:
        problems = [str(error)]
    for problem in problems:
        print(f"release refused: {problem}", file=sys.stderr)
    return 2 if problems else 0


def cli(args: list[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("wheel", type=Path)
    parser.add_argument("commit")
    command = parser.parse_args(args)
    return main(command.wheel, command.commit)


if __name__ == "__main__":
    sys.exit(cli(sys.argv[1:]))
