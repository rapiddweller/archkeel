# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The CLI refuses contract fields that do not enforce an architecture decision.

Not claimed: the 3.17 JSON schema accepts the flat contract of `F-architecture`. The flat
contract and its schema are retired; the nodes of a v6 tree are checked by the core at load.
"""

import json
import subprocess
from pathlib import Path

import pytest
from contract_projects import project, rule
from test_cli_core_only_scan import command

FIELDS = [
    ("role", True),
    ("namespace", True),
    ("capability_id", True),
    ("spot_owners", False),
    ("paths", False),
    ("modules", False),
    ("public_commands", False),
    ("review_scopes", False),
    ("capabilities", False),
]


def _project(root: Path, field: str | None = None, component: bool = True) -> Path:
    declarations = {field: []} if field and not component else None
    assign = rule("ASSIGN", "complete_assignment", source="app")
    tree = project(
        root, "python", {"src/app/__init__.py": ""}, rules=[assign], declarations=declarations
    )
    if field and component:
        node = tree / ".archkeel.json"
        data = json.loads(node.read_text())
        data[field] = "retired"
        node.write_text(json.dumps(data))
        git = ["git", "-C", str(tree), "-c", "user.name=t", "-c", "user.email=t@t"]
        subprocess.run([*git, "commit", "-qam", "retired field"], check=True)
    return tree


def test_the_control_tree_loads(core_binary: Path, tmp_path: Path) -> None:
    done = command(core_binary, _project(tmp_path), "--json")
    result = json.loads(done.stdout)
    assert not result.get("refusal"), result
    assert result.get("frame"), result


@pytest.mark.parametrize(("field", "component"), FIELDS)
def test_retired_field_is_refused_by_the_cli(
    core_binary: Path, tmp_path: Path, field: str, component: bool
) -> None:
    done = command(core_binary, _project(tmp_path, field, component), "--json")
    assert done.returncode == 2, done.stdout + done.stderr
    result = json.loads(done.stdout)
    assert result["outcome"] == "command_refused" and "frame" not in result, result
    message = result["refusal"]["message"]
    # A node names the unknown field; the declarations block names only its own mismatch.
    assert (f"unknown field `{field}`" if component else "declarations fields mismatch") in message
