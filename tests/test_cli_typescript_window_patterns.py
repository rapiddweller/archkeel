# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-1820: the browser approval follows exact sites and their live facts."""

from __future__ import annotations

import json
from hashlib import sha256
from pathlib import Path

import pytest
from test_cli_core_only_scan import command
from test_cli_core_uml_review import ONE, RULE, TS, component, entity, project, uml

ACCEPTANCE = "WINDOWS-ACCEPTED"
SOURCE = "src/a/one.ts"
BODY = "Math.abs(-1);\n"
WRITER = "outside.js"
WRITE = "globalThis.Math = { abs: () => 42 }; globalThis.Number = () => 43;\n"
PAGE = '<script type="module" src="./app.js"></script>\n'


def scan(core: Path, root: Path) -> dict:
    done = command(core, root, "--json")
    result = json.loads(done.stdout)
    assert "frame" in result, (result, done.stderr)
    return result["frame"]


def entry(
    root: Path,
    before: dict,
    *,
    inputs: tuple[str, ...] = ("app.js", "index.html"),
    absent_inputs: tuple[str, ...] = (),
    bound: dict | None = None,
) -> dict:
    (window,) = before["windows"][ACCEPTANCE]
    site = window["pattern_site"]
    pattern = {
        "id": "PAGE-GLOBALS",
        "premise_id": "P-PAGE-GLOBALS",
        "window_kind": site["window_kind"],
        "bound": {"modules": [ONE]} if bound is None else bound,
        "browser": {
            "entry": "index.html",
            "inputs": {path: sha256((root / path).read_bytes()).hexdigest() for path in inputs},
            "pages_digest": site["pages_digest"],
            "globals": ["Math"],
        },
        "members": [{key: site[key] for key in ("module", "path", "anchor", "witness")}],
        "decided_by": "agent",
        "authored_by": "agent",
        "approved_by": "lead",
        "rationale": "The entry loads only the reviewed script.",
    }
    if absent_inputs:
        pattern["browser"]["absent_inputs"] = list(absent_inputs)
    content = json.dumps(pattern, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
    pattern["entry_digest"] = sha256(content.encode()).hexdigest()
    return pattern


def browser_project(root: Path) -> Path:
    return project(
        root,
        (
            TS,
            {
                "tsconfig.json": "{}",
                SOURCE: BODY,
                "src/b/t.ts": "export {};\n",
                "index.html": PAGE,
                "app.js": BODY,
                WRITER: WRITE,
            },
            [component("a", ["app.src.a"]), component("b", ["app.src.b"])],
            uml([entity("one", ONE, "typescript")], []),
        ),
        RULE,
    )


def write_pattern(root: Path, pattern: dict) -> None:
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["schema_version"] = "3.25.0"
    contract.setdefault("declarations", {})["window_patterns"] = [pattern]
    path.write_text(json.dumps(contract))


@pytest.mark.parametrize("prefix", ["", "\n\n"], ids=["unchanged", "line-shift"])
def test_a_pattern_accepts_only_the_reviewed_window(
    release_core: Path, tmp_path: Path, prefix: str
) -> None:
    root = browser_project(tmp_path)
    before = scan(release_core, root)
    assert before["rules"][ACCEPTANCE][1] == "UNKNOWN"
    write_pattern(root, entry(root, before))
    (root / SOURCE).write_text(prefix + BODY)
    after = scan(release_core, root)
    (window,) = after["windows"][ACCEPTANCE]
    assert "diagnosis" not in window
    assert after["window_patterns"][ACCEPTANCE]["PAGE-GLOBALS"] == {
        "expected": 1,
        "accepted": {"count": 1, "ids": [window["id"]]},
    }
    assert after["rules"][ACCEPTANCE][1] == "PASS"
    approval = after["premises"][ACCEPTANCE][0]["approval"]
    assert approval["premise_id"] == "P-PAGE-GLOBALS"
    assert approval["decided_by"] == "agent"
    assert after["premises"]["REQUIRES"][0]["approval"] == approval
    (uml_row,) = [rule for rule, (kind, _) in after["rules"].items() if kind == "uml_target"]
    assert after["premises"][uml_row][0]["approval"] == approval
    text = command(release_core, root, "--text", "--all").stdout
    assert "PAGE-GLOBALS: 1 accepted, 1 expected" in text
    assert "PASS under assumption P-PAGE-GLOBALS" in text
    assert "src/a/one.ts:" in text


def test_an_exact_window_cannot_match_outside_its_approved_owner(
    release_core: Path, tmp_path: Path
) -> None:
    root = browser_project(tmp_path)
    before = scan(release_core, root)
    pattern = entry(root, before, bound={"component": "B"})
    write_pattern(root, pattern)
    after = scan(release_core, root)
    assert after["rules"][ACCEPTANCE][1] == "UNKNOWN"
    assert after["window_patterns"][ACCEPTANCE]["PAGE-GLOBALS"] == {
        "expected": 1,
        "accepted": {"count": 0, "ids": []},
    }


def test_a_browser_pattern_without_its_bound_is_refused(release_core: Path, tmp_path: Path) -> None:
    root = browser_project(tmp_path)
    pattern = entry(root, scan(release_core, root))
    del pattern["bound"]
    write_pattern(root, pattern)
    done = command(release_core, root, "--json")
    assert done.returncode == 2, done.stdout
    assert not json.loads(done.stdout)["frame"]["rules"], done.stdout
