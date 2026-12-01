# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A catalog or a contained use does not bind a global at runtime (AD-1780)."""

import json
from pathlib import Path

import pytest
from core_support import runtime_status
from test_collector_false_pass_sources import CONTRACT
from test_collector_false_pass_ts_preload import _validate


@pytest.mark.parametrize(
    ("use", "name"),
    [
        ("export const a = Math.max(1, 2);\n", "Math"),
        ("export const a = typeof process?.versions?.node === 'string';\n", "process"),
    ],
)
def test_an_implicit_read_opens_a_runtime_window(
    tmp_path: Path, release_core: Path, use: str, name: str
) -> None:
    frame = _validate(tmp_path, release_core, {"src/a/a.ts": use})["frame"]
    assert runtime_status(frame, "REQUIRES") == "UNKNOWN", frame
    assert any(
        window["cause"] == f"Runtime binding of script global {name} is not statically bounded"
        and (window["file"], window["line"]) == ("src/a/a.ts", 1)
        for windows in frame["windows"].values()
        for window in windows
    ), frame["collection_gaps"]


def test_a_written_import_can_fail_beside_an_implicit_read(
    tmp_path: Path, release_core: Path
) -> None:
    frame = _validate(
        tmp_path,
        release_core,
        {"src/a/a.ts": 'import { hidden } from "../b/b";\nMath.max(hidden(), 2);\n'},
    )["frame"]
    assert runtime_status(frame, "REQUIRES") == "FAIL", frame
    assert any(
        window["cause"] == "Runtime binding of script global Math is not statically bounded"
        for windows in frame["windows"].values()
        for window in windows
    ), frame["collection_gaps"]


MATH_SCOPE = {
    **CONTRACT,
    "rules": [
        *CONTRACT["rules"],
        {
            "id": "MATH-SCOPE",
            "kind": "external_dependency_scope",
            "dependency": "Math",
            "allowed_sources": ["app.src.b"],
            "rationale": "Only b can use the global Math slot.",
            "provenance": ["README.md"],
            "decided_by": "architect",
        },
    ],
}
CALL = "Math.max(1, 2);\n"
WRITER = "globalThis.Math = { max() { return 7; } };\n"


@pytest.mark.parametrize(
    ("use", "extra", "verdict"),
    [
        pytest.param(CALL, {}, "FAIL", id="free"),
        pytest.param(CALL, {"src/b/b.ts": f"export {{}};\n{WRITER}"}, "FAIL", id="scanned-writer"),
        pytest.param(CALL, {"boot.js": WRITER}, "FAIL", id="outside-writer"),
        pytest.param(
            CALL,
            {"src/b/published.js": "function max() { return 7; }\nwindow.Math = { max };\n"},
            "FAIL",
            id="written-publication",
        ),
        pytest.param(
            "const provider = { Math: { max: () => 7 } };\nwith (provider) { " + CALL + "}\n",
            {},
            "UNKNOWN",
            id="with",
        ),
        pytest.param('eval("var Math = { max: () => 7 }");\n' + CALL, {}, "UNKNOWN", id="eval"),
        pytest.param(CALL, {"boot.js": "const Math = { max: () => 7 };\n"}, "UNKNOWN", id="order"),
        pytest.param(CALL, {"boot.js": "function broken(\n"}, "UNKNOWN", id="unparsed"),
    ],
)
def test_a_scope_rule_reads_the_written_slot_separately_from_its_value(
    tmp_path: Path, release_core: Path, use: str, extra: dict[str, str], verdict: str
) -> None:
    frame = _validate(
        tmp_path,
        release_core,
        {"architecture-contract.json": json.dumps(MATH_SCOPE), "src/a/a.js": use, **extra},
        caller="src/a/a.js",
    )["frame"]
    assert runtime_status(frame, "MATH-SCOPE") == verdict, frame
    if verdict == "FAIL":
        linked = frame["rule_windows"]["MATH-SCOPE"]["ids"]
        windows = [
            window for window in frame["windows"]["WINDOWS-ACCEPTED"] if window["id"] in linked
        ]
        assert len(windows) == 1, frame["collection_gaps"]
        cited = {frame["locations"][site]["path"] for site in windows[0]["evidence"]}
        assert "src/a/a.js" in cited, windows[0]
        if "src/b/published.js" in extra:
            assert runtime_status(frame, "REQUIRES") == "FAIL", frame
        else:
            assert extra.keys() <= cited, windows[0]
            assert runtime_status(frame, "REQUIRES") == "UNKNOWN", frame
    else:
        assert frame["collection_gaps"], frame


@pytest.mark.parametrize(
    "use",
    [
        "export {};\nconst Math = { max: () => 7 };\n" + CALL,
        "export function run(Math) { return Math.max(1, 2); }\n",
    ],
)
def test_a_local_name_does_not_name_the_global_slot(
    tmp_path: Path, release_core: Path, use: str
) -> None:
    files = {
        "architecture-contract.json": json.dumps(MATH_SCOPE),
        "src/a/a.js": use,
    }
    frame = _validate(tmp_path, release_core, files, caller="src/a/a.js")["frame"]
    assert runtime_status(frame, "MATH-SCOPE") == "UNKNOWN", frame
    assert not frame["collection_gaps"], frame["collection_gaps"]


def test_an_import_binding_is_not_a_global_slot(tmp_path: Path, release_core: Path) -> None:
    files = {
        "architecture-contract.json": json.dumps(MATH_SCOPE),
        "src/a/a.ts": 'import { Math } from "../b/b";\n' + CALL,
        "src/b/b.ts": "export const Math = { max: () => 7 };\n",
    }
    frame = _validate(tmp_path, release_core, files)["frame"]
    assert runtime_status(frame, "MATH-SCOPE") == "UNKNOWN", frame
    assert runtime_status(frame, "REQUIRES") == "FAIL", frame
    assert not frame["collection_gaps"], frame["collection_gaps"]
