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

from archkeel.exchange.core_contract import read_tree
from archkeel.exchange.core_exit import ACCEPTED_STATUSES, EXIT_TABLE, Outcome, exit_for
from archkeel.exchange.core_frame import CoreError, Status, read_frame
from tools.release_inputs import Object, array, loads, obj, require, text
from tools.system_parts import part_nodes

# The two rules that every system reports once, with their kinds.
BUILT_IN_RULES = {
    "FIXED-RUNTIME-LOAD": "fixed_runtime_load",
    "WINDOWS-ACCEPTED": "windows_accepted",
}
NODE = ".archkeel.json"
MEMBER = "archkeel/_native/archkeel-core"
FACTS_TOOLCHAIN = "tools/rustc-facts/rust-toolchain.toml"
ALLOW_BUILD = "ARCHKEEL_ALLOW_BUILD"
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


def _verify_core(result: dict[str, object], binary: bytes) -> Path:
    core_path = obj(result["core"])["path"]
    if not isinstance(core_path, str):
        raise ValueError("invalid core path")
    core = Path(core_path)
    require(core.name == "archkeel-core" and core.parent.name == "_native", "wrong core path")
    require(core.read_bytes() == binary, "core differs from wheel")
    return core


def root_rules(node: Object) -> dict[str, str]:
    """The rule IDs and kinds that the complete system must report: the root rules and the two
    built-in rules, each once."""
    rules = dict(BUILT_IN_RULES)
    for raw in array(node.get("rules", [])):
        row = obj(raw)
        name = text(row["id"])
        require(name not in rules, f"duplicate or reserved rule ID: {name}")
        rules[name] = text(row["kind"])
    return rules


def _external_digest(commit: str, rule: str, user: Object) -> str:
    """Verify the AD-3635 wire digest against the pinned declaration independently of the wheel."""
    digest = hashlib.sha256(b"ArchKeel-External-User/v1")
    for value in (commit, rule, user["symbol"], user["consumer"], user["rationale"]):
        data = text(value).encode()
        digest.update(str(len(data)).encode() + b":" + data)
    return digest.hexdigest()


def check(
    result: object, root: Path, wheel: Path, commit: str, *, system: bool = True
) -> list[str]:
    """Read decisions, not a badge or exit code. A malformed or unbound frame is refused."""
    try:
        envelope = obj(result)
        require("refusal" not in envelope, "no accepted frame")
        frame = obj(envelope["frame"])
        require(text(frame["engine"]).startswith("archkeel-core "), "wrong engine")
        require(frame["status"] in ACCEPTED_STATUSES, "system status not accepted")
        require(
            envelope.get("command") == "validate" and envelope.get("outcome") == Outcome.VERDICT,
            "release validation did not complete with a verdict",
        )
        verified = read_frame(
            json.dumps({"frame": frame}).encode(), None, scan=True, require_protocol=True
        )
        require(
            envelope.get("status") == verified.status
            and type(envelope.get("exit_code")) is int
            and envelope["exit_code"] == exit_for(Outcome.VERDICT, verified),
            "release envelope disagrees with the verified frame",
        )
        revision = obj(obj(frame["verification"])["revision"])
        require(
            revision["git_head"] == commit
            and revision["dirty"] is False
            and text(revision["contract_revision"]) == frame["contract_revision"],
            "verification revision differs",
        )
        core = _verify_core(envelope, _core_bytes(wheel))
        collect = obj(obj(frame["self_test"])["collect"])
        snapshot = obj(collect["request"])["snapshot"]
        require(
            snapshot == {"root": str(root), "git_head": commit, "dirty": False}, "snapshot differs"
        )
        files = obj(collect["contract_files"])
        for name, digest in files.items():
            path = root / name
            require(
                path.resolve(strict=True).is_relative_to(root) and path.is_file(), "unsafe file"
            )
            require(
                digest == hashlib.sha256(path.read_bytes()).hexdigest(), f"unbound file: {name}"
            )
        require(NODE in files, "the root contract node is not bound")
        node = obj(loads((root / NODE).read_bytes().decode()))
        require(frame["contract_digest"] == files[NODE], "contract digest differs")
        if system:
            parts = part_nodes(root)
            require(bool(parts), "no part holds an archkeel.toml and a contract node")
            reported = [text(obj(row)["part"]) for row in array(frame["coverage"])]
            require(
                len(reported) == len(set(reported)) and set(reported) == set(parts.values()),
                "the reported parts differ from the parts of the checkout",
            )
        tree = read_tree(root, core)
        require(
            tree["issues"] == [] and tree["architecture_revision"] == frame["contract_revision"],
            "pinned Contract revision differs or is incomplete",
        )
        documents = obj(tree["documents"])
        require(
            NODE in documents and documents.keys() <= files.keys(),
            "frame omits a Contract node from the pinned checkout",
        )
        declarations = {text(obj(item)["id"]): obj(item) for item in array(node.get("rules", []))}
        for rule, row in verified.rules.items():
            if row.status is not Status.CONDITIONAL_PASS:
                continue
            premises = verified.premises.rules[rule]
            users = {
                text(obj(item)["symbol"]): _external_digest(commit, rule, obj(item))
                for item in array(declarations.get(rule, {}).get("external_users", []))
            }
            for raw in array(obj(frame["premises"])[rule]):
                premise = obj(raw)
                if premise["kind"] == "external_user":
                    require(
                        users.get(text(premise["subject"]))
                        == text(obj(premise["external_review"])["digest"]),
                        f"rule {rule} has a review for another declaration",
                    )
            require(
                bool(premises)
                and all(kind in {"approved_window", "external_user"} for kind, _ in premises),
                f"rule {rule} has a premise without approval",
            )
        expected = root_rules(node)
        require(
            {name: row.kind for name, row in verified.rules.items()} == expected,
            "reported rule IDs or kinds differ from the contract",
        )
        return []
    except (AssertionError, CoreError, *INVALID_EVIDENCE) as error:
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
    python: str | None = None,
    allow_build: bool | None = None,
    ce_evidence: Path | None = None,
) -> Object:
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
        "validate",
        *(["--system"] if ce_evidence is None else []),
        "--root",
        str(root),
        "--config",
        config,
        "--json",
    ]
    env = os.environ.copy()
    env.pop("PYTHONPATH", None)
    env.pop("PYTHONHOME", None)
    if ce_evidence is not None:
        env.pop("ARCHKEEL_CORE", None)
    if python is not None:
        env["UV_PYTHON"] = python
    if allow_build is not None:
        env[ALLOW_BUILD] = "1" if allow_build else "0"
    with tempfile.TemporaryDirectory() as directory:
        run = subprocess.run(command, cwd=directory, env=env, capture_output=True)
    if ce_evidence is not None:
        ce_evidence.write_bytes(run.stdout)
    if not run.stdout.strip():
        raise ValueError(f"core produced no frame: {run.stderr.decode(errors='replace').strip()}")
    return read_scan_result(run.stdout.decode("utf-8"), run.returncode)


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
        configs = part_nodes(root)
        require(bool(configs), "no part holds an archkeel.toml and a contract node")
        # Any part configuration names the whole system (`validate --system`).
        result = _capture(wheel, root, next(iter(configs)))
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
        problems = check(result, root, wheel, commit)
    except INVALID_EVIDENCE as error:
        problems = [str(error)]
    for problem in problems:
        print(f"release refused: {problem}", file=sys.stderr)
    return 2 if problems else 0


def verify_ce(wheel: Path, commit: str, root: Path) -> int:
    root = root.resolve()
    evidence = Path("test-artifacts/release-ce-frame/frame.json")
    try:
        head = subprocess.check_output(
            ["git", "-C", str(root), "rev-parse", "HEAD"], text=True
        ).strip()
        require(commit == head, "CE checkout differs from the pinned commit")
        evidence.parent.mkdir(parents=True, exist_ok=True)
        result = _capture(wheel, root, "archkeel.toml", ce_evidence=evidence)
        problems = check(result, root, wheel, commit, system=False)
    except (*INVALID_EVIDENCE, CoreError, subprocess.CalledProcessError) as error:
        problems = [str(error)]
    for problem in problems:
        print(f"release refused: {problem}", file=sys.stderr)
    if not problems:
        print(f"CE verification accepted at {commit}: {result['status']}")
    return 2 if problems else 0


def cli(args: list[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("wheel", type=Path)
    parser.add_argument("commit")
    parser.add_argument("--ce-root", type=Path)
    command = parser.parse_args(args)
    if command.ce_root is not None:
        return verify_ce(command.wheel, command.commit, command.ce_root)
    return main(command.wheel, command.commit)


if __name__ == "__main__":
    sys.exit(cli(sys.argv[1:]))
