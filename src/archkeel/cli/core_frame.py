# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Read one core frame into typed values and fail closed (AD-390, AD-422).

Reject unknown fields or words, inconsistent rows, repeated keys, extra frames and wrong exits.
The core decides scope and verdicts. Refuse malformed frames with `CoreError`, never fallback.
"""

from __future__ import annotations

import json
import re
from collections.abc import Callable, Mapping
from dataclasses import dataclass, field
from enum import StrEnum
from functools import wraps
from typing import Final, ParamSpec, TypeVar

from .core_binding import bind_coverage, bind_request, read_premise
from .core_evidence import (
    CollectionGap,
    Location,
    ViolationDetail,
    Window,
    check_access_locations,
    check_inventory,
    check_rows,
    read_collection_gaps,
    read_details,
    read_locations,
    read_pattern_counts,
    read_window_links,
    read_windows,
)
from .core_explain import Explain, read_explain
from .core_frame_gaps import PROBLEM_KINDS, _gaps, _require_completed, _word
from .core_frame_gaps import read_refusal as read_refusal
from .core_json import CoreError as CoreError
from .core_json import (
    CoreExecutionError,
    CoreExit,
    as_count,
    as_object,
    as_text,
    as_texts,
    check_measures,
)
from .core_json import Gap as Gap
from .core_json import GapKind as GapKind
from .core_json import as_text_list as _as_text_list
from .core_json import unique_fields as _unique
from .core_schema import frame_variants
from .core_topology import Topology, frame_topology, require_topology
from .core_trojan_horses import (
    Premises,
    TrojanHorseRow,
    pass_qualifiers,
    read_premises,
    read_trojan_horses,
)


class Status(StrEnum):
    """The verdict of a run or a rule."""

    PASS = "PASS"
    CONDITIONAL_PASS = "CONDITIONAL_PASS"
    FAIL = "FAIL"
    UNKNOWN = "UNKNOWN"

    @property
    def word(self) -> str:
        """The word that a person reads: CONDITIONAL PASS."""
        return self.value.replace("_", " ")


if set(frame_variants("Conformity")) != {status.value for status in Status}:
    raise CoreError("the frame schema and the shell verdict words differ")

RuleStatus = Status


class RefusalKind(StrEnum):
    """The closed set of reasons for which the shell refuses to give a verdict."""

    CORE_ERROR = "core_error"
    COLLECTION_REFUSED = "collection_refused"
    REQUEST_MISMATCH = "request_mismatch"
    INVALID_INPUT = "invalid_input"
    # AD-432: ArchKeel 5.0 does not serve the command or option yet; nothing ran.
    NOT_ON_THIS_LINE = "not_on_this_development_line"
    CORE_BINARY_NOT_FOUND = "core_binary_not_found"
    IO_ERROR = "io_error"
    INTERNAL_ERROR = "internal_error"
    # AD-735: the typed refusal of the core for an input over its parse work limit.
    PARSE_WORK_LIMIT = "parse_work_limit"


class CoreCommand(StrEnum):
    """Each registered command, including commands that this line still refuses."""

    VALIDATE = "validate"
    REPORT = "report"
    RULES = "rules"
    SKILL = "skill"
    CHECK = "check"
    EXPLORE = "explore"
    INIT = "init"
    STUDIO = "studio"


class CheckKind(StrEnum):
    """The kinds of check that a run states as active."""

    LOCK = "accepted lock authentication"
    RATCHETS = "measurement ratchets"
    GUARDRAILS = "architecture guardrails"
    SELECTED_CHANGES = "selected changes and empty declaration"
    GIT = "Git order and accepted policy checks"
    HOST = "host publication order"


class _UnknownKind(StrEnum):
    """The closed set of causes of an UNKNOWN rule."""

    SCOPE_INCOMPLETE = "scope_incomplete"
    NO_RECEIPT = "no_receipt"
    UNDECIDED = "undecided"
    OWNERSHIP_BLOCKER = "ownership_blocker"
    NO_DECIDED_RULE = "no_decided_rule"


class _FrameProtocol(StrEnum):
    """The one protocol word of a core frame that this shell reads."""

    FRAME = "archkeel-core-frame-2"


FRAME_PROTOCOL: Final = _FrameProtocol.FRAME
_FORBIDDEN_CONSTRUCT: Final = "forbidden_construct"
_UML_TARGET: Final = "uml_target"
_WINDOWS_ACCEPTED: Final = "windows_accepted"


@dataclass(frozen=True, slots=True)
class _RuleVerdict:
    """The kind and the status of one rule row."""

    kind: str
    status: RuleStatus


def _measures_state(frame: Mapping[str, object]) -> str | None:
    """The state word of the call measures: `NOT_MEASURED` for a joined run, else none."""
    state = frame.get("measures_state")
    if state is None:
        return None
    if state != "NOT_MEASURED":
        raise CoreError(f"the core frame field measures_state has the unknown word {state!r}")
    return "NOT_MEASURED"


@dataclass(frozen=True, slots=True)
class CoreFrame:
    """The validated document and its typed verdict and evidence."""

    document: Mapping[str, object] = field(repr=False, compare=False)
    engine: str
    status: Status
    scope: str
    rules: Mapping[str, _RuleVerdict]
    violations: Mapping[str, int]
    explained: Mapping[str, str]
    beyond: Mapping[str, str]
    gaps: tuple[Gap, ...]
    # The inside contracts that the core asks the shell to send (AD-379).
    missing: tuple[str, ...]
    # AD-406: the JSON text of the collection request that the core derived for a scan request.
    derived: str | None = None
    details: Mapping[str, tuple[ViolationDetail, ...]] = field(default_factory=dict)
    locations: Mapping[str, Location] = field(default_factory=dict)
    unknown_kinds: Mapping[str, _UnknownKind] = field(default_factory=dict)
    collection_gaps: tuple[CollectionGap, ...] = ()
    topology: Topology | None = None
    explain: Explain | None = None
    # The call-resolution counts of the core, or `None` when it did not measure (#1327).
    measures: Mapping[str, int] | None = None
    # `NOT_MEASURED` when the run joins several parts: the counts of one part do not state a system.
    measures_state: str | None = None
    # AD-540: the one assumption that the collector states for its proofs, when it states one.
    premise: str | None = None
    excluded_sources: tuple[str, ...] = ()
    # AD-664, AD-764: the applied trojan horse declarations; each PASS under a premise, and its
    # words.
    trojan_horses: tuple[TrojanHorseRow, ...] = ()
    premises: Premises = Premises({}, None)
    windows: Mapping[str, tuple[Window, ...]] = field(default_factory=dict)
    window_findings: Mapping[str, tuple[Window, ...]] = field(default_factory=dict)
    window_links: Mapping[str, tuple[str, ...]] = field(default_factory=dict)
    pattern_counts: Mapping[str, Mapping[str, tuple[int, int]]] = field(default_factory=dict)

    @property
    def code_digest(self) -> str:
        """The code digest of the core that wrote the frame."""

        return self.engine.removeprefix("archkeel-core ")


def _document(stdout: bytes, scan: bool) -> tuple[dict[str, object], Mapping[str, object]]:
    """The one JSON object of the output. A second document, trailing text and a repeated key are
    refused."""
    try:
        text = stdout.decode("utf-8").strip()
        value, end = json.JSONDecoder(object_pairs_hook=_unique).raw_decode(text)
    except (UnicodeDecodeError, ValueError, RecursionError) as error:
        raise CoreError(f"the core frame is not JSON: {error}") from error
    if text[end:].strip():
        raise CoreError("the core wrote more than one frame")
    response = as_object(value, "response")
    if scan:
        if response.keys() - {"frame"} or "frame" not in response:
            raise CoreError("the core response has invalid fields")
        found = as_object(response["frame"], "frame")
    else:
        found = response
    return found, response


class _Origin(StrEnum):
    DECLARED = "declared"
    BUILT_IN = "built_in"


def _check_verification(
    frame: Mapping[str, object],
    status: Status,
    rules: Mapping[str, _RuleVerdict],
    explain: Explain | None,
) -> None:
    """Check both wire projections of the same native publication."""
    published = frame.get("verification")
    if not isinstance(published, Mapping):
        raise CoreError("the completed core frame has no verification result")
    if _word(Status, published.get("status"), "verification.status") is not status:
        raise CoreError("the core frame and verification result have different statuses")
    test = as_object(frame["self_test"], "self_test")
    contract = as_object(test["contract"], "self_test.contract")
    declared = as_texts(contract.get("rules"), "self_test.contract.rules")
    # Core counts the single UML declaration separately from the contract rule list (AD-470).
    targets = {rule for rule, row in rules.items() if row.kind == _UML_TARGET}
    builtins = explain.rules.keys() - declared.keys() if explain else set()
    expected = declared.keys() | builtins
    # A named contract gap has no evaluated row. It cannot explain a passing scan.
    if status in {Status.FAIL, Status.UNKNOWN}:
        unsupported = as_object(frame["unsupported"], "unsupported")
        named = unsupported.get("rules")
        if isinstance(named, dict):
            # A held UML target has only its stable Core ID, no rule kind (AD-470).
            targets.update(
                key
                for key in named.keys() - expected
                if re.fullmatch(r"UML-TARGET-[0-9a-f]{16}", key)
            )
            expected -= named.keys()
    if len(targets) > 1:
        raise CoreError("the core frame repeats the UML target")
    if expected != rules.keys() - targets:
        raise CoreError(f"the core rule IDs differ: {sorted(expected ^ (rules.keys() - targets))}")
    rows = published.get("rules")
    if not isinstance(rows, list):
        raise CoreError("the verification result has no rule rows")
    projected: dict[str, _RuleVerdict] = {}
    for value in rows:
        row = as_object(value, "verification.rules")
        rule = as_text(row.get("id"), "verification.rules.id")
        if rule in projected:
            raise CoreError(f"the verification result repeats rule {rule}")
        origin = _word(_Origin, row.get("origin"), "verification.rules.origin")
        if (origin is _Origin.BUILT_IN) != (rule in builtins):
            raise CoreError(f"the verification rule origin differs for {rule}")
        projected[rule] = _RuleVerdict(
            as_text(row.get("kind"), "verification.rules.kind"),
            _word(Status, row.get("status"), "verification.rules.status"),
        )
    if projected != rules:
        raise CoreError("the core frame and verification result have different rules")
    for field_name, total in (
        ("declared_rules_count", len(declared) + len(targets)),
        ("builtin_checks_count", len(builtins)),
        ("evaluated_rules_count", len(rules)),
    ):
        if as_count(published.get(field_name), field_name) != total:
            raise CoreError(f"verification.{field_name} differs from the rule IDs")
    counts = as_object(published.get("counts"), "verification.counts")
    if any(
        as_count(counts.get(word.value), "verification.counts")
        != sum(row.status is word for row in rules.values())
        for word in Status
    ):
        raise CoreError("the verification rule counts differ from the rule rows")
    for name, count in (
        ("findings", published.get("findings_count")),
        ("gaps", published.get("gaps_count")),
        ("unknown", counts[Status.UNKNOWN]),
    ):
        items = published.get(name)
        if not isinstance(items, list) or len(items) != as_count(count, name):
            raise CoreError(f"verification.{name} differs from its published count")
    if status is not Status.FAIL and (
        published.get("findings_count") != 0 or published.get("findings") != []
    ):
        raise CoreError("the verification result has findings without a FAIL verdict")
    if status in {Status.PASS, Status.CONDITIONAL_PASS} and published.get("unknown") != []:
        raise CoreError("the verification result has UNKNOWN evidence for a passing verdict")


_Args = ParamSpec("_Args")
_Read = TypeVar("_Read")


def _fail_closed(read: Callable[_Args, _Read]) -> Callable[_Args, _Read]:
    """A frame without a field that a reader needs is a refusal, never a raw `KeyError`."""

    @wraps(read)
    def guarded(*args: _Args.args, **kwargs: _Args.kwargs) -> _Read:
        try:
            return read(*args, **kwargs)
        except KeyError as error:
            raise CoreError(f"the core frame has no field {error}") from error

    return guarded


@_fail_closed
def read_discovery(
    stdout: bytes, exit_code: int, request: Mapping[str, object]
) -> Mapping[str, object]:
    """Read a Discovery response without creating an architecture verdict."""
    if exit_code not in (CoreExit.DECIDED, CoreExit.NAMES_A_GAP) or not stdout:
        scope = f"Discovery in {request['root']}" if "root" in request else "Discovery"
        raise CoreExecutionError(exit_code, scope)
    frame, _ = _document(stdout, True)
    if frame.get("mode") != "discovery":
        raise CoreError("the core frame mode differs from the request")
    _require_completed(frame)
    coverage_rows = frame["coverage"]
    if not isinstance(coverage_rows, list):
        raise CoreError("the Discovery frame has invalid coverage")
    for row in coverage_rows:
        coverage = as_object(row, "coverage")
        snapshot = as_object(coverage["snapshot"], "coverage.snapshot")
        for key in ("root", "git_head", "dirty"):
            if snapshot.get(key) != request.get(key):
                raise CoreError(f"the Discovery snapshot has another {key}")
    return frame


def _rules(frame: Mapping[str, object]) -> dict[str, _RuleVerdict]:
    rules: dict[str, _RuleVerdict] = {}
    for rule, pair in as_object(frame["rules"], "rules").items():
        if not isinstance(pair, list) or len(pair) != 2:
            raise CoreError(f"the core frame rule {rule} is not a kind and a status")
        kind = as_text(pair[0], f"rules.{rule}")
        rules[rule] = _RuleVerdict(kind, _word(RuleStatus, pair[1], f"rules.{rule}"))
    return rules


def _explained(
    rules: Mapping[str, _RuleVerdict], violations: Mapping[str, int], explained: Mapping[str, str]
) -> None:
    """Each status has its explaining row and each row its rule (AD-361 point 5)."""
    for rule in (*violations, *explained):
        if rule not in rules:
            raise CoreError(f"the core frame explains the rule {rule}, which has no status")
    for rule, verdict in rules.items():
        count = violations.get(rule, 0)
        reason = bool(explained.get(rule))
        fits = {
            RuleStatus.FAIL: count > 0 and not reason,
            RuleStatus.UNKNOWN: count == 0 and reason,
            RuleStatus.PASS: count == 0 and not reason,
            RuleStatus.CONDITIONAL_PASS: count == 0 and not reason,
        }[verdict.status]
        if not fits:
            raise CoreError(f"the core frame rule {rule} is {verdict.status} without its row")


@_fail_closed
def read_frame(
    stdout: bytes,
    exit_code: int | None,
    *,
    scan: bool = False,
    require_protocol: bool = False,
    request: Mapping[str, object] | None = None,
    started_ns: int | None = None,
) -> CoreFrame:
    """Read one frame. A saved verdict envelope does not carry the native exit code."""
    if exit_code is not None and (
        exit_code not in (CoreExit.DECIDED, CoreExit.NAMES_A_GAP)
        or (exit_code == CoreExit.NAMES_A_GAP and not stdout)
    ):
        raise CoreExecutionError(exit_code, "Verification")
    frame, _ = _document(stdout, scan)
    if scan and request is not None and frame.get("mode") != request.get("mode"):
        raise CoreError("the core frame mode differs from the request")
    _require_completed(frame)
    if frame.get("mode") != "verification":
        raise CoreError("the core did not complete verification")
    require_topology(frame, request)
    default_protocol = None if require_protocol else FRAME_PROTOCOL
    _word(_FrameProtocol, frame.get("protocol", default_protocol), "protocol")
    status = _word(Status, frame["status"], "status")
    rules = _rules(frame)
    counts = as_object(frame["violations"], "violations")
    violations = {rule: as_count(count, f"violations.{rule}") for rule, count in counts.items()}
    explain = read_explain(frame["explain"], violations) if "explain" in frame else None
    _check_verification(frame, status, rules, explain)
    explained = as_texts(frame["explained"], "explained")
    _explained(rules, violations, explained)
    details = read_details(frame.get("details", {}))
    locations = read_locations(frame.get("locations", {}))
    check_access_locations(frame.get("verification"), locations)
    unknown_kinds = {
        rule: _word(_UnknownKind, kind, "unknown_kinds")
        for rule, kind in as_object(frame.get("unknown_kinds", {}), "unknown_kinds").items()
    }
    check_rows(require_protocol, unknown_kinds, explained, violations, details)
    as_object(frame["sections"], "sections")
    measures = check_measures(frame.get("measures"))
    gaps, missing, derived = _gaps(frame, scan)
    if missing or any(gap.kind in PROBLEM_KINDS for gap in gaps):
        raise CoreError("the completed core frame contains a refused input")
    if request is not None and derived is not None:
        bind_request(frame, request, derived, started_ns)
    if scan:
        bind_coverage(frame, request)
    by_status = {
        wanted: {rule for rule, verdict in rules.items() if verdict.status is wanted}
        for wanted in (RuleStatus.PASS, RuleStatus.CONDITIONAL_PASS)
    }
    conditional = by_status[RuleStatus.CONDITIONAL_PASS]
    beyond = pass_qualifiers(frame, by_status[RuleStatus.PASS] | conditional)
    passes = status in {Status.PASS, Status.CONDITIONAL_PASS}
    engine = as_text(frame["engine"], "engine")
    if passes and not rules:
        raise CoreError(f"the core frame is {status.word} with zero rules")
    # A run PASS needs each row PASS (AD-390, review S1). A CONDITIONAL PASS run has the same rows
    # and at least one CONDITIONAL PASS row (AD-2260 rule 9). Scope completeness is eval's decision.
    verdicts = {verdict.status for verdict in rules.values()}
    if status is not Status.FAIL and RuleStatus.FAIL in verdicts:
        raise CoreError("the core frame has a FAIL rule but is not FAIL")
    allowed = {RuleStatus.PASS}
    if status is Status.CONDITIONAL_PASS:
        allowed.add(RuleStatus.CONDITIONAL_PASS)
    if passes and not verdicts <= allowed:
        raise CoreError(f"the core frame is {status.word} with a rule that is not a pass")
    if passes and not verdicts & {RuleStatus.PASS, RuleStatus.CONDITIONAL_PASS}:
        raise CoreError(f"the core frame is {status.word} without a PASS rule")
    if status is Status.CONDITIONAL_PASS and not conditional:
        raise CoreError("the core frame is CONDITIONAL PASS without a CONDITIONAL PASS rule")
    if status is Status.PASS and conditional:
        raise CoreError("the core frame is PASS with a CONDITIONAL PASS rule")
    named = bool(gaps or missing)
    if exit_code is not None and named != (exit_code == CoreExit.NAMES_A_GAP):
        raise CoreError(f"the core exits with {exit_code} for a frame that names {len(gaps)} parts")
    allow_open = {
        rule: row.kind == _WINDOWS_ACCEPTED
        or row.status not in {RuleStatus.PASS, RuleStatus.CONDITIONAL_PASS}
        for rule, row in rules.items()
    }
    findings, windows = read_windows(frame.get("windows", {}), allow_open)
    check_inventory(
        frame,
        findings,
        {
            rule
            for rule, row in rules.items()
            if row.kind == _WINDOWS_ACCEPTED and row.status is not Status.UNKNOWN
        },
        by_status[Status.PASS] | conditional,
        violations,
    )
    return CoreFrame(
        document=frame,
        engine=engine,
        status=status,
        scope=as_text(frame["scope"], "scope"),
        rules=rules,
        violations=violations,
        explained=explained,
        beyond=beyond,
        gaps=gaps,
        missing=missing,
        derived=derived,
        details=details,
        locations=locations,
        unknown_kinds=unknown_kinds,
        collection_gaps=read_collection_gaps(frame.get("collection_gaps", [])),
        topology=frame_topology(frame, rules),
        explain=explain,
        measures=measures,
        measures_state=_measures_state(frame),
        premise=read_premise(frame, scan, passes),
        excluded_sources=_as_text_list(frame.get("excluded_sources", []), "excluded_sources"),
        trojan_horses=read_trojan_horses(frame),
        premises=read_premises(
            frame,
            conditional,
            by_status[RuleStatus.PASS],
            {rule for rule, row in rules.items() if row.kind == _FORBIDDEN_CONSTRUCT},
            {rule for rule, row in rules.items() if row.kind == "unused_public"},
        ),
        windows=windows,
        window_findings=findings,
        window_links=read_window_links(frame.get("rule_windows", {}), findings),
        pattern_counts=read_pattern_counts(frame.get("window_patterns", {}), findings),
    )
