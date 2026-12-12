# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Written page loads bound the application scope (AD-2460)."""

import json
from hashlib import sha256
from pathlib import Path

import pytest
from core_support import runtime_status
from test_collector_false_pass_sources import ROOT_NODE
from ts_validate import _validate
from v6_tree import node

pytestmark = pytest.mark.usefixtures("typescript_compiler")

OUTSIDE = "globalThis.Math = { max() { return 7; } };\n"
PAGE_PREMISE = {
    "id": "P-STATIC-PAGES",
    "name": "static_pages_served_from_their_directory",
    "rationale": "The pages are served from their directories.",
    "provenance": ["README.md"],
}


def _page_contract(*, premise: bool) -> dict:
    """The root node; it declares the page premise when `premise` is true."""
    declarations = {"premises": [PAGE_PREMISE]} if premise else {}
    return {**ROOT_NODE, "declarations": declarations}


@pytest.mark.parametrize("opaque", [False, True])
def test_selected_inline_assembly_keeps_runtime_inventory_incomplete(
    tmp_path: Path, release_core: Path, opaque: bool
) -> None:
    first = "let shared = 0;\n"
    second = (
        'shared = 2;\n[]["filter"]["constructor"]("globalThis.planted = 1")();\n'
        if opaque
        else "shared = 2;\nwindow.actual = 1;\n"
    )
    artifact = f"(function () {{\n{first}\n{second}}})();\n"
    manifest = {
        "artifact": "out.js",
        "prefix": "(function () {\n",
        "separator": "\n",
        "suffix": "})();\n",
        "parts": ["src/a/a.ts", "src/b/b.ts"],
    }
    files = {
        "archkeel.toml": (
            '[scan]\nlanguage = "typescript"\nroots = ["src"]\nnamespace = "app"\n'
            'tsconfig = "tsconfig.json"\n'
            'assembly_manifest = "assembly.json"\nassembly_page = "src/index.html"\n'
        ),
        ".archkeel.json": json.dumps(_page_contract(premise=True)),
        "src/a/a.ts": first,
        "src/b/b.ts": second,
        "assembly.json": json.dumps(manifest),
        "out.js": artifact,
        "src/index.html": f"<script>{artifact}</script>",
    }
    frame = _validate(tmp_path, release_core, files)["frame"]
    assert frame["window_inventory"]["WINDOWS-ACCEPTED"]["complete"] is False, frame
    windows = frame.get("windows", {}).get("WINDOWS-ACCEPTED", [])
    sites = [(window.get("runtime_site") or {}).get("path") for window in windows]
    assert "src/a/a.ts" not in sites, frame
    if not opaque:
        assert "src/b/b.ts" in sites, frame
    else:
        assert frame["rules"]["WINDOWS-ACCEPTED"][1] != "PASS", frame


@pytest.mark.parametrize(
    ("premise", "status"),
    [(True, "FAIL"), (False, "UNKNOWN")],
)
def test_a_page_loads_a_writer_only_under_the_static_page_premise(
    tmp_path: Path, release_core: Path, premise: bool, status: str
) -> None:
    files = {
        ".archkeel.json": json.dumps(_page_contract(premise=premise)),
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
        ".archkeel.json": json.dumps(_page_contract(premise=True)),
        "src/a/a.ts": "export const a = 1;\n",
        "src/index.html": "<html><body>No scripts.</body></html>",
        "other/boot.js": OUTSIDE,
    }
    frame = _validate(tmp_path, release_core, files)["frame"]
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "PASS", frame
    assert not frame.get("windows", {}).get("WINDOWS-ACCEPTED"), frame


def _writer_pattern(site: dict) -> dict:
    pattern = {
        "id": "WINDOW-BOOT",
        "window_kind": "typescript_outside_script",
        "site": {key: site[key] for key in ("path", "caller", "witness")},
        "premise_id": "P-BOOT",
        "rationale": "Review this writer.",
        "authored_by": "agent",
        "decided_by": "architect",
        "approved_by": "owner",
    }
    encoded = json.dumps(pattern, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
    pattern["entry_digest"] = sha256(encoded.encode()).hexdigest()
    return pattern


@pytest.mark.parametrize(
    ("change", "verdict", "matched_count"),
    [
        ("none", "FAIL", 1),
        ("value", "FAIL", 0),
        # Two identical writers: the pattern names the same operation twice, so it covers neither.
        ("same_global", "FAIL", 2),
        ("other_script", "FAIL", 1),
    ],
)
def test_a_page_writer_approval_covers_only_the_reviewed_operation(
    tmp_path: Path, release_core: Path, change: str, verdict: str, matched_count: int
) -> None:
    contract = _page_contract(premise=True)
    files = {
        ".archkeel.json": json.dumps(contract),
        "src/a/a.ts": "export const a = 1;\n",
        "src/index.html": '<script src="../boot.js"></script>',
        "boot.js": OUTSIDE,
    }
    before = _validate(tmp_path / "before", release_core, files)["frame"]
    [original] = before["windows"]["WINDOWS-ACCEPTED"]
    contract["declarations"]["window_patterns"] = [_writer_pattern(original["runtime_site"])]
    files[".archkeel.json"] = json.dumps(contract)
    if change == "value":
        files["boot.js"] = OUTSIDE.replace("return 7", "return 8")
    elif change == "same_global":
        files["boot.js"] = OUTSIDE.rstrip() + " " + OUTSIDE
    elif change == "other_script":
        files["src/index.html"] += '<script src="../other.js"></script>'
        files["other.js"] = OUTSIDE
    result = _validate(tmp_path / "after", release_core, files)
    frame = result["frame"]
    assert result["status"] == verdict, result
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == verdict, frame
    windows = frame["windows"]["WINDOWS-ACCEPTED"]
    # The pattern carries no human authorization, so the core rejects it (AD-2260 rule 9: an
    # unapproved window is its own FAIL). A rejected approval shows which window it was bound to.
    assert not [window for window in windows if "approval" in window], windows
    matched = [window for window in windows if window.get("rejected_approvals")]
    assert len(matched) == matched_count, windows
    reason = "ambiguous_operation" if change == "same_global" else "human_authorization_missing"
    assert all(window["rejected_approvals"][0]["reason"] == reason for window in matched), windows
    assert len(windows) == (2 if change in {"same_global", "other_script"} else 1), windows
    if matched_count == 1:
        assert matched[0]["id"] == original["id"], windows


@pytest.mark.parametrize("gap_first", [False, True])
def test_a_loaded_writer_fails_even_when_the_page_also_has_a_gap(
    tmp_path: Path, release_core: Path, gap_first: bool
) -> None:
    load = '<script src="../boot.js"></script>'
    gap = '<template><script src="../other.js"></script></template>'
    files = {
        ".archkeel.json": json.dumps(_page_contract(premise=True)),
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
        ".archkeel.json": json.dumps(_page_contract(premise=True)),
        "src/index.html": "<script>import(window.target);</script>",
        "src/a/a.ts": "export const a = 1;\n",
    }
    result = _validate(tmp_path, release_core, files)
    assert result["status"] == "UNKNOWN", result


def test_a_forbidden_import_still_fails_beside_an_outside_script(
    tmp_path: Path, release_core: Path
) -> None:
    forbidden = {
        **ROOT_NODE["rules"][0],
        "id": "NO-A-TO-B",
        "kind": "forbidden_dependency",
        "source": "app.src.a",
        "target": "app.src.b",
        "include_type_checking": True,
    }
    contract = {**ROOT_NODE, "rules": [*ROOT_NODE["rules"], forbidden]}
    files = {
        ".archkeel.json": json.dumps(contract),
        "src/a/a.ts": 'import { hidden } from "../b/b";\nexport const a = hidden();\n',
        "src/index.html": '<script src="../boot.js"></script>',
        "boot.js": OUTSIDE,
    }
    frame = _validate(tmp_path, release_core, files)["frame"]
    assert runtime_status(frame, "NO-A-TO-B") == "FAIL", frame
    assert frame["violations"]["NO-A-TO-B"] >= 1, frame


def test_the_operation_can_be_reviewed_without_a_global_name(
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
        ".archkeel.json": json.dumps(contract),
        "src/index.html": '<script src="../boot.js"></script>',
        "src/a/a.ts": "export const a = 1;\n",
        "boot.js": OUTSIDE,
    }
    refused = _validate(tmp_path / "legacy", release_core, files)
    assert refused["exit_code"] == 2, refused
    assert "window_approvals are retired" in json.dumps(refused), refused

    contract = _page_contract(premise=True)
    files[".archkeel.json"] = json.dumps(contract)
    files["boot.js"] = "globalThis[location.hostname] = 1;\n"
    open_window = _validate(tmp_path / "opaque", release_core, files)["frame"]
    assert open_window["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", open_window
    [window] = open_window["windows"]["WINDOWS-ACCEPTED"]
    assert window["window_kind"] == "typescript_outside_script"
    legacy = _writer_pattern(
        {"path": "boot.js", "caller": "", "witness": {"global_names": ["Math"]}}
    )
    contract["declarations"]["window_patterns"] = [legacy]
    files[".archkeel.json"] = json.dumps(contract)
    refused = _validate(tmp_path / "name-only", release_core, files)
    assert refused["exit_code"] == 2 and "refusal" in refused, refused
    site = window["runtime_site"]
    assert "exact_operation" in site["witness"], window
    contract["declarations"]["window_patterns"] = [_writer_pattern(site)]
    files[".archkeel.json"] = json.dumps(contract)
    approved = _validate(tmp_path / "typed", release_core, files)["frame"]
    # The typed pattern binds to the window but carries no human authorization: the core rejects it,
    # the window stays its own FAIL (AD-2260 rule 9) and the run never passes.
    assert approved["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", approved
    [bound] = approved["windows"]["WINDOWS-ACCEPTED"]
    assert bound["rejected_approvals"][0]["reason"] == "human_authorization_missing", bound
    files["boot.js"] += "void globalThis;\n"
    incomplete = _validate(tmp_path / "incomplete", release_core, files)["frame"]
    # The unmeasured operation holds the door rule (UNKNOWN); the unapproved window is its own FAIL.
    assert incomplete["rules"]["REQUIRES"][1] == "UNKNOWN", incomplete
    assert incomplete["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL", incomplete
    assert len(incomplete["windows"]["WINDOWS-ACCEPTED"]) == 1, incomplete
    assert "cannot measure the global operation in boot.js:2" in json.dumps(
        incomplete["scope_holds"]
    )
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


def test_validate_checks_the_process_exit_code(
    tmp_path: Path, release_core: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    import ts_validate

    monkeypatch.setattr(ts_validate, "run", lambda *args: (0, {"exit_code": 2}))
    with pytest.raises(AssertionError):
        _validate(tmp_path, release_core, {}, expected_exit=2)


def test_the_core_refuses_retired_boundary_types(tmp_path: Path, release_core: Path) -> None:
    symbols = {
        **ROOT_NODE["rules"][0],
        "id": "TYPES",
        "kind": "boundary_types",
        "source": "app.src.a",
    }
    contract = {**ROOT_NODE, "rules": [*ROOT_NODE["rules"], symbols]}
    result = _validate(
        tmp_path,
        release_core,
        {".archkeel.json": json.dumps(contract)},
        expected_exit=2,
    )
    assert result["outcome"] == "command_refused"
    assert result["exit_code"] == 2
    assert result["status"] is None
    assert "frame" not in result
    text = result["refusal"]["message"]
    assert "TYPES" in text and "boundary_types" in text
    assert "removed in 5.0" in text
    assert "use public to declare the interface and a type checker" in text


def _interface(tmp_path: Path, release_core: Path, use: str, public: list[str]) -> dict:
    rule = {**ROOT_NODE["rules"][0], "id": "IFACE", "kind": "interface_boundary"}
    contract = {**ROOT_NODE, "rules": [*ROOT_NODE["rules"], rule]}
    files = {
        ".archkeel.json": json.dumps(contract),
        "src/b/.archkeel.json": json.dumps(node("b", modules=public)),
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
    assert result["exit_code"] == 2 and "frame" not in result, result
    assert "ModulePath does not accept" in text and entry in text, text
