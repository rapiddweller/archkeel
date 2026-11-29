# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-1640: a trojan horse site that a declared reach bounds no longer hides `typing.Any`.

A `**o.__dict__` read, a store of `sys.modules['cx_Oracle']` and an `exec` on a fresh dict are no
change of `typing.Any` (CPython runs each plant). Each is a trojan horse site, so the found `Any`
stays held until the contract declares the site with a reach that changes nothing. A declared site
that changes a name, or a store of `Any`, leaves the identity unproven.
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
import typing
from pathlib import Path
from typing import Any

import pytest
from test_cli_native_python_imports import project, rows, verdict
from test_cli_python_gap_effects import FILES, RULES
from test_cli_python_profile_limits import CONSTRUCT

PAGE = "src/app/client/page.py"
GIT = {
    **os.environ,
    "GIT_AUTHOR_NAME": "t",
    "GIT_AUTHOR_EMAIL": "t@t",
    "GIT_COMMITTER_NAME": "t",
    "GIT_COMMITTER_EMAIL": "t@t",
}
RULE = {**CONSTRUCT, "id": "NO-ANY", "constructs": ["any_annotation"]}
TAIL = "from typing import Any\nx: Any = None\n"
SITES = {
    "dict-splat-read": (
        "class O:\n    def __init__(self):\n        self.a = 1\nvalue = dict(**O().__dict__)\n"
        + TAIL
    ),
    "sys-modules-other-name": "import sys\nsys.modules['cx_Oracle'] = object()\n" + TAIL,
    "exec-on-a-fresh-namespace": "exec('value = 1', {})\n" + TAIL,
}


def scan(binary: Path, root: Path, source: str, declared: list[dict[str, Any]]) -> dict[str, Any]:
    project(root, {**FILES, PAGE: source}, contract_rules=[*RULES, RULE])
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["schema_version"] = "3.20.0"
    contract["declarations"] = {"trojan_horse_reach": declared}
    path.write_text(json.dumps(contract))
    subprocess.run(["git", "-C", str(root), "commit", "-qam", "reach"], check=True, env=GIT)
    return verdict(binary, root)


def declarations(frame: dict[str, Any], **fields: Any) -> list[dict[str, Any]]:
    """One declaration for each trojan horse gap of the frame: it loads and changes nothing."""
    found = []
    for gap in frame["collection_gaps"]:
        reason = gap["reason"]
        if not reason.startswith(("dynamic_import: ", "import_system_change: ")):
            continue
        for evidence in gap["evidence"]:
            line = frame["locations"][evidence]["line"]
            found.append(
                {
                    "id": f"D-{len(found)}",
                    "module": gap["subjects"][0],
                    "name": reason.split(": ", 1)[1],
                    "line": line,
                    "loads": [],
                    "changes": [],
                    "rationale": "The site is bounded by its text.",
                    "provenance": ["p"],
                    **fields,
                }
            )
    return found


def cpython_keeps_typing_any(root: Path, source: str) -> bool:
    (root / "page.py").write_text(source)
    code = "import typing, page; print(repr(typing.Any))"
    done = subprocess.run(
        [sys.executable, "-I", "-c", f"import sys; sys.path.insert(0, '.'); {code}"],
        cwd=root,
        capture_output=True,
        text=True,
        check=True,
    )
    return done.stdout.strip() == repr(typing.Any)


@pytest.mark.parametrize("name", sorted(SITES))
def test_a_declared_site_that_changes_nothing_lets_the_found_any_fail(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    source = SITES[name]
    (tmp_path / "py").mkdir()
    # CPython: the plant leaves `typing.Any` as the interpreter ships it.
    assert cpython_keeps_typing_any(tmp_path / "py", source)
    undeclared = scan(release_core, tmp_path / "a", source, [])
    # No declaration: the site holds the rule; the found `Any` is no FAIL.
    assert rows(undeclared)["NO-ANY"] == "UNKNOWN", undeclared["frame"]["explained"]
    declared = declarations(undeclared["frame"])
    assert declared, undeclared["frame"]["collection_gaps"]
    result = scan(release_core, tmp_path / "b", source, declared)
    assert rows(result)["NO-ANY"] == "FAIL", result["frame"]["explained"]


@pytest.mark.parametrize("name", sorted(SITES))
def test_a_declared_site_that_changes_a_name_leaves_the_identity_unproven(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    undeclared = scan(release_core, tmp_path / "a", SITES[name], [])
    declared = declarations(undeclared["frame"], changes=["app.client.page"])
    result = scan(release_core, tmp_path / "b", SITES[name], declared)
    assert rows(result)["NO-ANY"] == "UNKNOWN", result["frame"]["explained"]


def test_a_declared_site_does_not_free_a_store_of_any(release_core: Path, tmp_path: Path) -> None:
    source = "import typing\nexec('value = 1', {})\ntyping.Any = object\n" + TAIL
    undeclared = scan(release_core, tmp_path / "a", source, [])
    result = scan(release_core, tmp_path / "b", source, declarations(undeclared["frame"]))
    assert rows(result)["NO-ANY"] == "UNKNOWN", result["frame"]["explained"]
