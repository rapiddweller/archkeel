# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A proven violation stays FAIL beside an own-state window (AD-2260 rules 6, 9 and 10).

The matrix of the own-state rule: a class that only its own module constructs reads no window
(valid); a class that another module names reads a window at its write (violation, reason
`escaped_write`); a proven import violation beside that window stays FAIL, because FAIL > UNKNOWN
(proven + incomplete); without the violation the same window leaves the written rule at PASS and
only the window rule FAILs (missing evidence). Each case runs the real core on a marker-6 tree.
"""

from __future__ import annotations

import contextlib
import io
import json
import subprocess
from pathlib import Path

import pytest
from test_cli_contract_python_own_state_writes import GIT

from archkeel.cli import core_only

FORBID = {
    "id": "NO-SECRET",
    "kind": "forbidden_dependency",
    "source": "app.client",
    "target": "app.secret",
    "include_type_checking": True,
    "rationale": "The client must not read the secret.",
    "provenance": ["docs/target.md"],
    "decided_by": "architect",
}
OWN = "class Box:\n    def __init__(self, v):\n        self.v = v\n\n\nvalue = Box(1)\n"
KEPT = "x = 1\n"  # no other module names the class: it is only constructed in its own module
NAMED = "from app.box import Box\nvalue = Box\n"  # the class name stands outside a construction
IMPORT = "import app.secret\n"


def frame(binary: Path, root: Path, client: str, user: str, *, owner: str = OWN) -> dict:
    tree = {
        "src/app/__init__.py": "",
        "src/app/box.py": owner,
        "src/app/secret.py": "VALUE = 1\n",
        "src/app/client.py": client,
        "src/app/user.py": user,
        "docs/target.md": "# Target\n",
        "archkeel.toml": '[scan]\nlanguage = "python"\nroots = ["src"]\nnamespace = "app"\n'
        'python = "3.12"\n',
        "pyproject.toml": '[project]\nrequires-python = ">=3.11"\n',
        ".archkeel.json": json.dumps(
            {
                "schema": "archkeel-contract-6",
                "id": "app",
                "responsibilities": ["Own it."],
                "rules": [FORBID],
            }
        ),
    }
    for name, text in tree.items():
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        (root / name).write_text(text)
    for step in (["init", "-q"], ["add", "-A"], ["commit", "-qm", "tree"]):
        subprocess.run(["git", "-C", str(root), *step], check=True, env=GIT)
    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(core_only, "locate_core", lambda: binary)
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            core_only.run(["validate", "--root", str(root), "--json"])
    return json.loads(output.getvalue())["frame"]


def box_windows(found: dict) -> list[int]:
    rows = found["windows"].get("WINDOWS-ACCEPTED", [])
    return sorted(row["line"] for row in rows if row.get("file") == "src/app/box.py")


def verdicts(found: dict) -> dict[str, str]:
    return {name: row[1] for name, row in found["rules"].items()}


def test_valid_a_proven_own_state_and_no_violation_is_pass(
    release_core: Path, tmp_path: Path
) -> None:
    found = frame(release_core, tmp_path, "VALUE = 1\n", KEPT)
    assert box_windows(found) == []
    assert verdicts(found)["NO-SECRET"] == "PASS" and found["status"] == "PASS", found["rules"]


def test_missing_evidence_a_named_class_leaves_the_rule_pass_and_the_window_rule_fail(
    release_core: Path, tmp_path: Path
) -> None:
    found = frame(release_core, tmp_path, "VALUE = 1\n", NAMED)
    assert box_windows(found) == [3], found["windows"]
    assert verdicts(found)["NO-SECRET"] == "PASS"
    assert verdicts(found)["WINDOWS-ACCEPTED"] == "FAIL" and found["status"] == "FAIL"
    [row] = [r for r in found["windows"]["WINDOWS-ACCEPTED"] if r.get("file") == "src/app/box.py"]
    assert row["cause"].startswith("escaped_write"), row["cause"]


def test_proven_violation_with_an_incomplete_write_elsewhere_stays_fail(
    release_core: Path, tmp_path: Path
) -> None:
    found = frame(release_core, tmp_path, IMPORT, NAMED)
    assert box_windows(found) == [3], "the own-state window is present beside the violation"
    assert verdicts(found)["NO-SECRET"] == "FAIL", found["rules"]
    assert found["status"] == "FAIL"
    assert any(
        row["source"] == "app.client" and row["target"] == "app.secret"
        for row in found["details"]["NO-SECRET"]
    )


def test_proven_violation_without_the_window_is_the_same_fail(
    release_core: Path, tmp_path: Path
) -> None:
    """Mutation of the plant: no other module names the class, so no window; the same FAIL."""
    found = frame(release_core, tmp_path, IMPORT, KEPT)
    assert box_windows(found) == []
    assert verdicts(found)["NO-SECRET"] == "FAIL"


PLAIN = "class Box:\n    def __init__(self):\n        self.v = 1\n"
CONSTRUCT = "from app.box import Box\nBox()\n"


def test_plain_construction_alone_keeps_the_write_local(release_core: Path, tmp_path: Path) -> None:
    found = frame(release_core, tmp_path, CONSTRUCT, KEPT, owner=PLAIN)
    assert box_windows(found) == []
    assert found["status"] == "PASS"


def test_class_pattern_can_recover_the_constructor_and_change_a_foreign_receiver(
    release_core: Path, tmp_path: Path
) -> None:
    client = (
        CONSTRUCT
        + """
from inspect import currentframe
from operator import getitem
from types import FrameType

class Other: pass
other = Other()
match currentframe():
    case FrameType(f_globals=namespace):
        match getitem(namespace, "Box"):
            case object(__init__=init): init(other)
"""
    )
    found = frame(release_core, tmp_path, client, KEPT, owner=PLAIN)
    assert box_windows(found) == [3], found["windows"]
    assert verdicts(found)["WINDOWS-ACCEPTED"] == "FAIL"
