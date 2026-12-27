# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Small checked JSON readers shared by the frame and its evidence metadata."""

from collections.abc import Mapping
from dataclasses import dataclass
from enum import IntEnum, StrEnum
from typing import TypeAlias

from .gap_kind import GapKind as GapKind

JsonObject: TypeAlias = Mapping[str, object]


class CoreExit(IntEnum):
    """The exit codes of the core binary (AD-735). Each other code is a dead core."""

    # A frame that names no part that it does not decide.
    DECIDED = 0
    # A request that the core cannot read: no frame, and a typed refusal or a message on stderr.
    REFUSED = 2
    # A frame that names a part that it does not decide.
    NAMES_A_GAP = 3


class GapAction(StrEnum):
    """What the user can do about a gap whose kind has more than one answer (#1963)."""

    NO_IMPORT_FOUND = "no_import_found"
    IMPORT_SEEN = "import_seen"
    ROUTE_HELD = "route_held"


@dataclass(frozen=True, slots=True)
class Gap:
    """One part that the core names and does not decide."""

    kind: GapKind
    subject: str
    reason: str
    action: GapAction | None = None
    part: str | None = None


class CoreError(Exception):
    """The core failed or its frame was refused. The command has no verdict (exit 2)."""

    def __init__(self, message: str, *, gap: Gap | None = None) -> None:
        super().__init__(message, gap)

    @property
    def gap(self) -> Gap | None:
        """The typed gap for a core refusal, or `None`."""
        return self.args[1] if len(self.args) > 1 and isinstance(self.args[1], Gap) else None

    def __str__(self) -> str:
        if self.gap is not None:
            return f"core refusal [{self.gap.kind}]: {self.gap.subject}: {self.gap.reason}"
        return str(self.args[0]) if self.args else ""


class CoreExecutionError(CoreError):
    """The core exited abnormally. No frame from that execution is valid."""

    def __init__(self, code: int, scope: str) -> None:
        signal = f" (signal {-code})" if code < 0 else ""
        super().__init__(f"{scope}: the core exits with {code}{signal} without a valid frame")


class CoreRefused(CoreError):
    """The core refused the run and named why: the frame has the outcome `refused` and a reason."""

    def __str__(self) -> str:
        return str(self.args[0])


class NoSingleProject(CoreRefused):
    """The core found no single project, so verification has nothing to scan (AD-3997)."""


class CoreStopped(CoreError):
    """The core reports a stopped run without an architecture verdict."""


class RequestMismatch(CoreError):
    """The frame does not bind to the request or its current contract bytes."""


def unique_fields(pairs: list[tuple[str, object]]) -> dict[str, object]:
    """Reject repeated keys in a Core JSON object."""
    found = dict(pairs)
    if len(found) == len(pairs):
        return found
    seen: set[str] = set()
    for key, _ in pairs:
        if key in seen:
            raise CoreError(f"the core JSON repeats the key {key!r}")
        seen.add(key)
    return found


def as_object(value: object, where: str) -> dict[str, object]:
    """An object with string keys, else `CoreError`."""
    if not isinstance(value, dict) or not all(isinstance(key, str) for key in value):
        raise CoreError(f"the core frame field {where} is not an object")
    return {str(key): item for key, item in value.items()}


def as_text(value: object, where: str) -> str:
    """A text, else `CoreError`."""
    if not isinstance(value, str):
        raise CoreError(f"the core frame field {where} is not a text")
    return value


def as_texts(value: object, where: str) -> dict[str, str]:
    """An object whose values are all texts."""
    return {key: as_text(item, f"{where}.{key}") for key, item in as_object(value, where).items()}


def as_text_list(value: object, where: str) -> tuple[str, ...]:
    """A list of texts, else `CoreError`."""
    if not isinstance(value, list):
        raise CoreError(f"the core frame field {where} is not a list")
    return tuple(as_text(item, where) for item in value)


def as_count(value: object, where: str) -> int:
    """A non-negative integer that is no boolean, else `CoreError`."""
    if isinstance(value, bool) or not isinstance(value, int) or value < 0:
        raise CoreError(f"the core frame field {where} is not a count")
    return value


_CALL_CLASSES = "calls_resolved calls_partial calls_builtin calls_external calls_unresolved".split()
_CALL_CAUSES = "unresolved_self unresolved_attribute unresolved_name unresolved_dynamic".split()


def check_measures(value: object) -> dict[str, int] | None:
    """The call measures, refused when they do not add up; `None` is no measures."""
    if value is None:
        return None
    fields = as_object(value, "measures")
    counts = {name: as_count(item, f"measures.{name}") for name, item in fields.items()}
    if counts["calls_total"] != sum(counts[name] for name in _CALL_CLASSES) or counts[
        "calls_unresolved"
    ] != sum(counts[name] for name in _CALL_CAUSES):
        raise CoreError("the core frame has inconsistent call measures")
    return counts
