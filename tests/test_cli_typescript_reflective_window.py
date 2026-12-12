# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A reflective write through an unproven receiver is a runtime window (real Core).

`Object.assign(f, ...)` and `Reflect.set(f, ...)` write into `f`. When `f` is a
parameter, a caller can pass the global object (`write(window)`), so the module holds
an unapproved window. A target that the module creates itself (an object literal)
cannot be the global object.
"""

from __future__ import annotations

from pathlib import Path

import pytest
from ts_validate import _validate

pytestmark = pytest.mark.usefixtures("typescript_compiler")

WINDOW = "WINDOWS-ACCEPTED"
CALLER = "import { write } from '../b/b';\nwrite(window);\n"


def _rules(result: dict[str, object]) -> dict[str, str]:
    frame = result["frame"]
    assert isinstance(frame, dict)
    return {rule: verdict[1] for rule, verdict in frame["rules"].items()}


@pytest.mark.parametrize(
    "body",
    [
        "export function write(f: any) { Object.assign(f, { x: 1 }); }\n",
        "export function write(f: any) { Reflect.set(f, 'x', 1); }\n",
        "export function write(f: any) { Object.defineProperty(f, 'x', { value: 1 }); }\n",
        "export function write(f: any) { Reflect.defineProperty(f, 'x', { value: 1 }); }\n",
        "export function write(f: any, p: any) { Object.setPrototypeOf(f, p); }\n",
    ],
)
def test_a_reflective_write_on_a_parameter_is_an_unapproved_window(
    tmp_path: Path, release_core: Path, body: str
) -> None:
    result = _validate(tmp_path, release_core, {"src/b/b.ts": body, "src/a/a.ts": CALLER})
    assert _rules(result)[WINDOW] == "FAIL", result["frame"]["rules"]


def test_a_reflective_write_on_a_local_literal_is_no_window(
    tmp_path: Path, release_core: Path
) -> None:
    body = (
        "export function write() {\n"
        "  const o: any = {};\n  Object.assign(o, { x: 1 });\n  Reflect.set(o, 'y', 2);\n}\n"
    )
    result = _validate(
        tmp_path,
        release_core,
        {"src/b/b.ts": body, "src/a/a.ts": "import { write } from '../b/b';\nwrite();\n"},
    )
    assert _rules(result)[WINDOW] == "PASS", result["frame"]["rules"]
