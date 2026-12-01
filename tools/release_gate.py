# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Apply the final release condition to bound core decisions."""

import json
import tomllib
from collections import defaultdict
from dataclasses import asdict, dataclass
from enum import StrEnum
from hashlib import sha256
from pathlib import Path

from archkeel.cli.core_exit import EXIT_TABLE
from archkeel.cli.core_frame import CoreError, GapKind, RuleStatus, read_frame
from archkeel.cli.core_frame import Status as CoreStatus
from tools.release_compare import WINDOW_INVENTORY_KIND, Comparison, Snapshot, Status
from tools.release_inputs import (
    Object,
    array,
    committed_file,
    digest,
    loads,
    obj,
    optional_text,
    require,
    text,
)
from tools.release_windows import WindowState


class Code(StrEnum):
    REFUSAL = "refusal"
    RULE_FAIL = "rule_fail"
    DOOR_UNDECIDED = "door_undecided"
    SCOPE_UNDECIDED = "scope_undecided"
    UNSUPPORTED = "unsupported"
    NEW_WINDOW = "new_window"
    REQUIRED_RULE_REMOVED = "required_rule_removed"
    REQUIRED_RULE_CHANGED = "required_rule_changed"
    UNAPPROVED = "unapproved"
    STALE_APPROVAL = "stale_approval"
    WIDENED_CLAIM_UNAPPROVED = "widened_claim_unapproved"


@dataclass(frozen=True)
class FramePin:
    name: str
    revision: str
    configuration: str
    configs: dict[str, str]
    contracts: dict[str, str]
    roots: dict[str, tuple[str, ...]]
    entrypoints: dict[str, str]
    launch: tuple[str, ...]
    toolchain: dict[str, str]


@dataclass(frozen=True)
class FrameTarget:
    name: str
    root: Path
    revision: str
    trusted_base: str
    config: str
    allow_build: bool


def pin_frame(
    target: FrameTarget,
    checkout: Path,
    snapshot: Snapshot,
    toolchain: dict[str, str],
) -> FramePin:
    project = committed_file(checkout, "pyproject.toml")
    scripts = obj(obj(tomllib.loads(project.decode())["project"]).get("scripts", {}))
    configs = {part.configuration for part in snapshot.parts} | {target.config, "pyproject.toml"}
    return FramePin(
        target.name,
        snapshot.revision,
        target.config,
        {name: sha256(committed_file(checkout, name)).hexdigest() for name in sorted(configs)},
        snapshot.contracts,
        {
            part.configuration: tuple(map(text, array(part.scan["roots"])))
            for part in snapshot.parts
        },
        {name: text(value) for name, value in scripts.items()},
        (
            "python",
            "-m",
            "archkeel.cli",
            "report",
            "--root",
            ".",
            "--config",
            target.config,
            "--json",
            "--topology",
        ),
        toolchain,
    )


@dataclass(frozen=True)
class Approval:
    digest: str
    author: str
    reviewer: str

    @classmethod
    def read(cls, raw: object) -> "Approval":
        row = obj(raw)
        return cls(
            text(row["digest"]),
            text(text(row["author"]).strip()),
            text(text(row["reviewer"]).strip()),
        )

    def matches(self, expected: str) -> bool:
        return (
            self.digest == expected
            and self.author.strip().casefold() != self.reviewer.strip().casefold()
        )


@dataclass(frozen=True)
class ApprovalRequired:
    id: str
    digest: str
    rules: tuple[str, ...]
    premise_id: str


@dataclass(frozen=True)
class Blocker:
    code: Code
    rule: str
    diagnosis: str
    subject: str
    detail: str
    file: str | None = None
    line: int | None = None


FRAME = "(frame)"
REFUSAL_GAPS = {
    GapKind.COLLECT,
    GapKind.CONTRACT_REFUSED,
    GapKind.REPLY_ABSENT,
    GapKind.REPLY_REFUSED,
    GapKind.REPORT,
    GapKind.SECTION,
}


def read_scan_result(stdout: str, returncode: int) -> Object:
    result = obj(loads(stdout))
    require(
        returncode in EXIT_TABLE
        and type(result.get("exit_code")) is int
        and result["exit_code"] == returncode,
        f"scan process exit {returncode} differs from a valid envelope exit",
    )
    return result


def scan_blockers(result: Object, *, base: bool) -> tuple[Blocker, ...]:
    """Read the closed core protocol and keep each blocker outside the rule inventory."""
    require(
        result.get("outcome") == "verdict" and not ({"refusal", "refusals"} & result.keys()),
        f"scan refused: {result.get('refusals', result.get('refusal', result.get('outcome')))}",
    )
    frame = obj(result["frame"])
    try:
        core = read_frame(json.dumps(frame).encode(), None, scan=True, require_protocol=True)
    except CoreError as error:
        raise ValueError(str(error)) from error
    require(core.baseline is None, "release scans must not use a baseline")
    verify_inventory(frame)
    # The frame reader binds gaps to unsupported.rules and also reads section and scan refusals.
    found = [
        Blocker(
            Code.REFUSAL if gap.kind in REFUSAL_GAPS else Code.UNSUPPORTED,
            FRAME,
            gap.kind,
            gap.subject,
            gap.reason,
        )
        for gap in core.gaps
    ]
    found.extend(
        Blocker(
            Code.REFUSAL, FRAME, Code.REFUSAL, path, "The core did not read an inside contract."
        )
        for path in core.missing
    )
    if base and (refusal := next((row for row in found if row.code == Code.REFUSAL), None)):
        raise ValueError(f"trusted base refused: {refusal.subject}: {refusal.detail}")
    system = obj(frame["system"]) if "system" in frame else {}
    if system.get("scope_complete", core.complete_scope) is not True:
        found.append(Blocker(Code.SCOPE_UNDECIDED, FRAME, Code.SCOPE_UNDECIDED, FRAME, core.scope))
    for raw in array(system.get("parts", [])):
        part = obj(raw)
        name, status = text(part["id"]), CoreStatus(text(part["status"]))
        decided = {core.rules[id_].status for id_ in map(text, array(part["rules"]))}
        if status == CoreStatus.FAIL and RuleStatus.FAIL not in decided:
            found.append(Blocker(Code.RULE_FAIL, FRAME, Code.RULE_FAIL, name, "The part failed."))
        elif status == CoreStatus.UNKNOWN and RuleStatus.UNKNOWN not in decided and not core.gaps:
            found.append(
                Blocker(
                    Code.SCOPE_UNDECIDED,
                    FRAME,
                    Code.SCOPE_UNDECIDED,
                    name,
                    "The part is undecided.",
                )
            )
    return tuple(found)


def _claim_id(frame: str, part: str, id_: str, kind: str) -> str:
    return f"{frame}/claim/{part}/{kind}/{id_}"


def requirements(pin: FramePin, snapshot: Snapshot) -> tuple[ApprovalRequired, ...]:
    """List every claim and premise that an independent code owner must approve."""
    result: dict[str, tuple[object, set[str], str]] = {}
    for (part, _, id_), claim in snapshot.claims.items():
        result[_claim_id(pin.name, part, id_, claim.kind)] = claim.content, set(claim.rules), id_
    for rule, raw in obj(snapshot.frame.get("premises", {})).items():
        for found in array(raw):
            row = obj(found)
            subject = text(row["subject"])
            id_ = f"{pin.name}/premise/{text(row['kind'])}/{subject}/{digest(row)}"
            result.setdefault(id_, (row, set(), subject))[1].add(rule)
    for inventory, raw in obj(snapshot.frame.get("windows", {})).items():
        for found in array(raw):
            row = obj(found)
            if "approval" in row:
                decision = obj(row["approval"])
                subject = text(decision["premise_id"])
                id_ = f"{pin.name}/window_approval/{subject}/{digest(decision)}"
                key = text(row["id"])
                reading = snapshot.windows[inventory, key].rules
                result.setdefault(id_, (decision, set(), subject))[1].update(reading)
    scope = optional_text(snapshot.frame.get("premise"))
    if scope:
        result[f"{pin.name}/scope"] = scope, {FRAME}, "scope"
    bound = asdict(pin)
    return tuple(
        ApprovalRequired(
            id_,
            digest({"input": bound, "claim": content}),
            tuple(sorted(rules)) or (FRAME,),
            subject,
        )
        for id_, (content, rules, subject) in sorted(result.items())
    )


def verify_inventory(frame: Object) -> None:
    """Bind all window rows to the core's independent coverage count for each part."""
    windows = obj(frame["windows"])
    require("window_inventory" in frame, "window inventory coverage is missing")
    coverage = obj(frame["window_inventory"])
    require(bool(windows) and coverage.keys() == windows.keys(), "window inventories differ")
    for id_, rows in windows.items():
        receipt = obj(coverage[id_])
        count = receipt["count"]
        require(receipt["complete"] is True, f"window inventory incomplete: {id_}")
        require(type(count) is int and count == len(array(rows)), f"window count differs: {id_}")


def frame_evidence(pin: FramePin, snapshot: Snapshot) -> Object:
    """Keep the core's status, open findings, and approval requirements in the report."""
    required = requirements(pin, snapshot)
    windows = [asdict(row) for row in snapshot.windows.values() if row.state == WindowState.OPEN]
    return {
        "status": snapshot.frame["status"],
        "scope": snapshot.frame["scope"],
        "open_window_count": len(windows),
        "open_windows": windows,
        "window_inventory": snapshot.frame.get("window_inventory"),
        "unsupported": snapshot.frame["unsupported"],
        "premise_ids": sorted({row.premise_id for row in required}),
        "approval_requirements": [asdict(row) for row in required],
    }


def blockers(
    pin: FramePin,
    snapshot: Snapshot,
    comparison: Comparison,
    approvals: dict[str, Approval],
    scan_findings: tuple[Blocker, ...] = (),
) -> tuple[Blocker, ...]:
    frame = snapshot.frame
    explained = obj(frame.get("explained", {}))
    unknown = obj(frame.get("unknown_kinds", {}))
    open_inventories = {
        window.inventory for window in snapshot.windows.values() if window.state == WindowState.OPEN
    }
    inventory_unknown = False
    result = list(scan_findings)
    for id_, rule in snapshot.rules.items():
        if rule.status == Status.UNKNOWN or (
            rule.status == Status.DECLARATION and rule.definition is None
        ):
            code = Code.DOOR_UNDECIDED
            if rule.kind == WINDOW_INVENTORY_KIND:
                if rule.status == Status.UNKNOWN and id_ in open_inventories:
                    inventory_unknown = True
                    continue
                code = Code.REFUSAL
            diagnosis = optional_text(unknown.get(id_)) or code
            detail = optional_text(explained.get(id_)) or "The core has no decision for this rule."
            result.append(Blocker(code, id_, diagnosis, id_, detail))
        if rule.status == Status.FAIL:
            detail = optional_text(explained.get(id_)) or "The core reports a violation."
            result.append(Blocker(Code.RULE_FAIL, id_, Code.RULE_FAIL, id_, detail))
    status = Status(text(frame["status"]))
    if status == Status.FAIL and not any(row.code == Code.RULE_FAIL for row in result):
        result.append(
            Blocker(Code.RULE_FAIL, FRAME, Code.RULE_FAIL, FRAME, "The core reports FAIL.")
        )
    # Only a bound inventory can explain an otherwise unaccounted UNKNOWN.
    elif status == Status.UNKNOWN and not result and not inventory_unknown:
        result.append(
            Blocker(Code.SCOPE_UNDECIDED, FRAME, Code.SCOPE_UNDECIDED, FRAME, text(frame["scope"]))
        )
    for change in comparison.rules:
        if change.before is None:
            continue
        if change.after is None:
            code = Code.REQUIRED_RULE_REMOVED
        elif (change.before.kind, change.before.definition) != (
            change.after.kind,
            change.after.definition,
        ):
            code = Code.REQUIRED_RULE_CHANGED
        else:
            continue
        result.append(Blocker(code, change.id, code, change.id, "The trusted base pins this rule."))
    for window in comparison.new_windows:
        if window.state != WindowState.OPEN:
            continue
        for rule_id in window.rules:
            result.append(
                Blocker(
                    Code.NEW_WINDOW,
                    rule_id,
                    window.diagnosis or window.state,
                    window.id,
                    window.cause,
                    window.file,
                    window.line,
                )
            )
    widened = {
        _claim_id(pin.name, change.part, change.id, change.after.kind)
        for change in comparison.claims
        if change.after is not None and change.expanded_fields
    }
    for wanted in requirements(pin, snapshot):
        found = approvals.get(wanted.id)
        if found is not None and found.matches(wanted.digest):
            continue
        if wanted.id in widened:
            code = Code.WIDENED_CLAIM_UNAPPROVED
        else:
            code = Code.UNAPPROVED if found is None else Code.STALE_APPROVAL
        for rule_id in wanted.rules:
            result.append(
                Blocker(
                    code, rule_id, code, wanted.id, "A current independent approval is required."
                )
            )
    return tuple(result)


def group(rows: tuple[Blocker, ...]) -> dict[str, dict[str, list[Blocker]]]:
    """Index the release backlog by reading rule and diagnosis."""
    result: dict[str, dict[str, list[Blocker]]] = defaultdict(dict)
    for item in rows:
        result[item.rule].setdefault(item.diagnosis, []).append(item)
    return dict(result)
