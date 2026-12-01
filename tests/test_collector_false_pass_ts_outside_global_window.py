# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A window for an outside global hides no door and no scanned write (AD-2360)."""

import json
from pathlib import Path

from core_support import runtime_status
from test_collector_false_pass_sources import CONTRACT
from ts_validate import _validate

OUTSIDE = "globalThis.Math = { max() { return 7; } };\n"
MATH_SCOPE = {
    "id": "MATH-SCOPE",
    "kind": "external_dependency_scope",
    "dependency": "Math",
    "allowed_sources": ["app.src.b"],
    "rationale": "Only b can use the global Math slot.",
    "provenance": ["README.md"],
    "decided_by": "architect",
}


def _math_windows(frame: dict) -> list[dict]:
    return [w for w in frame["windows"]["WINDOWS-ACCEPTED"] if "Script global Math" in w["cause"]]


def test_a_forbidden_import_still_fails_in_the_reader_of_an_outside_global(
    tmp_path: Path, release_core: Path
) -> None:
    # (a) The window belongs to the global. The import of the reader stays a door.
    forbidden = {
        **CONTRACT["rules"][0],
        "id": "NO-A-TO-B",
        "kind": "forbidden_dependency",
        "source": "app.src.a",
        "target": "app.src.b",
        "include_type_checking": True,
    }
    contract = {**CONTRACT, "rules": [*CONTRACT["rules"], forbidden]}
    files = {
        "architecture-contract.json": json.dumps(contract),
        "src/a/a.ts": 'import { hidden } from "../b/b";\nMath.max(hidden(), 2);\n',
        "boot.js": OUTSIDE,
    }
    frame = _validate(tmp_path, release_core, files)["frame"]
    assert runtime_status(frame, "NO-A-TO-B") == "FAIL", frame
    assert frame["violations"]["NO-A-TO-B"] >= 1, frame


def test_an_unapproved_outside_global_is_a_failed_window_that_names_the_global(
    tmp_path: Path, release_core: Path
) -> None:
    # (b) No approval: never PASS, and the window names the global and the outside writer.
    files = {"src/a/a.ts": "export const a = Math.max(1, 2);\n", "boot.js": OUTSIDE}
    frame = _validate(tmp_path, release_core, files)["frame"]
    assert frame["rules"]["WINDOWS-ACCEPTED"] == ["windows_accepted", "FAIL"], frame
    windows = _math_windows(frame)
    assert len(windows) == 1, frame
    assert windows[0]["file"] == "boot.js", windows
    assert not windows[0].get("approval"), windows


def test_a_scanned_rebinding_of_the_global_is_not_swallowed_by_the_outside_window(
    tmp_path: Path, release_core: Path
) -> None:
    # (c) The scanned write is its own site in scope. The scope rule reads it as a FAIL.
    contract = {**CONTRACT, "rules": [*CONTRACT["rules"], MATH_SCOPE]}
    files = {
        "architecture-contract.json": json.dumps(contract),
        "src/a/a.ts": "export const a = Math.max(1, 2);\n",
        "src/a/c.ts": "export const c = Math.min(1, 2);\n",
        "src/b/b.ts": "export {};\nglobalThis.Math = { max() { return 9; } };\n",
        "boot.js": OUTSIDE,
    }
    frame = _validate(tmp_path, release_core, files)["frame"]
    assert runtime_status(frame, "MATH-SCOPE") == "FAIL", frame
    assert frame["rules"]["WINDOWS-ACCEPTED"] == ["windows_accepted", "FAIL"], frame
    # One window at the write, not one for each reader.
    written = [w for w in frame["windows"]["WINDOWS-ACCEPTED"] if "scanned write" in w["cause"]]
    assert [(w["file"], w["line"]) for w in written] == [("src/b/b.ts", 2)], written
