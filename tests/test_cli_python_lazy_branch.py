# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""#2232: a package that exports an object lazily in a branch of `__getattr__` is no module escape.

`if name == "app": from ._app import app; return app` is the same export as the eager
`from ._app import app`. The proof is the binding of the `from` statement and the definition of the
target in the scan, never a name. Each plant that keeps the hold is run with Python: its value is a
module, or code of the package runs.
"""

from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

import pytest
from test_cli_native_python_imports import RULE, component, project, verdict
from test_cli_python_outside_withheld import statuses

LAZY = """\
from typing import TYPE_CHECKING

if TYPE_CHECKING:
    from ._app import app

__all__ = ["app"]


def __getattr__(name: str) -> object:
    if name == "app":
        from ._app import app

        return app
    raise AttributeError(f"module {__name__!r} has no attribute {name!r}")
"""
EAGER = "from ._app import app\n\n__all__ = ['app']\n"
USE = "from app.cli import app\n\n\ndef run() -> None:\n    print(app)\n"
CLASS = "class App:\n    pass\n\n\napp = App()\n"

# The target is a re-export of an object: its `from` statements lead to the definition.
CHAIN = {
    "src/app/cli/_app.py": "from ._impl import app\n",
    "src/app/cli/_impl.py": CLASS,
}

# One change of the lazy plant that keeps the hold, and the files that the change needs.
HELD = {
    "the target is a module": {"src/app/cli/_app.py": "import json as app\n"},
    "the target is a decorated class": {
        "src/app/cli/_app.py": (
            "import json\n\n\ndef dataclass(cls):\n    return json\n\n\n"
            "@dataclass\nclass app:\n    pass\n"
        )
    },
    "the target is a decorated function": {
        "src/app/cli/_app.py": (
            "import json\n\n\ndef contextmanager(function):\n    return json\n\n\n"
            "@contextmanager\ndef app():\n    pass\n"
        )
    },
    "the target is an instance of a class with a metaclass": {
        "src/app/cli/_app.py": (
            "import json\n\n\nclass Meta(type):\n    def __call__(cls):\n        return json\n\n\n"
            "class App(metaclass=Meta):\n    pass\n\n\napp = App()\n"
        )
    },
    "the target is a re-export of a module": {
        "src/app/cli/_app.py": "from ._impl import app\n",
        "src/app/cli/_impl.py": "import json as app\n",
    },
    "the target is a class with a metaclass that returns a module": {
        "src/app/cli/_app.py": (
            "import json\n\n\nclass Meta(type):\n    def __new__(mcs, name, bases, ns):\n"
            "        return json\n\n\nclass app(metaclass=Meta):\n    pass\n"
        )
    },
    "the target is a class with an inherited metaclass": {
        "src/app/cli/_app.py": (
            "import json\n\n\nclass Meta(type):\n    def __new__(mcs, name, bases, ns):\n"
            "        return json if bases else super().__new__(mcs, name, bases, ns)\n\n\n"
            "class Base(metaclass=Meta):\n    pass\n\n\n"
            "class app(Base):\n    pass\n"
        )
    },
    "the target is a call of a function": {
        "src/app/cli/_app.py": "import json\n\n\ndef build():\n    return json\n\n\napp = build()\n"
    },
    "the function has a side effect": {
        "src/app/cli/__init__.py": LAZY.replace(
            "    if name == ",
            "    print(name)\n    if name == ",
        )
    },
    "the key is a computed name": {
        "src/app/cli/__init__.py": LAZY.replace('name == "app"', 'name.lower() == "app"')
    },
    "the branch returns a call": {
        "src/app/cli/__init__.py": LAZY.replace("return app", "return app or None")
    },
    "another binder changes the name": {
        "src/app/cli/__init__.py": LAZY + "\napp = None\n",
    },
}


def check(release_core: Path, root: Path, files: dict[str, str]) -> dict[str, str]:
    rules = [
        {**RULE, "id": "INTERFACE", "kind": "interface_boundary"},
        {**RULE, "id": "ASSIGN", "kind": "complete_assignment", "source": "app"},
    ]
    base = {
        "src/app/__init__.py": "",
        "src/app/cli/__init__.py": LAZY,
        "src/app/cli/_app.py": CLASS,
        "src/app/use.py": USE,
    }
    project(root, {**base, **files}, contract_rules=rules)
    contract = json.loads((root / "architecture-contract.json").read_text())
    cli = component("cli", ["app.cli"])
    cli["public"] = ["app.cli:app"]
    user = component("use", ["app.use"], ["cli"])
    user["public"] = ["app.use:run"]
    contract["components"] = [component("root", ["app"], exact=True), cli, user]
    (root / "architecture-contract.json").write_text(json.dumps(contract))
    who = ["-c", "user.name=t", "-c", "user.email=t@t"]
    for step in (["add", "-A"], [*who, "commit", "-qm", "plant"]):
        subprocess.run(["git", "-C", str(root), *step], check=True, capture_output=True)
    return statuses(verdict(release_core, root))


def test_the_lazy_export_of_an_object_has_the_verdict_of_the_eager_export(
    release_core: Path, tmp_path: Path
) -> None:
    eager = check(release_core, tmp_path / "eager", {"src/app/cli/__init__.py": EAGER})
    lazy = check(release_core, tmp_path / "lazy", {})
    assert (
        lazy
        == eager
        == dict.fromkeys(("ASSIGN", "INTERFACE", "FIXED-RUNTIME-LOAD", "WINDOWS-ACCEPTED"), "PASS")
    )


def test_a_lazy_export_of_a_re_exported_object_has_the_verdict_of_the_eager_export(
    release_core: Path, tmp_path: Path
) -> None:
    eager = check(release_core, tmp_path / "eager", {**CHAIN, "src/app/cli/__init__.py": EAGER})
    lazy = check(release_core, tmp_path / "lazy", CHAIN)
    assert (
        lazy
        == eager
        == dict.fromkeys(("ASSIGN", "INTERFACE", "FIXED-RUNTIME-LOAD", "WINDOWS-ACCEPTED"), "PASS")
    )


@pytest.mark.parametrize("name", sorted(HELD))
def test_a_lazy_export_that_is_not_proven_keeps_the_hold(
    release_core: Path, tmp_path: Path, name: str
) -> None:
    found = check(release_core, tmp_path, HELD[name])
    assert found["INTERFACE"] == "UNKNOWN", (name, found)


@pytest.mark.parametrize(
    "name",
    [
        "the target is a module",
        "the target is a decorated class",
        "the target is a decorated function",
        "the target is an instance of a class with a metaclass",
        "the target is a re-export of a module",
        "the target is a class with a metaclass that returns a module",
        "the target is a class with an inherited metaclass",
        "the target is a call of a function",
    ],
)
def test_the_value_of_a_held_plant_is_a_module_when_python_runs_it(
    tmp_path: Path, name: str
) -> None:
    files = {
        "app/__init__.py": "",
        "app/cli/__init__.py": LAZY,
        "app/cli/_app.py": CLASS,
        **{key.removeprefix("src/"): text for key, text in HELD[name].items()},
    }
    for path, text in files.items():
        (tmp_path / path).parent.mkdir(parents=True, exist_ok=True)
        (tmp_path / path).write_text(text)
    code = (
        f"import sys; sys.path.insert(0, {str(tmp_path)!r}); import app.cli, types; "
        "print(isinstance(app.cli.app, types.ModuleType))"
    )
    done = subprocess.run(
        [sys.executable, "-I", "-c", code],
        capture_output=True,
        text=True,
        cwd=tmp_path,
        check=True,
    )
    assert done.stdout.strip() == "True", name
