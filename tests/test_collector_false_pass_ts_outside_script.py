# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Written page loads bound the application scope (AD-2460)."""

import json
from hashlib import sha256
from pathlib import Path

import pytest
from core_support import runtime_status
from test_collector_false_pass_sources import CONTRACT
from ts_validate import _validate

OUTSIDE = "globalThis.Math = { max() { return 7; } };\n"
PAGE_PREMISE = {
    "id": "P-STATIC-PAGES",
    "name": "static_pages_served_from_their_directory",
    "rationale": "The pages are served from their directories.",
    "provenance": ["README.md"],
}


def _page_contract(*, premise: bool) -> dict:
    declarations = {}
    if premise:
        declarations["premises"] = [PAGE_PREMISE]
    return {**CONTRACT, "schema_version": "3.26.0", "declarations": declarations}


@pytest.mark.parametrize(
    ("premise", "status"),
    [(True, "FAIL"), (False, "UNKNOWN")],
)
def test_a_page_loads_a_writer_only_under_the_static_page_premise(
    tmp_path: Path, release_core: Path, premise: bool, status: str
) -> None:
    files = {
        "architecture-contract.json": json.dumps(_page_contract(premise=premise)),
        "src/a/a.ts": "export const a = 1;\n",
        "src/index.html": '<script src="../boot.js"></script>',
        "boot.js": OUTSIDE,
    }
    result = _validate(tmp_path, release_core, files)
    assert result["status"] == status, result
    frame = result["frame"]
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == status, frame
    windows = frame.get("windows", {}).get("WINDOWS-ACCEPTED", [])
    assert [window["file"] for window in windows] == (["boot.js"] if premise else []), frame
    if not premise:
        assert "does not state static serving" in json.dumps(frame["scope_holds"]), frame


def test_an_unrelated_global_writer_does_not_create_a_window(
    tmp_path: Path, release_core: Path
) -> None:
    files = {
        "architecture-contract.json": json.dumps(_page_contract(premise=True)),
        "src/a/a.ts": "export const a = 1;\n",
        "src/index.html": "<html><body>No scripts.</body></html>",
        "other/boot.js": OUTSIDE,
    }
    frame = _validate(tmp_path, release_core, files)["frame"]
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "PASS", frame
    assert not frame.get("windows", {}).get("WINDOWS-ACCEPTED"), frame


@pytest.mark.parametrize(
    ("script", "writes"),
    [
        ("void EventTarget.prototype.dispatchEvent;", False),
        (
            "Object.defineProperty(EventTarget.prototype, 'dispatchEvent', {value: () => true});",
            True,
        ),
    ],
)
def test_a_loaded_prototype_use_needs_a_write_to_create_a_window(
    tmp_path: Path, release_core: Path, script: str, writes: bool
) -> None:
    files = {
        "architecture-contract.json": json.dumps(_page_contract(premise=True)),
        "src/a/a.ts": "export const a = 1;\n",
        "src/index.html": '<script src="../boot.js"></script>',
        "boot.js": script,
    }
    frame = _validate(tmp_path, release_core, files)["frame"]
    assert frame["rules"]["REQUIRES"][1] == "PASS", frame
    windows = frame["windows"]["WINDOWS-ACCEPTED"]
    if writes:
        assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", frame
        assert [(window["file"], window["line"]) for window in windows] == [("boot.js", 1)]
    else:
        assert frame["rules"]["WINDOWS-ACCEPTED"][1] in {"PASS", "CONDITIONAL_PASS"}, frame
        assert not windows


def _writer_pattern() -> dict:
    pattern = {
        "id": "WINDOW-BOOT",
        "window_kind": "typescript_outside_script",
        "bound": {"paths": ["boot.js"]},
        "members": [
            {"path": "boot.js", "caller": "", "witness": {"global_names": ["Math"]}, "count": 1}
        ],
        "premise_id": "P-BOOT",
        "rationale": "Review this writer.",
        "authored_by": "agent",
        "decided_by": "architect",
        "approved_by": "owner",
    }
    encoded = json.dumps(pattern, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
    pattern["entry_digest"] = sha256(encoded.encode()).hexdigest()
    return pattern


@pytest.mark.parametrize("second_writer", [False, True])
def test_an_exact_page_writer_approval_does_not_cover_another_writer(
    tmp_path: Path, release_core: Path, second_writer: bool
) -> None:
    contract = _page_contract(premise=True)
    contract["declarations"]["window_patterns"] = [_writer_pattern()]
    page = '<script src="../boot.js"></script>'
    if second_writer:
        page += '<script src="../other.js"></script>'
    files = {
        "architecture-contract.json": json.dumps(contract),
        "src/a/a.ts": "export const a = 1;\n",
        "src/index.html": page,
        "boot.js": OUTSIDE,
    }
    if second_writer:
        files["other.js"] = OUTSIDE
    result = _validate(tmp_path, release_core, files)
    frame = result["frame"]
    expected = "FAIL" if second_writer else "CONDITIONAL_PASS"
    assert result["status"] == expected, result
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == expected, frame
    windows = frame["windows"]["WINDOWS-ACCEPTED"]
    assert (
        next(window for window in windows if window["file"] == "boot.js")["approval"]["premise_id"]
        == "P-BOOT"
    ), windows
    if second_writer:
        assert not next(window for window in windows if window["file"] == "other.js").get(
            "approval"
        ), windows
    else:
        assert {(row["kind"], row["subject"]) for row in frame["premises"]["WINDOWS-ACCEPTED"]} == {
            (PAGE_PREMISE["name"], PAGE_PREMISE["id"]),
            ("approved_window", "P-BOOT"),
        }, frame


@pytest.mark.parametrize("gap_first", [False, True])
def test_a_loaded_writer_fails_even_when_the_page_also_has_a_gap(
    tmp_path: Path, release_core: Path, gap_first: bool
) -> None:
    load = '<script src="../boot.js"></script>'
    gap = '<template><script src="../other.js"></script></template>'
    files = {
        "architecture-contract.json": json.dumps(_page_contract(premise=True)),
        "src/a/a.ts": "export const a = 1;\n",
        "src/index.html": gap + load if gap_first else load + gap,
        "boot.js": OUTSIDE,
    }
    result = _validate(tmp_path, release_core, files)
    frame = result["frame"]
    assert result["status"] == "FAIL", result
    assert any(window["file"] == "boot.js" for window in frame["windows"]["WINDOWS-ACCEPTED"])
    assert "uncertain HTML script context" in json.dumps(frame["scope_holds"]), frame


def test_an_unresolved_dynamic_page_load_is_not_pass(tmp_path: Path, release_core: Path) -> None:
    files = {
        "architecture-contract.json": json.dumps(_page_contract(premise=True)),
        "src/index.html": "<script>import(window.target);</script>",
        "src/a/a.ts": "export const a = 1;\n",
    }
    result = _validate(tmp_path, release_core, files)
    assert result["status"] == "UNKNOWN", result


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
        "src/index.html": '<script src="../boot.js"></script>',
        "boot.js": OUTSIDE,
    }
    frame = _validate(tmp_path, release_core, files)["frame"]
    assert runtime_status(frame, "NO-A-TO-B") == "FAIL", frame
    assert frame["violations"]["NO-A-TO-B"] >= 1, frame


def test_a_file_only_approval_is_refused_and_a_missing_witness_keeps_the_window_open(
    tmp_path: Path, release_core: Path
) -> None:
    """AD-2260: only a measured witness can close the window."""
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
        **_page_contract(premise=True),
        "declarations": {"window_approvals": [approval], "premises": [PAGE_PREMISE]},
    }
    files = {
        "architecture-contract.json": json.dumps(contract),
        "src/index.html": '<script src="../boot.js"></script>',
        "src/a/a.ts": "export const a = 1;\n",
        "boot.js": OUTSIDE,
    }
    refused = _validate(tmp_path / "legacy", release_core, files)
    assert refused["exit_code"] == 2, refused
    assert "window_approvals are retired" in json.dumps(refused), refused

    contract["declarations"] = {"window_patterns": [_writer_pattern()], "premises": [PAGE_PREMISE]}
    files["architecture-contract.json"] = json.dumps(contract)
    files["boot.js"] += "globalThis[unknown] = 1;\n"
    open_window = _validate(tmp_path / "typed", release_core, files)["frame"]
    assert open_window["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", open_window
    assert not open_window["windows"]["WINDOWS-ACCEPTED"][0].get("runtime_site"), open_window
    files["boot.js"] = "function broken(\n"
    result = _validate(tmp_path / "broken", release_core, files)
    assert "frame" in result, result
    broken = result["frame"]
    assert broken["rules"]["REQUIRES"][1] == "UNKNOWN", broken
    assert broken["rules"]["WINDOWS-ACCEPTED"][1] == "UNKNOWN", broken
    assert "cannot parse the script" in json.dumps(broken["scope_holds"]), broken
    assert not broken.get("windows", {}).get("WINDOWS-ACCEPTED"), broken


def test_a_data_src_attribute_cannot_hide_an_inline_writer(
    tmp_path: Path, release_core: Path
) -> None:
    frame = _validate(
        tmp_path,
        release_core,
        {"src/index.html": '<script data-src="x">globalThis.Math = 1;</script>'},
    )["frame"]
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", frame
    assert any(w["file"] == "src/index.html" for w in frame["windows"]["WINDOWS-ACCEPTED"])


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
