# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#2240: a call of a class with plain bases, and a name of overloaded signatures, are no module.

`BOX = Box()` where `class Box(Base)` makes an instance when no class on the chain has a keyword
(a metaclass) or a `__new__`, and each base is a plain name. `@overload` signatures followed by one
real `def` bind a function. Each withholding plant returns a scanned module under CPython.
"""

from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path
from typing import Any

import pytest
from test_cli_native_python_imports import BASE, RULE, project, verdict

LIB = "VALUE = 1\n"
CLIENT = "from app.service import USE\n\nprint(USE)\n"
FILES = {**BASE, "src/app/lib.py": LIB, "src/app/client.py": CLIENT}

HARMLESS = {
    "plain-base": "class Base:\n    pass\n\n\nclass Box(Base):\n    pass\n\n\nUSE = Box()\n",
    "chain": (
        "class A:\n    pass\n\n\nclass B(A):\n    pass\n\n\nclass Box(B):\n    pass\n\n\n"
        "USE = Box()\n"
    ),
    "object-base": "class Box(object):\n    pass\n\n\nUSE = Box()\n",
    "external-base": (
        "from json import JSONEncoder\n\n\nclass Box(JSONEncoder):\n    pass\n\n\nUSE = Box()\n"
    ),
    "overload": (
        "from typing import overload\n\n\n@overload\ndef make(a: int) -> int: ...\n\n\n"
        "@overload\ndef make(a: str) -> str: ...\n\n\ndef make(a):\n    return a\n\n\nUSE = make\n"
    ),
}
PLANTS = {
    "metaclass-on-base": (
        "class Meta(type):\n    def __call__(cls, *a):\n        import app.lib\n\n"
        "        return app.lib\n\n\nclass Base(metaclass=Meta):\n    pass\n\n\n"
        "class Box(Base):\n    pass\n\n\nUSE = Box()\n"
    ),
    "new-on-base": (
        "class Base:\n    def __new__(cls):\n        import app.lib\n\n        return app.lib\n\n\n"
        "class Box(Base):\n    pass\n\n\nUSE = Box()\n"
    ),
    "new-on-class": (
        "class Base:\n    pass\n\n\nclass Box(Base):\n    def __new__(cls):\n"
        "        import app.lib\n\n        return app.lib\n\n\nUSE = Box()\n"
    ),
    "metaclass-keyword": (
        "class Meta(type):\n    def __call__(cls, *a):\n        import app.lib\n\n"
        "        return app.lib\n\n\nclass Base:\n    pass\n\n\n"
        "class Box(Base, metaclass=Meta):\n    pass\n\n\nUSE = Box()\n"
    ),
    "attribute-base": (
        "import app.lib as holder\n\n\nclass Box(holder.Missing):\n    pass\n\n\nUSE = Box()\n"
    ),
    "computed-base": (
        "def pick():\n    import app.lib\n\n    class Hooked(type):\n        def __call__(cls):\n"
        "            return app.lib\n\n    return Hooked('B', (), {})\n\n\n"
        "class Box(pick()):\n    pass\n\n\nUSE = Box()\n"
    ),
    "overload-only": (
        "def overload(function):\n    import app.lib\n\n    return app.lib\n\n\n"
        "@overload\ndef make(a: int) -> int: ...\n\n\nUSE = make\n"
    ),
    "overload-then-rebind": (
        "from typing import overload\nimport app.lib\n\n\n"
        "@overload\ndef make(a: int) -> int: ...\n\n\n"
        "def make(a):\n    return a\n\n\nmake = app.lib\nUSE = make\n"
    ),
}


def tree(root: Path, body: str) -> Path:
    rules: list[dict[str, Any]] = [{**RULE, "id": "INTERFACE", "kind": "interface_boundary"}]
    project(root, {**FILES, "src/app/service.py": body}, contract_rules=rules)
    path = root / "architecture-contract.json"
    contract = json.loads(path.read_text())
    for component in contract["components"]:
        if component["label"] == "service":
            component["public"] = ["app.service:USE"]
            component["packages"].append("app.lib")
    path.write_text(json.dumps(contract))
    who = ["-c", "user.name=t", "-c", "user.email=t@t"]
    for step in (["add", "-A"], [*who, "commit", "-qm", "public"]):
        subprocess.run(["git", "-C", str(root), *step], check=True, capture_output=True)
    return root


def interface(binary: Path, root: Path) -> str:
    return verdict(binary, root)["frame"]["rules"]["INTERFACE"][1]


@pytest.mark.parametrize("name", sorted(HARMLESS))
def test_a_proven_value_is_no_module(release_core: Path, tmp_path: Path, name: str) -> None:
    assert interface(release_core, tree(tmp_path, HARMLESS[name])) == "PASS"


@pytest.mark.parametrize("name", sorted(PLANTS))
def test_a_hook_on_the_chain_leaves_the_value_unproven(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    assert interface(release_core, tree(tmp_path, PLANTS[name])) == "UNKNOWN"


@pytest.mark.parametrize(
    "name",
    ["metaclass-on-base", "new-on-base", "new-on-class", "metaclass-keyword", "overload-only"],
)
def test_the_plant_gives_a_module_under_cpython(tmp_path: Path, name: str) -> None:
    root = tree(tmp_path, PLANTS[name])
    done = subprocess.run(
        [sys.executable, "-c", "import app.service as s\nprint(type(s.USE).__name__)"],
        cwd=root,
        env={"PYTHONPATH": str(root / "src"), "PATH": ""},
        capture_output=True,
        text=True,
        check=False,
    )
    assert done.returncode == 0, done.stderr
    assert done.stdout.strip() == "module"
