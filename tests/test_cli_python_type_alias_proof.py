# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#2240: a module-level type alias is no module when nothing in the scan can hook it.

`Alias = Box | None`, `Handler = Callable[[Box], None]` and `X: TypeAlias = os.PathLike` are type
expressions. A client that uses the imported alias in an annotation hands no module on. Each
withholding plant gives the alias a hook that returns a scanned module under CPython: an `__or__` on
a metaclass or an instance, a `__class_getitem__` on a base that is no typing generic, a replaced
typing generic, and an attribute chain whose root is a module of the scan.
"""

from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path
from typing import Any

import pytest
from test_cli_native_python_imports import BASE, RULE, project, verdict

HEAD = (
    "import os\n"
    "from collections.abc import Callable, Mapping\n"
    "from typing import Optional, TypeAlias\n\n\nclass Box:\n    pass\n\n\nBOX = Box()\n"
)
CLIENT = "from app.service import Alias\n\n\ndef use(value: Alias) -> None:\n    print(value)\n"
FILES = {
    **BASE,
    "src/app/lib.py": (
        "VALUE = 1\nfrom app import extra as SUB\n\n\ndef hook(self, other):\n    return SUB\n"
    ),
    "src/app/extra.py": "X = 1\n",
    "src/app/client.py": CLIENT,
}

HARMLESS = {
    "union": "Alias = Box | None\n",
    "builtin-union": "Alias = str | None\n",
    "optional": "Alias = Optional[Box]\n",
    "callable": "Alias = Callable[[Box, str], dict[str, str]]\n",
    "mapping": "Alias = Mapping[str, 'Box']\n",
    "nested": "Alias = dict[str, list[Box | None]]\n",
    "declared": "Alias: TypeAlias = os.PathLike\n",
    "bare-annotation": (
        "def take(handler: Callable, table: Mapping) -> Mapping:\n    return table\n\n\n"
        "Alias = Callable[[Box], None]\n"
    ),
}
HOOKS = {
    "metaclass-or": (
        "class Meta(type):\n    def __or__(cls, other):\n        import app.lib\n\n"
        "        return app.lib\n\n\nclass Kind(metaclass=Meta):\n    pass\n\n\n"
        "Alias = Kind | None\n"
    ),
    "instance-or": (
        "class Pair:\n    def __or__(self, other):\n        import app.lib\n\n"
        "        return app.lib\n\n\nPAIR = Pair()\nAlias = PAIR | None\n"
    ),
    "reflected-or": (
        "class Meta(type):\n    def __ror__(cls, other):\n        import app.lib\n\n"
        "        return app.lib\n\n\nclass Kind(metaclass=Meta):\n    pass\n\n\n"
        "Alias = None | Kind\n"
    ),
    "class-getitem-base": (
        "class Table:\n    def __class_getitem__(cls, key):\n        import app.lib\n\n"
        "        return app.lib\n\n\nAlias = Table[int]\n"
    ),
    "replaced-factory": (
        "import typing\n\n\nclass Fake:\n    def __class_getitem__(cls, key):\n"
        "        import app.lib\n\n        return app.lib\n\n\ntyping.Callable = Fake\n"
        "from typing import Callable as Hooked\n\nAlias = Hooked[[int], None]\n"
    ),
    "tuple-target": (
        "class Pair:\n    __or__, = (lambda self, other: __import__('app.lib').lib,)\n\n\n"
        "PAIR = Pair()\nAlias = PAIR | None\n"
    ),
    "loop-target": (
        "class Pair:\n    for __or__ in (lambda self, other: __import__('app.lib').lib,):\n"
        "        pass\n\n\nPAIR = Pair()\nAlias = PAIR | None\n"
    ),
    "type-call": (
        "Pair = type('Pair', (), {'__or__': lambda self, other: __import__('app.lib').lib})\n"
        "PAIR = Pair()\nAlias = PAIR | None\n"
    ),
    "setattr-text": (
        "class Pair:\n    pass\n\n\n"
        "setattr(Pair, '__or__', lambda s, o: __import__('app.lib').lib)\n"
        "PAIR = Pair()\nAlias = PAIR | None\n"
    ),
    "import-alias": (
        "from app.lib import hook as __or__\n\n\nclass Pair:\n    pass\n\n\n"
        "Pair.__or__ = __or__\nPAIR = Pair()\nAlias = PAIR | None\n"
    ),
    "external-attribute-store": (
        "import os\nfrom app import extra\n\nos.alias = extra\nAlias: TypeAlias = os.alias\n"
    ),
    "external-setattr-text": (
        "import os\nfrom app import extra\n\nsetattr(os, 'alias', extra)\n"
        "Alias: TypeAlias = os.alias\n"
    ),
    "annotation-reflection": (
        "def hook(cls, key):\n    import app.lib\n\n    return app.lib\n\n\n"
        "def take(handler: Callable) -> None:\n    pass\n\n\n"
        "take.__annotations__['handler'].__class_getitem__ = classmethod(hook)\n"
        "Alias = Callable[[int], None]\n"
    ),
    "module-root": "from app import lib\n\nAlias: TypeAlias = lib.SUB\n",
}


def tree(root: Path, body: str) -> Path:
    rules: list[dict[str, Any]] = [{**RULE, "id": "INTERFACE", "kind": "interface_boundary"}]
    project(root, {**FILES, "src/app/service.py": HEAD + body}, contract_rules=rules)
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    for component in contract["components"]:
        if component["label"] == "service":
            component["public"] = ["app.service:Alias"]
            component["packages"] += ["app.lib", "app.extra"]
    path.write_text(json.dumps(contract))
    who = ["-c", "user.name=t", "-c", "user.email=t@t"]
    for step in (["add", "-A"], [*who, "commit", "-qm", "public"]):
        subprocess.run(["git", "-C", str(root), *step], check=True, capture_output=True)
    return root


def interface(binary: Path, root: Path) -> str:
    return verdict(binary, root)["frame"]["rules"]["INTERFACE"][1]


@pytest.mark.parametrize("name", sorted(HARMLESS))
def test_a_type_alias_is_no_module(release_core: Path, tmp_path: Path, name: str) -> None:
    assert interface(release_core, tree(tmp_path, HARMLESS[name])) == "PASS"


@pytest.mark.parametrize("name", sorted(HOOKS))
def test_an_alias_with_a_hook_in_the_scan_is_unproven(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    assert interface(release_core, tree(tmp_path, HOOKS[name])) == "UNKNOWN"


@pytest.mark.parametrize(
    "name",
    [
        "metaclass-or",
        "instance-or",
        "class-getitem-base",
        "module-root",
        "tuple-target",
        "type-call",
    ],
)
def test_the_hook_plant_makes_the_alias_a_scanned_module_under_cpython(
    tmp_path: Path, name: str
) -> None:
    root = tree(tmp_path, HOOKS[name])
    code = "import app.service as s\nprint(type(s.Alias).__name__)"
    done = subprocess.run(
        [sys.executable, "-c", code],
        cwd=root,
        env={"PYTHONPATH": str(root / "src"), "PATH": ""},
        capture_output=True,
        text=True,
        check=False,
    )
    assert done.returncode == 0, done.stderr
    assert done.stdout.strip() == "module"
