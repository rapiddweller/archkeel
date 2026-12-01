# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A window for a script outside the scan roots hides no door (AD-2390)."""

import json
from pathlib import Path

from core_support import runtime_status
from test_collector_false_pass_sources import CONTRACT
from ts_validate import _validate

OUTSIDE = "globalThis.Math = { max() { return 7; } };\n"


def test_a_forbidden_import_still_fails_beside_an_outside_script(
    tmp_path: Path, release_core: Path
) -> None:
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
        "src/a/a.ts": 'import { hidden } from "../b/b";\nexport const a = hidden();\n',
        "boot.js": OUTSIDE,
    }
    frame = _validate(tmp_path, release_core, files)["frame"]
    assert runtime_status(frame, "NO-A-TO-B") == "FAIL", frame
    assert frame["violations"]["NO-A-TO-B"] >= 1, frame


def test_an_unapproved_outside_script_is_a_failed_window_that_names_the_file(
    tmp_path: Path, release_core: Path
) -> None:
    files = {"src/a/a.ts": "export const a = Math.max(1, 2);\n", "boot.js": OUTSIDE}
    frame = _validate(tmp_path, release_core, files)["frame"]
    assert frame["rules"]["WINDOWS-ACCEPTED"] == ["windows_accepted", "FAIL"], frame
    windows = [w for w in frame["windows"]["WINDOWS-ACCEPTED"] if w["file"] == "boot.js"]
    assert len(windows) == 1, frame
    assert not windows[0].get("approval"), windows


def test_the_core_refuses_a_symbol_rule_for_typescript(tmp_path: Path, release_core: Path) -> None:
    symbols = {
        **CONTRACT["rules"][0],
        "id": "TYPES",
        "kind": "boundary_types",
        "source": "app.src.a",
    }
    contract = {**CONTRACT, "rules": [*CONTRACT["rules"], symbols]}
    result = _validate(tmp_path, release_core, {"architecture-contract.json": json.dumps(contract)})
    text = json.dumps(result)
    assert "TypeScript is supported at import level in 5.0" in text, text[:600]
    assert "TYPES" in text
