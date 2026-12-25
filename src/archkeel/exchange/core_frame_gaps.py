# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Read the named gaps and the request of a core frame."""

import json
from collections.abc import Mapping
from enum import StrEnum
from typing import TypeVar

from .core_json import (
    CoreError,
    CoreRefused,
    CoreStopped,
    Gap,
    GapAction,
    GapKind,
    NoSingleProject,
    as_count,
    as_object,
    as_text,
    as_texts,
    unique_fields,
)
from .core_schema import frame_variants, refusal_protocol

if set(frame_variants("GapKind")) != {kind.value for kind in GapKind}:
    raise CoreError("the frame schema and the shell gap kinds differ")

_Word = TypeVar("_Word", bound=StrEnum)


def _word(kind: type[_Word], value: object, where: str) -> _Word:
    """The member of a closed vocabulary, or an error for another word."""
    try:
        return kind(as_text(value, where))
    except ValueError as error:
        raise CoreError(f"the core frame field {where} has the unknown word {value!r}") from error


def _one(value: object, where: str, tags: type[_Word]) -> tuple[_Word, object]:
    found = as_object(value, where)
    if len(found) != 1:
        raise CoreError(f"the core frame field {where} must hold exactly one tag")
    [(tag, item)] = found.items()
    return _word(tags, tag, where), item


class _ContractRead(StrEnum):
    RULES = "rules"
    MISSING = "missing"
    REFUSED = "refused"
    NOT_READ = "not_read"


class _ReplyRead(StrEnum):
    FILES = "files"
    REFUSED = "refused"
    ABSENT = "absent"


class _CollectRead(StrEnum):
    REQUEST = "request"


def is_problem(kind: GapKind) -> bool:
    """Input errors take priority over scan limits."""
    return kind in {
        GapKind.CONTRACT_REFUSED,
        GapKind.REPLY_REFUSED,
        GapKind.REPLY_ABSENT,
        GapKind.REQUEST_DIFFERS,
    }


def _contract_gaps(value: object) -> tuple[list[Gap], tuple[str, ...]]:
    tag, found = _one(value, "self_test.contract", _ContractRead)
    if tag is _ContractRead.NOT_READ:
        as_text(found, "self_test.contract.not_read")
        return [], ()
    if tag is _ContractRead.MISSING:
        if not isinstance(found, list) or not found:
            raise CoreError("the core frame field self_test.contract.missing is not a path list")
        return [], tuple(as_text(path, "self_test.contract.missing") for path in found)
    if tag is _ContractRead.REFUSED:
        refused = as_text(found, "self_test.contract")
        return [Gap(GapKind.CONTRACT_REFUSED, "contract", refused)], ()
    as_texts(found, "self_test.contract.rules")
    return [], ()


def _reply_gaps(value: object) -> list[Gap]:
    tag, found = _one(value, "self_test.reply", _ReplyRead)
    if tag is _ReplyRead.FILES:
        as_count(found, "self_test.reply.files")
        return []
    kind = GapKind.REPLY_REFUSED if tag is _ReplyRead.REFUSED else GapKind.REPLY_ABSENT
    return [Gap(kind, "reply", as_text(found, f"self_test.reply.{tag}"))]


def _core_gaps(frame: Mapping[str, object], named: object, parts: object) -> list[Gap]:
    rows = frame.get("gaps")
    if not isinstance(rows, list):
        raise CoreError("the core frame has no gaps list")
    gaps = [
        Gap(
            _word(GapKind, row["kind"], "gaps.kind"),
            as_text(row["subject"], "gaps.subject"),
            as_text(row["reason"], "gaps.reason"),
            _word(GapAction, row["action"], "gaps.action") if "action" in row else None,
            as_text(row["part"], "gaps.part") if row.get("part") is not None else None,
        )
        for row in (as_object(item, "gaps") for item in rows)
    ]
    expected: set[tuple[str | None, str, str]] = (
        {(None, "the whole contract", named)}
        if isinstance(named, str)
        else {
            (None, subject, reason)
            for subject, reason in as_texts(named, "unsupported.rules").items()
        }
    )
    expected.update(
        (part, "the whole contract", reason)
        for part, reason in as_texts(parts, "unsupported.parts").items()
    )
    if {(gap.part, gap.subject, gap.reason) for gap in gaps} != expected or len(gaps) != len(
        expected
    ):
        raise CoreError("the core frame gaps list differs from its unsupported rules")
    return gaps


def _gaps(
    frame: Mapping[str, object], scan: bool
) -> tuple[tuple[Gap, ...], tuple[str, ...], str | None]:
    """Read each gap, the missing contracts and the derived request."""
    unsupported = as_object(frame["unsupported"], "unsupported")
    named = unsupported["rules"]
    found_gaps = _core_gaps(frame, named, unsupported.get("parts", {}))
    sections = as_texts(unsupported["sections"], "unsupported.sections")
    found_gaps += [Gap(GapKind.SECTION, name, why) for name, why in sections.items()]
    if unsupported["report"] is not None:
        report = as_text(unsupported["report"], "unsupported.report")
        found_gaps.append(Gap(GapKind.REPORT, "report", report))
    test = as_object(frame["self_test"], "self_test")
    contract, missing = _contract_gaps(test["contract"])
    derived: str | None = None
    if scan == ("collect" not in test):
        raise CoreError("the core frame has self_test.collect only for a scan, and always for it")
    if scan:
        if "collect" not in test:
            raise CoreError("the core frame of a scan has no self_test.collect")
        collect = as_object(test["collect"], "self_test.collect")
        _, found = _one(
            {
                key: value
                for key, value in collect.items()
                if key not in ("contract_files", "target")
            },
            "self_test.collect",
            _CollectRead,
        )
        if "contract_files" in collect:
            as_texts(collect["contract_files"], "self_test.collect.contract_files")
        if "target" in collect:
            as_text(collect["target"], "self_test.collect.target")
        derived = json.dumps(as_object(found, "self_test.collect.request"))
    return (*found_gaps, *contract, *_reply_gaps(test["reply"])), missing, derived


class _CoreRefusalKind(StrEnum):
    NO_SINGLE_PROJECT = "no_single_project"
    PARSE_WORK_LIMIT = "parse_work_limit"
    UNSUPPORTED = "unsupported"


def _refusal(kind: _CoreRefusalKind, subject: str, reason: str, message: str) -> CoreRefused:
    limit = kind is _CoreRefusalKind.PARSE_WORK_LIMIT
    gap = Gap(GapKind.PARSE_WORK_LIMIT if limit else GapKind.COLLECT, subject, reason)
    form = NoSingleProject if kind is _CoreRefusalKind.NO_SINGLE_PROJECT else CoreRefused
    return form(message, gap=gap)


def read_refusal(stderr: bytes) -> CoreRefused | None:
    """The closed refusal message on stderr, never a verdict frame or a text-prefix inference."""
    try:
        value = json.loads(stderr, object_pairs_hook=unique_fields)
    except (UnicodeDecodeError, ValueError):
        return None
    fields = as_object(value, "refusal")
    if fields.get("protocol") != refusal_protocol():
        raise CoreError("the core refusal has an unknown protocol")
    kind = _word(_CoreRefusalKind, fields.get("kind"), "refusal.kind")
    subject = as_text(fields.get("subject"), "subject")
    reason = as_text(fields.get("reason"), "reason")
    return _refusal(kind, subject, reason, f"{subject}: {reason}")


def _require_completed(frame: Mapping[str, object]) -> None:
    """A refused run is the refusal of its part (`collection_refused`, or the parse work limit); any
    other stop is a failure of the core."""
    if frame.get("outcome") == "completed":
        return
    reason = as_text(frame.get("reason"), "reason")
    if frame.get("outcome") == "refused":
        kind = _word(_CoreRefusalKind, frame.get("refusal_kind"), "refusal_kind")
        raise _refusal(kind, "collect", reason, reason)
    raise CoreStopped(f"the core did not complete the run: {reason}")
