# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A public entry that only a declared signature reaches (AD-580, #880).

The component `lib` publishes `Item` and the function `make`. `make(item: Item)` names `Item`,
and nobody outside `lib` imports `Item`. Release 4.0.1 counts the entry as used because a
declared facade signature names the type. Each variant changes the signature or the declaration;
`four` is the `interface.*` code that an installed 4.0.1 gives (`validate --json`) for the entry.
"""

from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path

from contract_projects import project as contract_project
from contract_tree import node
from corpus_support import commit_tree
from python_deep_mount_plant import GRAPH, PROJECT, rules

ITEM = "pkg.lib.types:Item"
MAKE = "pkg.lib.api:make"
OTHER = "pkg.lib.api:other"
SCAN = '[scan]\nroots = ["pkg"]\nnamespace = "pkg"\n'


@dataclass(frozen=True)
class Variant:
    name: str
    api: str
    public: tuple[str, ...]
    # The code of the entry `Item` in 4.0.1 (None: clear) and in the core (None: clear).
    four: str | None
    core: str | None


API = "from pkg.lib.types import Item\n\n\ndef make(item: Item) -> int:\n    return 1\n"
HEAD = "from pkg.lib.types import Item\n"


def variants() -> list[Variant]:
    both = (ITEM, MAKE, OTHER)
    return [
        Variant("a public function names the type", API, both, None, None),
        Variant(
            "an optional parameter and a list return",
            HEAD + "\n\ndef make(item: Item | None = None) -> list[Item]:\n    return []\n",
            both,
            None,
            None,
        ),
        Variant(
            "the function is not public",
            API,
            (ITEM, OTHER),
            "interface.unused",
            "interface.usage_unknown",
        ),
        Variant(
            "the type is named only by a private function",
            HEAD
            + "\n\ndef _make(item: Item) -> int:\n    return 1\n"
            + "\n\ndef make() -> int:\n    return 1\n",
            both,
            "interface.unused",
            "interface.usage_unknown",
        ),
        Variant(
            "no import and no signature reaches the entry",
            "def make() -> int:\n    return 1\n",
            both,
            "interface.unused",
            "interface.usage_unknown",
        ),
        Variant(
            "the type is a string annotation",
            HEAD + "\n\ndef make(item: 'Item') -> int:\n    return 1\n",
            both,
            "interface.unused",
            "interface.usage_unknown",
        ),
        Variant(
            "the import is under TYPE_CHECKING",
            "from typing import TYPE_CHECKING\n\nif TYPE_CHECKING:\n"
            + "    from pkg.lib.types import Item\n\n\n"
            + "def make(item: Item) -> int:\n    return 1\n",
            both,
            None,
            "interface.usage_unknown",
        ),
        Variant(
            "a decorator can replace the function",
            HEAD
            + "\n\ndef wrap(f):\n    return f\n\n\n@wrap\n"
            + "def make(item: Item) -> int:\n    return 1\n",
            both,
            None,
            "interface.usage_unknown",
        ),
    ]


def build(root: Path, variant: Variant) -> Path:
    """The library `lib` publishes the entries of the variant: `Item` as a type, `make` and
    `other` as operations. `main` calls both operations."""
    other = "\n\ndef other() -> int:\n    return 1\n"
    files = {
        "pkg/__init__.py": "",
        "pkg/lib/__init__.py": "",
        "pkg/lib/types.py": "class Item: ...\n",
        "pkg/lib/api.py": variant.api + other,
        "pkg/main/__init__.py": "from pkg.lib.api import make, other\n\nvalue = (make, other)\n",
        "docs/target.md": GRAPH.replace("main --> app", "main --> lib"),
    }
    published = {
        "types": [{"kind": "opaque", "name": "Item", "binding": ITEM}]
        if ITEM in variant.public
        else [],
        "operations": [
            {"name": name, "binding": binding}
            for name, binding in (("make", MAKE), ("other", OTHER))
            if binding in variant.public
        ],
    }
    lib = node("lib", **({"types": published["types"]} if published["types"] else {}))
    if published["operations"]:
        lib["provides"] = [{"id": "api", "operations": published["operations"]}]
    grant = {
        "component": "lib",
        "rationale": "main calls the library.",
        "through": [f"api.{operation['name']}" for operation in published["operations"]],
        "modules": ["pkg.lib.api"],
    }
    main = node("main", requires=[grant])
    made = contract_project(
        root,
        "python",
        {**files, "pyproject.toml": PROJECT},
        rules=rules("pkg"),
        nodes={"pkg/lib": lib, "pkg/main": main},
    )
    (made / "archkeel.toml").write_text(SCAN)
    commit_tree(made)
    return made
