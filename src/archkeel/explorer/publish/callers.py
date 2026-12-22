# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Ask the Core for the written callers of one name. The Core decides the rows and their order."""

from __future__ import annotations

import json
from pathlib import Path

from ...exchange.core_binary import confirm
from ...exchange.core_binding import ProjectRoot
from ...exchange.core_json import CoreError, as_object, unique_fields
from ...exchange.native_scan import exchange

# Every call of a common name, before the Explorer pages them.
_OUTPUT_BYTES = 16 << 20


def who_calls(project: ProjectRoot, binary: Path, name: str) -> dict[str, object]:
    """Run `archkeel-core who-calls`. It reads syntax only and publishes no store."""
    request = {"root": str(project.path.resolve()), "name": name}
    errors: list[bytes] = []
    confirm(binary)
    stdout, code = exchange(
        str(binary),
        "who-calls",
        json.dumps(request).encode(),
        errors,
        max_output_bytes=_OUTPUT_BYTES,
    )
    if code != 0:
        why = b"".join(errors).decode(errors="replace").strip()[-2000:]
        raise CoreError(f"archkeel-core who-calls failed ({code}): {why}")
    try:
        return as_object(json.loads(stdout, object_pairs_hook=unique_fields), "who-calls")
    except ValueError as exc:
        raise CoreError("invalid who-calls JSON") from exc
