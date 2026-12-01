# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Written global names and writer-backed windows are separate evidence (AD-2160)."""

import json
from pathlib import Path

import pytest
from core_support import runtime_status
from test_collector_false_pass_sources import CONTRACT
from test_collector_false_pass_ts_preload import _validate


@pytest.mark.parametrize(
    "use",
    [
        "export const a = Math.max(1, 2);\n",
        "export const a = typeof process?.versions?.node === 'string';\n",
    ],
)
def test_an_implicit_read_without_a_writer_has_no_window(
    tmp_path: Path, release_core: Path, use: str
) -> None:
    frame = _validate(tmp_path, release_core, {"src/a/a.ts": use})["frame"]
    assert runtime_status(frame, "REQUIRES") == "PASS", frame
    assert not frame["collection_gaps"], frame


@pytest.mark.parametrize(
    "rule",
    [
        {"kind": "interface_boundary"},
        {
            "kind": "forbidden_dependency",
            "source": "app.src.a",
            "target": "app.src.b",
            "include_type_checking": True,
        },
    ],
)
def test_a_written_import_fails_beside_a_global_writer_window(
    tmp_path: Path, release_core: Path, rule: dict[str, str | bool]
) -> None:
    a, b = CONTRACT["components"]
    contract = {
        **CONTRACT,
        "components": [a, {**b, "public": ["app.src.b.public_x2e_ts"]}],
        "rules": [
            *CONTRACT["rules"],
            {**CONTRACT["rules"][0], "id": "WRITTEN-IMPORT", **rule},
        ],
    }
    files = {
        "architecture-contract.json": json.dumps(contract),
        "src/a/a.ts": 'import { hidden } from "../b/b";\nMath.max(hidden(), 2);\n',
        "src/b/public.ts": "export const visible = 1;\n",
        "boot.js": WRITER,
    }
    frame = _validate(tmp_path, release_core, files)["frame"]
    assert runtime_status(frame, "REQUIRES") == "FAIL", frame
    assert runtime_status(frame, "WRITTEN-IMPORT") == "FAIL", frame
    linked = frame["rule_windows"]["WRITTEN-IMPORT"]["ids"]
    assert any(
        window["id"] in linked and window["file"] == "boot.js"
        for window in frame["windows"]["WINDOWS-ACCEPTED"]
    ), frame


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
BLOCK = f"if (true) {{ {CALL}}}\n"
OBJECT = "export const a = { n: Math.max(1, 2) };\n"
WRITER = "globalThis.Math = { max() { return 7; } };\n"


@pytest.mark.parametrize(
    ("use", "extra", "verdict"),
    [
        pytest.param(CALL, {}, "FAIL", id="free"),
        pytest.param(BLOCK, {}, "FAIL", id="free-in-block"),
        pytest.param(OBJECT, {}, "FAIL", id="free-in-object"),
        pytest.param(CALL, {"src/b/b.ts": f"export {{}};\n{WRITER}"}, "FAIL", id="scanned-writer"),
        pytest.param(
            BLOCK, {"src/b/b.ts": f"export {{}};\n{WRITER}"}, "FAIL", id="writer-in-block"
        ),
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
    if not extra and verdict == "FAIL":
        assert not frame["collection_gaps"], frame
        assert runtime_status(frame, "REQUIRES") == "PASS", frame
    elif verdict == "FAIL":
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
        "if (true) { const Math = { max: () => 7 }; " + CALL + "}\n",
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
