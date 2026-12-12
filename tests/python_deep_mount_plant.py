# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The shared words of the facade plant: the component graph page, the project file and the rules.

The three-level mount tree that this module once built is retired with the mounts.
"""

from __future__ import annotations

from typing import Any

GRAPH = (
    "# Target\n\n<!-- archkeel-component-graph -->\n```mermaid\ngraph TD\n    main --> app\n```\n"
)
PROJECT = '[project]\nname = "pkg"\nversion = "0.1.0"\nrequires-python = ">=3.11"\n'


def rules(source: str) -> list[dict[str, Any]]:
    return [
        {
            "id": "INTERFACE-BOUNDARY",
            "kind": "interface_boundary",
            "decided_by": "agent",
            "rationale": "Callers use the declared API.",
            "provenance": ["docs/target.md"],
            "include_type_checking": True,
        },
        {
            "id": "NO-CYCLES",
            "kind": "no_component_cycles",
            "decided_by": "agent",
            "rationale": "Dependencies run one way.",
            "provenance": ["docs/target.md"],
        },
        {
            "id": "REQUIRES-COMPLETE",
            "kind": "complete_requires",
            "decided_by": "agent",
            "rationale": "Each import is declared.",
            "provenance": ["docs/target.md"],
        },
        {
            "id": "ASSIGNMENT-COMPLETE",
            "kind": "complete_assignment",
            "source": source,
            "decided_by": "agent",
            "rationale": "Each module has an owner.",
            "provenance": ["docs/target.md"],
        },
    ]
