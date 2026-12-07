# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Write a marker-6 contract tree: a root node and a node for each directory of a component.

Consumer: the language builders of the tests (`rust_repository`, `v6_projects`). This module knows
the shape of a tree, not a language: the Cargo layout, the module files and the project files stay
with each builder. A node that the builder passes in is written as it is; the core checks it.
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

SCHEMA = "archkeel-contract-6"


def node(identifier: str, **fields: Any) -> dict[str, Any]:
    return {
        "schema": SCHEMA,
        "id": identifier,
        "responsibilities": ["Own this directory."],
        **fields,
    }


def rule(identifier: str, kind: str, provenance: list[str], **fields: Any) -> dict[str, Any]:
    return {
        "id": identifier,
        "kind": kind,
        "rationale": "The fixture states this rule.",
        "provenance": provenance,
        "decided_by": "architect",
        **fields,
    }


def provides(operations: dict[str, str], interface: str = "api") -> list[dict[str, Any]]:
    """One interface: each operation name is bound to the written item `module:symbol`."""
    return [
        {
            "id": interface,
            "operations": [{"name": name, "binding": item} for name, item in operations.items()],
        }
    ]


def grant(component: str, rationale: str, through: list[str]) -> dict[str, Any]:
    return {"component": component, "rationale": rationale, "through": through}


def write_tree(root: Path, root_node: dict[str, Any], nodes: dict[str, dict[str, Any]]) -> None:
    """Write `.archkeel.json` in `root` and, for each directory in `nodes`, in that directory."""
    (root / ".archkeel.json").write_text(json.dumps(root_node))
    for directory, document in nodes.items():
        (root / directory).mkdir(parents=True, exist_ok=True)
        (root / directory / ".archkeel.json").write_text(json.dumps(document))
