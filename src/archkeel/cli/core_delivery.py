# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The files that one run writes: the report page or frame (`--output`) and the timings file
(`--timings`), and the refusal of each file that was not written (AD-731).

A file that is not written keeps the frame of the run; the exit decision reads the refusals.
"""

from __future__ import annotations

import json
from collections.abc import Mapping

from ..exchange.core_arguments import Options
from ..exchange.core_frame import CoreFrame, RefusalKind
from ..exchange.core_json import CoreError
from ..exchange.core_output import write_new, write_output
from ..exchange.gap_kind import GapKind
from .core_guide import render

_Refusal = tuple[RefusalKind, str]


def _deliver(
    options: Options,
    frame: CoreFrame,
    document: Mapping[str, object],
    timings: bytes | None = None,
) -> list[_Refusal]:
    """Write each requested file. Each file that was not written, in the order of the request."""
    failures: list[_Refusal] = []
    try:
        _write_report(options, frame, document)
    except OSError as error:
        message = f"cannot write report file {options.output}: {error}; no report file was written"
        failures.append((RefusalKind.IO_ERROR, message))
    if options.timings is not None and timings is not None:
        try:
            write_new(options.timings, timings)
        except OSError as error:
            message = (
                f"cannot write timings file {options.timings}: {error}; no timings file was written"
            )
            failures.append((RefusalKind.IO_ERROR, message))
    return failures


def _write_report(options: Options, frame: CoreFrame, document: Mapping[str, object]) -> None:
    if options.output is None:
        return
    if options.format == "markdown":
        if frame.topology is None:
            raise _missing_report_part(frame, "topology")
        payload = render(frame.topology).encode("utf-8")
    else:
        payload = json.dumps(document).encode("utf-8")
    write_output(options.output, payload)


def _missing_report_part(frame: CoreFrame, part: str) -> CoreError:
    """Prefer the cause from the core when it names an input or report refusal."""
    kinds = {
        GapKind.CONTRACT_REFUSED,
        GapKind.REPLY_REFUSED,
        GapKind.REPLY_ABSENT,
        GapKind.REQUEST_DIFFERS,
    }
    for gap in frame.gaps:
        if gap.kind in kinds:
            return CoreError(gap.reason)
    for gap in frame.gaps:
        if gap.kind is GapKind.REPORT or (gap.kind is GapKind.SECTION and gap.subject == part):
            return CoreError(gap.reason)
    return CoreError(f"the core frame lacks the requested {part}")
