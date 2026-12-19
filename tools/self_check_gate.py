# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The integrity gate of the self-check run (AD-1260).

Run: `python tools/self_check_gate.py <result.json>` to inspect historical evidence.
`make self-check` uses `--run` to check a live system run and its delivered frame.
The gate checks each part on its own.

The gate fails when the run did not give a usable answer, or a rule is FAIL or UNKNOWN:
the file is missing, empty or not a result; the result is a refusal; it has no rule rows; a
status is not PASS, CONDITIONAL_PASS, FAIL or UNKNOWN; the core reports FAIL, UNKNOWN or a
violation; the counted violations differ from the listed ones; or the exit code differs from
the frame status.
An UNKNOWN never turns into a PASS: the core decides the status.
There is no comparison with another commit, no baseline and no label.
"""

from __future__ import annotations

import hashlib
import io
import json
import secrets
import sys
from collections import Counter
from collections.abc import Mapping
from contextlib import redirect_stdout
from pathlib import Path
from typing import Any

from archkeel.cli.core_only import run
from archkeel.delivery.core_exit import ACCEPTED_STATUSES, STATUS_EXIT
from archkeel.exchange.core_binary import locate_core
from archkeel.exchange.core_binding import ProjectRoot
from archkeel.exchange.core_frame import CoreError, Status
from archkeel.exchange.native_scan import exchange


def _tree_identity(project: ProjectRoot, binary: Path) -> tuple[str, str, str]:
    payload = {
        "root": str(project.path.resolve()),
        "config": project.config,
        "config_optional": False,
        "discover_root": project.discover,
        "system": True,
        "discovery": False,
        "cache_root": str(project.path.resolve() / ".archkeel"),
    }
    stdout, code = exchange(str(binary), "check-identity", json.dumps(payload).encode())
    if code != 0:
        raise CoreError(f"archkeel-core check-identity failed ({code})")
    data = json.loads(stdout.decode())
    return (str(data["git_head"]), str(data["decision_key"]), str(data["evidence_key"]))


def _same_input(root: Path, name: str, digest: str) -> bool:
    try:
        with (root / name).open("rb") as stream:
            return hashlib.file_digest(stream, "sha256").hexdigest() == digest
    except OSError:
        return False


SHOWN = 10
NODE = ".archkeel.json"
# A system run names the tree by the root and one part configuration; the core finds the others.
SELF_CONFIG = "src/engine/archkeel.toml"
# The two rules that every run reports once besides the rules of the root contract.
BUILT_IN_RULES = ("FIXED-RUNTIME-LOAD", "WINDOWS-ACCEPTED")
STATUSES = tuple(status.value for status in Status)
# The exit code of each status.
EXIT_OF = {status.value: code for status, code in STATUS_EXIT.items()}


def one(text: object) -> str:
    """One line: a newline in a reason or a message must not start a line of the log."""
    return " ".join(str(text).splitlines())


def _parse_object(path: str, text: str) -> dict[str, Any]:
    try:
        found = json.loads(text)
    except ValueError as error:
        raise ValueError(f"{path} is empty or corrupt ({error})") from error
    if not isinstance(found, dict):
        raise ValueError(f"{path} is not a result object")
    return found


def read(path: str) -> dict[str, Any]:
    """The result object of a file; raise `ValueError` with the reason when it is none."""
    try:
        text = Path(path).read_text(encoding="utf-8")
    except OSError as error:
        raise ValueError(f"{path} is missing or unreadable ({error.strerror})") from error
    return _parse_object(path, text)


def rule_findings(frame: dict[str, Any], rules: list[str]) -> list[str]:
    """The rule rows, the violations and the counts of the one rule set of a frame."""
    label = ""
    rows = {rule: frame["rules"].get(rule) for rule in rules} if rules else {}
    if not rows or any(row is None for row in rows.values()):
        return [f"{label}the result has no rules, so it proves nothing"]
    try:
        statuses = {str(rule): str(row[1]) for rule, row in rows.items()}
    except (TypeError, IndexError, KeyError):
        return [f"{label}a rule row of the result has the wrong shape"]
    found = [
        f"{label}rule {rule} has the status {status}, not PASS, CONDITIONAL_PASS, FAIL or UNKNOWN"
        for rule, status in sorted(statuses.items())
        if status not in STATUSES
    ]
    found += [
        f"{label}rule {rule} is {status}"
        for rule, status in sorted(statuses.items())
        if status in STATUSES and status not in ACCEPTED_STATUSES
    ]
    details = {rule: group for rule, group in (frame.get("details") or {}).items() if rule in rows}
    listed = [
        f"{label}violation: {rule}: {one(row.get('source'))} -> {one(row.get('target'))}"
        for rule, group in sorted(details.items())
        for row in group
    ]
    found += listed[:SHOWN]
    if len(listed) > SHOWN:
        found.append(f"{label}and {len(listed) - SHOWN} more violations")
    counted = sum(int(n) for rule, n in (frame.get("violations") or {}).items() if rule in rows)
    if counted > len(listed):
        found.append(f"{label}the result counts {counted} violations and lists {len(listed)}")
    return found


def _refusal(result: dict[str, Any]) -> str | None:
    if refusal := result.get("refusal"):
        kind = refusal.get("kind") if isinstance(refusal, dict) else refusal
        message = refusal.get("message") if isinstance(refusal, dict) else ""
        return f"the result is a refusal: {kind}: {message}"
    return None


def problems(result: dict[str, Any]) -> list[str]:
    """Why the run is not a usable answer or is not accepted; empty when the gate is green.

    The result is the JSON of `archkeel report --json` (the frame is inside) or a frame that
    `--output` wrote. A system run is one evaluation: one rule set decides the whole contract tree,
    and the frame names each part in its coverage. FAIL, UNKNOWN or a violation of any rule fails
    the gate.
    """
    if reason := _refusal(result):
        return [reason]
    frame = result.get("frame", result)
    if not isinstance(frame, dict):
        return ["the result has no frame"]
    if (
        frame.get("protocol") != "archkeel-core-frame-2"
        or frame.get("mode") != "verification"
        or frame.get("outcome") != "completed"
        or not isinstance(frame.get("contract_digest"), str)
        or not frame["contract_digest"]
    ):
        return ["the result is not a completed verification"]
    rows = frame.get("rules")
    if not isinstance(rows, dict) or not rows:
        return ["the result has no rules, so it proves nothing"]
    found: list[str] = []
    status = frame.get("status")
    if status not in EXIT_OF:
        found.append(f"the frame has an invalid status: {status}")
    else:
        if status not in ACCEPTED_STATUSES:
            found.append(f"the frame status is {status}")
        if "status" in result and result["status"] != status:
            found.append(f"the result status {result['status']} differs from {status}")
        if ("frame" in result or "exit_code" in result) and result.get("exit_code") != EXIT_OF[
            status
        ]:
            found.append(f"exit code {result.get('exit_code')} differs from {EXIT_OF[status]}")
    for field in ("details", "violations"):
        for rule in sorted((frame.get(field) or {}).keys() - rows.keys()):
            found.append(f"{field} names rule {rule} without a rule row")
    coverage = frame.get("coverage")
    parts = (
        [row.get("part") for row in coverage if isinstance(row, dict)]
        if isinstance(coverage, list)
        else []
    )
    if not parts or not all(isinstance(part, str) and part for part in parts):
        return found + ["the result names no part in its coverage, so it proves nothing"]
    if len(parts) != len(set(parts)):
        found.append("the coverage names a part twice")
    files = ((frame.get("self_test") or {}).get("collect") or {}).get("contract_files")
    if not isinstance(files, dict) or files.get(NODE) != frame["contract_digest"]:
        found.append("the root contract node is not bound to the contract digest")
    for built_in in BUILT_IN_RULES:
        if built_in not in rows:
            found.append(f"the built-in rule {built_in} has no row")
    return found + rule_findings(frame, list(rows))


def counts(result: dict[str, Any]) -> str:
    frame: dict[str, Any] = result.get("frame", result) or {}
    tally = Counter(str(row[1]) for row in (frame.get("rules") or {}).values())
    gaps = len(frame.get("collection_gaps") or ()) + len(result.get("gaps") or ())
    violations = sum(len(group) for group in (frame.get("details") or {}).values())
    return (
        f"self-check: {tally['PASS']} rules PASS, {tally['CONDITIONAL_PASS']} CONDITIONAL PASS, "
        f"{tally['FAIL']} FAIL, {tally['UNKNOWN']} UNKNOWN; {gaps} gap records, "
        f"{violations} violations"
    )


def current_inputs(
    frame: dict[str, Any], root: Path, *, digests: Mapping[str, str] | None = None
) -> bool:
    """Check each published collection input against the current tree."""
    coverage = frame.get("coverage")
    if not isinstance(coverage, list) or not coverage:
        return False
    for row in coverage:
        if not isinstance(row, dict) or row.get("linked") is not True:
            return False
        snapshot = row.get("snapshot")
        if not isinstance(snapshot, dict) or not isinstance(snapshot.get("root"), str):
            return False
        source_root = Path(snapshot["root"]).resolve()
        if not source_root.is_relative_to(root):
            return False
        rel_root = source_root.relative_to(root)
        inputs = row.get("inputs")
        if not isinstance(inputs, list) or not inputs:
            return False
        for item in inputs:
            if not isinstance(item, dict):
                return False
            name, digest = item.get("path"), item.get("digest")
            if not isinstance(name, str) or not isinstance(digest, str):
                return False
            if (
                digests is not None
                and name
                and not name.startswith("/")
                and "\\" not in name
                and ".." not in name.split("/")
            ):
                key = (rel_root / name).as_posix() if rel_root != Path(".") else name
                if key in digests:
                    if digests[key] != digest:
                        return False
                    continue
            if not _same_input(source_root, name, digest):
                return False
    return True


def _matched_envelope(stdout_text: str, output: str) -> tuple[dict[str, Any], str] | None:
    """Match delivered frame bytes inside the CLI JSON envelope without parsing the frame twice."""
    try:
        saved_text = Path(output).read_text(encoding="utf-8")
    except OSError:
        return None
    stripped = saved_text.strip()
    if not (stripped.startswith("{") and stripped.endswith("}")):
        return None
    position = stdout_text.find(stripped)
    if position < 0:
        return None
    sentinel = f"__archkeel_frame_{secrets.token_hex(16)}__"
    if sentinel in stdout_text:
        return None
    envelope_text = (
        stdout_text[:position] + json.dumps(sentinel) + stdout_text[position + len(stripped) :]
    )
    try:
        envelope = json.loads(envelope_text)
    except ValueError:
        return None
    if isinstance(envelope, dict) and envelope.get("frame") == sentinel:
        return envelope, stripped
    return None


def main(argv: list[str]) -> int:
    if not argv:
        print("usage: self_check_gate.py <result.json> | --run <result.json> [--timings path]")
        return 2
    live = argv[0] == "--run"
    try:
        if live:
            if len(argv) not in (2, 4) or (len(argv) == 4 and argv[2] != "--timings"):
                raise ValueError("the live gate needs an output file and optional --timings path")
            output = argv[1]
            project = ProjectRoot.of(Path.cwd(), SELF_CONFIG)
            binary = locate_core()
            # One check-identity before and after checks Git state, binary, and every file.
            before = _tree_identity(project, binary)
            command = [
                "report",
                "--json",
                "--topology",
                "--system",
                "--root",
                str(project.path),
                "--config",
                SELF_CONFIG,
                "--output",
                output,
                "--format",
                "json",
            ]
            if len(argv) == 4:
                command.extend(argv[2:4])
            stream = io.StringIO()
            with redirect_stdout(stream):
                code = run(command)
            after = _tree_identity(project, binary)
            after_digests = None
            stdout_text = stream.getvalue()
            matched = _matched_envelope(stdout_text, output)
            if matched is not None:
                result: Any = matched[0]
            else:
                try:
                    result = json.loads(stdout_text)
                except ValueError:
                    result = None
            # A FAIL or UNKNOWN verdict is still a usable result.
            if code != 0 and not (isinstance(result, dict) and result.get("outcome") == "verdict"):
                reason = f"the verification command failed with exit {code}"
                if isinstance(result, dict) and (refusal := _refusal(result)):
                    reason += f" ({refusal})"
                raise ValueError(reason)
            if before != after:
                raise ValueError("the verification inputs changed during the run")
            if not isinstance(result, dict) or result.get("outcome") != "verdict":
                raise ValueError("the command did not complete verification and delivery")
            if matched is not None:
                saved = _parse_object(output, matched[1])
                result["frame"] = saved
            else:
                saved = read(output)
                if result.get("frame") != saved:
                    raise ValueError("the delivered frame differs from the verification response")
            frame_status = str(saved.get("status"))
            if code != EXIT_OF.get(frame_status):
                raise ValueError(f"the command exit {code} differs from the frame status")
            if not current_inputs(saved, project.path, digests=after_digests):
                raise ValueError("the verification inputs do not match the published evidence")
        else:
            if len(argv) != 1:
                raise ValueError("invalid historical inspection arguments")
            result = read(argv[0])
        found = problems(result)
        if not found:
            print(counts(result))
    except (ValueError, TypeError, AttributeError, OSError, CoreError) as error:
        found = [f"the self-check result is unusable: {one(error)}"]
    for line in found:
        print(f"FAIL {one(line)}")
    if found:
        print("self-check gate: RED (exit 1)")
        return 1
    if not live:
        print("self-check gate: HISTORICAL (not a current verification)")
        return 2
    print("self-check gate: GREEN")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
