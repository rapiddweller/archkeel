# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A window for a script outside the scan roots hides no door (AD-2390)."""

import json
from hashlib import sha256
from pathlib import Path

import pytest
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


def test_an_approval_cannot_turn_an_unparsed_script_into_a_conditional_pass(
    tmp_path: Path, release_core: Path
) -> None:
    """AD-2260: missing coverage is UNKNOWN, even when a file approval exists."""
    approval = {
        "id": "WINDOW-BOOT",
        "path": "boot.js",
        "kind": "typescript_outside_script",
        "premise_id": "P-BOOT",
        "rationale": "Review the writer.",
        "authored_by": "agent",
        "decided_by": "architect",
        "approved_by": "owner",
    }
    encoded = json.dumps(approval, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
    approval["entry_digest"] = sha256(encoded.encode()).hexdigest()
    contract = {
        **CONTRACT,
        "schema_version": "3.24.0",
        "declarations": {"window_approvals": [approval]},
    }
    files = {"architecture-contract.json": json.dumps(contract), "boot.js": OUTSIDE}
    approved = _validate(tmp_path / "approved", release_core, files)["frame"]
    assert approved["rules"]["WINDOWS-ACCEPTED"][1] == "CONDITIONAL_PASS", approved
    files["boot.js"] = "function broken(\n"
    result = _validate(tmp_path / "broken", release_core, files)
    assert "frame" in result, result
    broken = result["frame"]
    assert broken["rules"]["REQUIRES"][1] == "UNKNOWN", broken
    assert any("cannot be parsed" in gap["reason"] for gap in broken["collection_gaps"]), broken
    assert not broken.get("windows", {}).get("WINDOWS-ACCEPTED"), broken


def test_a_data_src_attribute_cannot_hide_an_inline_writer(
    tmp_path: Path, release_core: Path
) -> None:
    frame = _validate(
        tmp_path,
        release_core,
        {"index.html": '<script data-src="x">globalThis.Math = 1;</script>'},
    )["frame"]
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", frame
    assert any(w["file"] == "index.html" for w in frame["windows"]["WINDOWS-ACCEPTED"])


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


def _interface(tmp_path: Path, release_core: Path, use: str, public: list[str]) -> dict:
    a, b = CONTRACT["components"]
    rule = {**CONTRACT["rules"][0], "id": "IFACE", "kind": "interface_boundary"}
    contract = {
        **CONTRACT,
        "components": [a, {**b, "public": public}],
        "rules": [*CONTRACT["rules"], rule],
    }
    files = {
        "architecture-contract.json": json.dumps(contract),
        "src/a/a.ts": use,
        "src/b/public.ts": "export const visible = 1;\nexport const secret = 2;\n",
    }
    return _validate(tmp_path, release_core, files)


def test_an_import_of_a_public_module_passes_the_interface_rule(
    tmp_path: Path, release_core: Path
) -> None:
    # Import-only profiles publish the whole module.
    result = _interface(
        tmp_path,
        release_core,
        'import { visible } from "../b/public";\nexport const a = visible;\n',
        ["app.src.b.public_x2e_ts"],
    )
    frame = result["frame"]
    assert frame["rules"]["IFACE"][1] == "PASS", frame["explained"]


def test_an_import_of_a_module_that_is_not_public_fails_the_interface_rule(
    tmp_path: Path, release_core: Path
) -> None:
    result = _interface(
        tmp_path,
        release_core,
        'import { secret } from "../b/public";\nexport const a = secret;\n',
        ["app.src.b.other_x2e_ts"],
    )
    frame = result["frame"]
    assert frame["rules"]["IFACE"][1] == "FAIL", frame["explained"]


@pytest.mark.parametrize("name", ["visible", "secret"])
def test_a_symbol_public_entry_is_refused_for_each_named_import(
    tmp_path: Path, release_core: Path, name: str
) -> None:
    entry = "app.src.b.public_x2e_ts:visible"
    result = _interface(
        tmp_path,
        release_core,
        f'import {{ {name} }} from "../b/public";\nexport const a = {name};\n',
        [entry],
    )
    text = json.dumps(result)
    assert result["exit_code"] == 2, result
    assert "IFACE" in text and entry in text, text
