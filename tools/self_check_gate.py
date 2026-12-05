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

import io
import json
import sys
from collections import Counter
from contextlib import redirect_stdout
from pathlib import Path
from typing import TYPE_CHECKING, Any

from archkeel.cli.core_binary import locate_core
from archkeel.cli.core_binding import ProjectRoot
from archkeel.cli.core_exit import ACCEPTED_STATUSES, STATUS_EXIT
from archkeel.cli.core_explorer_identity import _fingerprint
from archkeel.cli.core_frame import CoreError, Status
from archkeel.cli.core_only import run
from archkeel.explorer_verdict import _same_input

if TYPE_CHECKING or __package__:
    from tools.self_scan_cache import Uncovered, static_hash
else:
    from self_scan_cache import Uncovered, static_hash

SHOWN = 10
STATUSES = tuple(status.value for status in Status)
# The exit code of each status.
EXIT_OF = {status.value: code for status, code in STATUS_EXIT.items()}


def one(text: object) -> str:
    """One line: a newline in a reason or a message must not start a line of the log."""
    return " ".join(str(text).splitlines())


def read(path: str) -> dict[str, Any]:
    """The result object of a file; raise `ValueError` with the reason when it is none."""
    try:
        text = Path(path).read_text(encoding="utf-8")
    except OSError as error:
        raise ValueError(f"{path} is missing or unreadable ({error.strerror})") from error
    try:
        found = json.loads(text)
    except ValueError as error:
        raise ValueError(f"{path} is empty or corrupt ({error})") from error
    if not isinstance(found, dict):
        raise ValueError(f"{path} is not a result object")
    return found


def one_part(frame: dict[str, Any], rules: list[str], label: str) -> list[str]:
    """The rule rows, the violations and the counts of one set of rules of a frame."""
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


def problems(result: dict[str, Any], document: dict[str, Any] | None = None) -> list[str]:
    """Why the run is not a usable answer or is not accepted; empty when the gate is green.

    The result is the JSON of `archkeel report --json` (the frame is inside) or a frame that
    `--output` wrote. A frame of a system run holds its parts: each part is checked on its own
    rules, so FAIL, UNKNOWN or a violation of one part fails the gate.
    """
    if refusal := result.get("refusal"):
        kind = refusal.get("kind") if isinstance(refusal, dict) else refusal
        message = refusal.get("message") if isinstance(refusal, dict) else ""
        return [f"the result is a refusal: {kind}: {message}"]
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
    rows = frame.get("rules") if isinstance(frame, dict) else None
    if not isinstance(frame, dict) or not isinstance(rows, dict) or not rows:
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
    system = frame.get("system")
    if document is not None and not isinstance(system, dict):
        return found + ["the result has no system parts, so it proves nothing"]
    if isinstance(system, dict):
        parts = system.get("parts")
        if not isinstance(parts, list) or not parts:
            return found + ["the system result has no parts, so it proves nothing"]
        expected = document.get("parts") if document else None
        if not isinstance(expected, list) or not expected:
            return found + ["the system document has no parts, so it proves nothing"]
        if [(p.get("id"), p.get("config")) for p in parts] != [
            (p.get("id"), p.get("config")) for p in expected
        ]:
            found.append("the system parts differ from the system document")
        assigned: set[str] = set()
        for part in parts:
            rules = part.get("rules") if isinstance(part, dict) else None
            found += one_part(frame, rules or [], f"{part.get('id')}: " if rules else "part: ")
            assigned.update(rules or [])
        for rule in sorted(rows.keys() - assigned):
            found.append(f"rule {rule} has no system part")
        return found
    found += one_part(frame, list(rows), "")
    return found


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


def current_inputs(frame: dict[str, Any], root: Path) -> bool:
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
        inputs = row.get("inputs")
        if not isinstance(inputs, list) or not inputs:
            return False
        for item in inputs:
            if not isinstance(item, dict):
                return False
            name, digest = item.get("path"), item.get("digest")
            if not isinstance(name, str) or not isinstance(digest, str):
                return False
            if not _same_input(source_root, name, digest):
                return False
    return True


def main(argv: list[str]) -> int:
    if not argv:
        print(
            "usage: self_check_gate.py <result.json> [system.json] | "
            "--run <result.json> <system.json> [--timings path]"
        )
        return 2
    live = argv[0] == "--run"
    document: dict[str, Any] | None
    try:
        if live:
            if len(argv) not in (3, 5) or (len(argv) == 5 and argv[3] != "--timings"):
                raise ValueError("the live gate needs an output and system document")
            output, system = argv[1:3]
            project = ProjectRoot.of(None, system)
            binary = locate_core()
            before = (_fingerprint(project, binary)[0], static_hash(project.path))
            command = [
                "report",
                "--json",
                "--topology",
                "--config",
                system,
                "--output",
                output,
                "--format",
                "json",
            ]
            if len(argv) == 5:
                command.extend(argv[3:5])
            stream = io.StringIO()
            with redirect_stdout(stream):
                code = run(command)
            after = (_fingerprint(project, binary)[0], static_hash(project.path))
            if code != 0:
                raise ValueError(f"the verification command failed with exit {code}")
            if before != after:
                raise ValueError("the verification inputs changed during the run")
            result = json.loads(stream.getvalue())
            if not isinstance(result, dict) or result.get("outcome") != "verdict":
                raise ValueError("the command did not complete verification and delivery")
            saved = read(output)
            if result.get("frame") != saved:
                raise ValueError("the delivered frame differs from the verification response")
            if not current_inputs(saved, project.path):
                raise ValueError("the verification inputs do not match the published evidence")
            document = read(system)
        else:
            if len(argv) not in (1, 2):
                raise ValueError("invalid historical inspection arguments")
            result = read(argv[0])
            frame = result.get("frame", result)
            document = (
                read(argv[1] if len(argv) == 2 else "docs/architecture/architecture-system.json")
                if isinstance(frame, dict)
                and frame.get("rules")
                and (len(argv) == 2 or isinstance(frame.get("system"), dict))
                else None
            )
        found = problems(result, document)
        if not found:
            print(counts(result))
    except (ValueError, TypeError, AttributeError, OSError, Uncovered, CoreError) as error:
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
