# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-1440: every Python part of a system holds the built-in rule, each under its own key."""

from __future__ import annotations

import json
from pathlib import Path

import pytest
from core_support import run
from test_cli_native_python_imports import BASE, project

from archkeel.cli import core_only


def test_two_python_parts_keep_each_verdict_of_the_built_in_rule(
    release_core: Path, tmp_path: Path
) -> None:
    root = project(tmp_path, {**BASE, "src/app/client.py": "VALUE = __import__('datetime')\n"})
    contract = (root / "architecture-contract.json").read_text()
    parts = []
    for name in ("one", "two"):
        own = json.loads(contract)
        own["rules"] = [{**rule, "id": f"{name}-{rule['id']}"} for rule in own["rules"]]
        (root / f"{name}-contract.json").write_text(json.dumps(own))
        config = (root / "archkeel.toml").read_text()
        config = config.replace("architecture-contract.json", f"{name}-contract.json")
        (root / f"{name}.toml").write_text(config)
        parts.append(
            {
                "id": name,
                "title": f"Part {name}",
                "config": f"{name}.toml",
                "responsibilities": [f"Part {name} checks the app."],
                "forbidden_responsibilities": ["Checking another part."],
                "provides": [f"The result of {name}."],
            }
        )
    document = {
        "schema_version": "archkeel-system-contract-1",
        "kind": "system",
        "title": "Fixture",
        "parts": parts,
        "interfaces": [],
        "rules": [],
    }
    (root / "system.json").write_text(json.dumps(document))
    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(core_only, "locate_core", lambda: release_core)
        code, result = run("validate", "--root", str(root), "--config", "system.json")
    assert result.get("refusal") is None, result.get("refusal")
    rules = result["frame"]["rules"]
    assert rules["one:STRING-IMPORT"][1] == rules["two:STRING-IMPORT"][1] == "FAIL"
    assert (code, result["status"]) == (1, "FAIL")
