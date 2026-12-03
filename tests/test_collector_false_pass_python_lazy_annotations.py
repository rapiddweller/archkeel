# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""AD-2260 rule 14: Python boundary types are refused before collection."""

import json
from pathlib import Path

from test_cli_core_only_scan import command
from test_cli_native_python_imports import RULE, project

from archkeel.cli.core_words import plain


def test_python_boundary_types_are_refused(release_core: Path, tmp_path: Path) -> None:
    rule = {**RULE, "id": "API-TYPES", "kind": "boundary_types", "source": "app"}
    root = project(tmp_path, {"src/app/__init__.py": ""}, contract_rules=[rule])
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    contract["schema_version"] = "3.26.0"
    path.write_text(json.dumps(contract))
    result = command(release_core, root, "--json")
    envelope = json.loads(result.stdout)
    assert result.returncode == 2
    assert "rules[0] (API-TYPES).kind boundary_types: removed in 5.0" in str(envelope["refusal"])
    assert "use public to declare the interface and a type checker to check its types" in str(
        envelope["refusal"]
    )
    assert "frame" not in envelope


def test_the_text_output_names_the_remedies_of_a_python_project() -> None:
    """The core names no language; the shell says the remedy for a Python project (AD-802)."""
    # AD-802 (#1523): the remedy of a late class annotation, in the words of a Python project.
    late = (
        "app.api.Box.f:x (lazy_class_namespace: object (the class namespace can hold the name when"
        " the annotation is evaluated: narrow the version range of the project, make the"
        " annotations strings, or remove the namespace write))"
    )
    assert plain(late) == (
        "app.api.Box.f:x (lazy class annotation: object (the class namespace can hold the name"
        " when the annotation is evaluated: narrow requires-python below 3.14, add"
        " `from __future__ import annotations`, or remove the namespace write))"
    )
