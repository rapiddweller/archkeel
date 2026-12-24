# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Read and validate the optional Core timing response and the store timing lines."""

import json
import math
from dataclasses import dataclass
from enum import StrEnum
from typing import Final

from .core_json import CoreError

_TIMINGS_PROTOCOL: Final = "archkeel-core-timings-1"
STORE_TIMINGS_PROTOCOL: Final = "archkeel-core-store-timings-1"
_PHASES: Final = ("prepare", "collect", "validate", "evaluate", "render", "join")
_PREPARE_BREAKDOWN: Final = ("repository", "producer")
_TIMINGS_FIELDS: Final = frozenset(
    {"protocol", "clock", "unit", "phases", "prepare_breakdown", "core_seconds"}
)
# The core writes each phase with six decimals, so the rounded phases can exceed the rounded total
# by a few millionths of a second.
_ROUNDING: Final = 1e-5


def _seconds(value: object, name: str) -> float:
    """A finite number of seconds, 0 or more. A JSON integer too large for a float is refused."""
    if isinstance(value, bool) or not isinstance(value, int | float):
        raise CoreError(f"the core timings value {name} is not a number")
    try:
        seconds = float(value)
    except OverflowError as error:
        raise CoreError(f"the core timings value {name} is too large") from error
    if not math.isfinite(seconds) or seconds < 0:
        raise CoreError(
            f"the core timings value {name} is not a finite number of seconds, 0 or more"
        )
    return seconds


def read_timings(stderr: bytes, *, refused: bool) -> bytes | None:
    """The one timings line that the core wrote on standard error for a request that asked (#659).

    `refused` comes from the frame (a refused collection, in whole or in a part of a system run),
    never from this line. The line must agree with it: a refused frame has the line `refused` and
    gives `None` (no file); any other frame has the complete line, which is checked as a whole. A
    missing or second line, another protocol, an unknown or missing field, a number that is not a
    finite number of seconds of 0 or more, or a line that disagrees with the frame is a
    `CoreError`: a run that was asked for its timings must give them.
    """
    lines = stderr.strip().splitlines()
    if len(lines) != 1:
        found = "none" if not lines else f"{len(lines)} lines"
        raise CoreError(
            f"the core must write one timings line when it is asked for them; found {found}"
        )
    try:
        document = json.loads(lines[0])
    except (ValueError, RecursionError) as error:
        raise CoreError("the core timings line is not JSON") from error
    if not isinstance(document, dict) or document.get("protocol") != _TIMINGS_PROTOCOL:
        raise CoreError("the core timings line has another protocol")
    marker = set(document) == {"protocol", "refused"} and document["refused"] is True
    if marker != refused:
        raise CoreError(
            "the core timings line says "
            + ("refused" if marker else "measured")
            + ", and its frame says "
            + ("refused" if refused else "decided")
        )
    if marker:
        return None
    if set(document) != _TIMINGS_FIELDS:
        raise CoreError("the core timings line has other fields than the protocol names")
    if (document["clock"], document["unit"]) != ("monotonic", "seconds"):
        raise CoreError("the core timings are not monotonic seconds")
    phases = document["phases"]
    if not isinstance(phases, dict) or list(phases) != list(_PHASES):
        raise CoreError("the core timings do not hold the phases in order: " + ", ".join(_PHASES))
    phase_seconds = {name: _seconds(phases[name], name) for name in _PHASES}
    breakdown = document["prepare_breakdown"]
    if not isinstance(breakdown, dict) or list(breakdown) != list(_PREPARE_BREAKDOWN):
        raise CoreError(
            "the core timings do not hold prepare_breakdown in order: "
            + ", ".join(_PREPARE_BREAKDOWN)
        )
    breakdown_total = sum(
        _seconds(breakdown[name], f"prepare_breakdown.{name}") for name in _PREPARE_BREAKDOWN
    )
    if breakdown_total > phase_seconds["prepare"] + _ROUNDING:
        raise CoreError("the core timings prepare_breakdown sums to more than prepare")
    total = sum(phase_seconds.values())
    if total > _seconds(document["core_seconds"], "core_seconds") + _ROUNDING:
        raise CoreError("the core timings phases sum to more than the time of the core")
    return lines[0] + b"\n"


class StoreLayer(StrEnum):
    """The layer of a store timing sample (AD-4442, AD-4467)."""

    IDENTITY = "identity"
    BASE_VERIFICATION = "base_verification"
    BASE_DISCOVERY = "base_discovery"
    CODE = "code"


@dataclass(frozen=True, slots=True)
class StoreSample:
    """One disjoint interval of a store layer, in seconds of the core `PhaseClock`.

    `phase` is the core phase name. The shell passes it on and decides nothing with it."""

    layer: StoreLayer
    phase: str
    seconds: float


def _store_document(line: bytes) -> dict[str, object] | None:
    try:
        document = json.loads(line)
    except (ValueError, RecursionError):
        return None
    if not isinstance(document, dict) or document.get("protocol") != STORE_TIMINGS_PROTOCOL:
        return None
    return document


def is_store_timing(line: bytes) -> bool:
    """Whether one standard error line belongs to the store timing channel (AD-4442)."""
    return _store_document(line) is not None


def read_store_sample(line: bytes) -> StoreSample | None:
    """The interval sample on one standard error line of a store request that asked for timings.

    A line of another protocol gives `None`. So does a breakdown line: it has no `wall_seconds`, and
    its work lies inside an interval (AD-4442). A store timing line with an unknown layer, no phase
    name or no valid number of seconds is a `CoreError`."""
    document = _store_document(line)
    if document is None or "wall_seconds" not in document:
        return None
    phase, layer = document.get("phase"), document.get("layer")
    if not isinstance(phase, str) or not phase:
        raise CoreError("the core store timing line has no phase name")
    if not isinstance(layer, str) or layer not in {member.value for member in StoreLayer}:
        raise CoreError("the core store timing line has an unknown layer")
    return StoreSample(StoreLayer(layer), phase, _seconds(document["wall_seconds"], "wall_seconds"))
