# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Write a marker-6 contract tree: a root node and a node for each directory of a component.

Consumer: the language builders of the tests (`rust_repository`, `contract_projects`).
This module knows the shape of a tree, not a language: the Cargo layout, the module files and the
project files stay with each builder. The builder gives each node its directory; the core checks
the nodes.
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

INTERFACE = "api"


def node(identifier: str, **fields: Any) -> dict[str, Any]:
    return {
        "schema": "archkeel-contract-6",
        "id": identifier,
        "responsibilities": ["Own this directory."],
        **fields,
    }


def operations(public: Any, reads_public: bool) -> dict[str, str]:
    """A public item `module:symbol` is the operation `symbol` of the node, bound to the item.

    A whole module in the list has no operation in v6. A rule that reads the public list needs
    it, so such a test must migrate; any other rule never reads it, so it is left out.
    """
    items = [item for item in public if ":" in item]
    assert not reads_public or len(items) == len(public), f"migrate the module items: {public}"
    found = {item.rsplit(":", 1)[-1]: item for item in items}
    assert len(found) == len(items), f"two public items with one name: {public}"
    return found


def provides(provided: dict[str, str]) -> list[dict[str, Any]]:
    """The one interface of a node: each operation name is bound to its written item."""
    return [
        {
            "id": INTERFACE,
            "operations": [{"name": name, "binding": item} for name, item in provided.items()],
        }
    ]


def grants(
    requires: list[dict[str, Any]], provided: dict[str, dict[str, str]]
) -> list[dict[str, Any]]:
    """A grant for each `requires` entry.

    The grant goes through the operations that its provider publishes. An entry that lists its own
    `through` items (`module:symbol`) narrows the grant to the operations bound to exactly those
    items. A whole module in the list has no operation in v6: it grants nothing.
    """
    found = []
    for need in requires:
        narrowed = need.get("through")
        operations = provided.get(need["component"], {})
        names = (
            # The exact item decides: a port at another module grants no operation of this one.
            [name for item in narrowed for name, bound in operations.items() if bound == item]
            if narrowed is not None
            else list(operations)
        )
        found.append({**need, "through": [f"{INTERFACE}.{name}" for name in names]})
    return found


def write_tree(root: Path, root_node: dict[str, Any], nodes: dict[str, dict[str, Any]]) -> None:
    """Write `.archkeel.json` in `root`, and one in each directory of `nodes`."""
    (root / ".archkeel.json").write_text(json.dumps(root_node))
    for directory, document in nodes.items():
        (root / directory).mkdir(parents=True, exist_ok=True)
        (root / directory / ".archkeel.json").write_text(json.dumps(document))
