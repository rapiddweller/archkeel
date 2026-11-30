# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Check the bound system frame of the candidate wheel before the final 5.0 release."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
import tomllib
import zipfile
from contextlib import ExitStack
from dataclasses import asdict
from pathlib import Path

from archkeel.cli.core_binding import parse_scan_toml
from tools.release_compare import compare_revisions, contract_rules
from tools.release_inputs import array, git, loads, obj, require, revision, text

SYSTEM = "docs/architecture/architecture-system.json"
MEMBER = "archkeel/_native/archkeel-core"
FACTS_TOOLCHAIN = "tools/rustc-facts/rust-toolchain.toml"
ALLOW_BUILD = "ARCHKEEL_ALLOW_BUILD"


def _core_bytes(wheel: Path) -> bytes:
    with zipfile.ZipFile(wheel) as archive:
        return archive.read(MEMBER)


def _verify_core(result: dict[str, object], binary: bytes) -> None:
    core_path = obj(result["core"])["path"]
    if not isinstance(core_path, str):
        raise ValueError("invalid core path")
    core = Path(core_path)
    require(core.name == "archkeel-core" and core.parent.name == "_native", "wrong core path")
    require(core.read_bytes() == binary, "core differs from wheel")


def check(result: object, root: Path, document: str, wheel: Path, commit: str) -> list[str]:
    """Read decisions, not a badge or exit code. A malformed or unbound frame is refused."""
    try:
        envelope = obj(result)
        require("refusal" not in envelope, "no accepted frame")
        frame = obj(envelope["frame"])
        require(text(frame["engine"]).startswith("archkeel-core "), "wrong engine")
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
            expected.update({name: kind for name, (kind, _) in rules.items()})
        rows = obj(frame["rules"])
        require(
            bool(expected) and set(rows) == set(expected), "system rule IDs differ from contracts"
        )
        failed = [name for name, kind in expected.items() if rows[name] != [kind, "PASS"]]
        require(not failed, f"rules not PASS: {failed}")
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
    premises = frame.get("premises") if isinstance(frame, dict) else None
    if isinstance(premises, dict) and any(
        isinstance(premise, dict) and premise.get("kind") == "rust_type_reach"
        for rows in premises.values()
        if isinstance(rows, list)
        for premise in rows
    ):
        return "compiler facts used"
    return "compiler facts not confirmed by the frame"


def _capture(wheel: Path, root: Path, config: str, *, topology: bool = False) -> object:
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
    with tempfile.TemporaryDirectory() as directory:
        run = subprocess.run(command, cwd=directory, env=env, capture_output=True, text=True)
    if not run.stdout.strip():
        raise ValueError(f"core produced no frame: {run.stderr.strip()}")
    return loads(run.stdout)


def _compare_wheel(
    wheel: Path,
    root: Path,
    trusted_base: str,
    config: str,
    output: Path,
) -> None:
    require(
        re.fullmatch(r"(?:[0-9a-f]{40}|[0-9a-f]{64})", trusted_base) is not None,
        "trusted base must be a full Git commit ID",
    )
    head, _ = revision(root)
    require(
        git(root, "rev-parse", f"{trusted_base}^{{commit}}") == trusted_base,
        "base must be a commit",
    )
    git(root, "merge-base", "--is-ancestor", trusted_base, head)
    wheel_sha256 = hashlib.sha256(wheel.read_bytes()).hexdigest()
    binary = _core_bytes(wheel)

    def capture(checkout: Path, name: str) -> object:
        result = obj(_capture(wheel, checkout, name, topology=True))
        _verify_core(result, binary)
        return result

    with (
        tempfile.TemporaryDirectory(prefix="archkeel-release-") as directory,
        ExitStack() as cleanup,
    ):
        scratch = Path(directory).resolve()
        base, candidate = scratch / "base", scratch / "candidate"
        # Ignored build files in the release checkout must not change the comparison.
        for checkout, pin in ((base, trusted_base), (candidate, head)):
            git(root, "worktree", "add", "--detach", str(checkout), pin)
            cleanup.callback(git, root, "worktree", "remove", str(checkout))
        comparison = compare_revisions(candidate, base, trusted_base, config, capture)
    require(revision(root)[0] == head, "release checkout moved during comparison")
    require(
        hashlib.sha256(wheel.read_bytes()).hexdigest() == wheel_sha256,
        "wheel changed during comparison",
    )
    report = asdict(comparison)
    report.update(
        config=config,
        core_sha256=hashlib.sha256(binary).hexdigest(),
        wheel_sha256=wheel_sha256,
    )
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(comparison.summary())


def main(wheel: Path, commit: str, trusted_base: str | None = None) -> int:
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
            print(
                json.dumps(
                    {
                        key: frame.get(key)
                        for key in (
                            "premise",
                            "premises",
                            "assuming",
                            "assumed",
                            "trojan_horse_reach",
                        )
                    }
                )
            )
        if trusted_base is not None:
            _compare_wheel(
                wheel,
                root,
                trusted_base,
                SYSTEM,
                evidence.with_name("release-comparison.json"),
            )
        problems = check(result, root, SYSTEM, wheel, commit)
    except (
        KeyError,
        TypeError,
        OSError,
        ValueError,
        subprocess.TimeoutExpired,
        zipfile.BadZipFile,
    ) as error:
        problems = [str(error)]
    for problem in problems:
        print(f"release refused: {problem}", file=sys.stderr)
    return 2 if problems else 0


def cli(args: list[str]) -> int:
    parser = argparse.ArgumentParser()
    if args and args[0] == "compare":
        parser.add_argument("wheel", type=Path)
        parser.add_argument("trusted_base")
        parser.add_argument("--root", type=Path, default=Path.cwd())
        parser.add_argument("--config", default=SYSTEM)
        parser.add_argument("--output", type=Path, required=True)
        command = parser.parse_args(args[1:])
        try:
            _compare_wheel(
                command.wheel,
                command.root.resolve(),
                command.trusted_base,
                command.config,
                command.output,
            )
        except (
            KeyError,
            TypeError,
            OSError,
            ValueError,
            subprocess.TimeoutExpired,
            zipfile.BadZipFile,
        ) as error:
            print(f"release comparison refused: {error}", file=sys.stderr)
            return 2
        return 0
    parser.add_argument("wheel", type=Path)
    parser.add_argument("commit")
    parser.add_argument("--trusted-base")
    command = parser.parse_args(args)
    return main(command.wheel, command.commit, command.trusted_base)


if __name__ == "__main__":
    sys.exit(cli(sys.argv[1:]))
