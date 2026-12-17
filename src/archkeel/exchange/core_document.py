# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Read the one JSON document of a core run and the Discovery response (AD-390, AD-422).

This module owns the frame envelope: one JSON object, no repeated key, no trailing text.
It holds no verdict. The verification reader is `core_frame`.
"""

from __future__ import annotations

import json
from collections.abc import Callable, Mapping
from functools import wraps
from typing import ParamSpec, TypeVar

from .core_frame_gaps import _require_completed
from .core_json import (
    CoreError,
    CoreExecutionError,
    CoreExit,
    as_object,
)
from .core_json import unique_fields as _unique


def read_document(stdout: bytes, scan: bool) -> tuple[dict[str, object], Mapping[str, object]]:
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


_Args = ParamSpec("_Args")
_Read = TypeVar("_Read")


def fail_closed(read: Callable[_Args, _Read]) -> Callable[_Args, _Read]:
    """A frame without a field that a reader needs is a refusal, never a raw `KeyError`."""

    @wraps(read)
    def guarded(*args: _Args.args, **kwargs: _Args.kwargs) -> _Read:
        try:
            return read(*args, **kwargs)
        except KeyError as error:
            raise CoreError(f"the core frame has no field {error}") from error

    return guarded


@fail_closed
def read_discovery(
    stdout: bytes, exit_code: int, request: Mapping[str, object]
) -> Mapping[str, object]:
    """Read a Discovery response without creating an architecture verdict."""
    if exit_code not in (CoreExit.DECIDED, CoreExit.NAMES_A_GAP) or not stdout:
        scope = f"Discovery in {request['root']}" if "root" in request else "Discovery"
        raise CoreExecutionError(exit_code, scope)
    frame, _ = read_document(stdout, True)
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
