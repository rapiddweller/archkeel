# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""A bare load exposes the module bound at that site, not a package with a similar name."""

import subprocess
import sys
from pathlib import Path

import pytest
from test_cli_native_python_imports import verdict
from test_cli_python_held_route import tree


def _run(root: Path, facade: str, client: str, check: str) -> Path:
    tree(
        root,
        facade_in_service=True,
        script=None,
        public=["app.facade"],
        facade=facade,
        client=client,
    )
    subprocess.run(
        [sys.executable, "-B", "-c", f"import app.client as c\n{check}"],
        cwd=root / "src",
        check=True,
    )
    return root


def test_a_local_module_import_does_not_escape_an_imported_class(
    release_core: Path, tmp_path: Path
) -> None:
    root = _run(
        tmp_path,
        "from enum import Enum\nclass Context: pass\nclass Key(Enum): A = 1\n"
        "LIMIT = 7\nITEM = Context()\n",
        "from app.facade import Context, Key, LIMIT, ITEM\n"
        "def local():\n    import app.facade as Context\n    return Context.LIMIT\n"
        "Alias = Context | None\nkeys: list[Key] = [Key.A]\n"
        "def check(): return isinstance(ITEM, Context) and local() == LIMIT\n",
        "assert c.check() and c.keys == [c.Key.A] and c.Alias == c.Context | None",
    )
    frame = verdict(release_core, root)["frame"]
    assert frame["rules"]["INTERFACE"][1] == "PASS", frame["explained"]
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "PASS", frame["windows"]


@pytest.mark.parametrize(
    "client",
    [
        "def local():\n    import app.other as Context\n    return Context\nseen = local()\n",
        "def replace():\n    global Context\n    import app.other as Context\n"
        "replace()\nseen = Context\n",
    ],
)
def test_a_local_or_global_module_binding_still_escapes(
    release_core: Path, tmp_path: Path, client: str
) -> None:
    root = _run(
        tmp_path,
        "class Context: pass\n",
        "from app.facade import Context\n" + client,
        "assert c.seen.__name__ == 'app.other'",
    )
    frame = verdict(release_core, root)["frame"]
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL"
    assert any(
        window["cause"].endswith("exposed: app.other")
        for window in frame["windows"]["WINDOWS-ACCEPTED"]
    )


@pytest.mark.parametrize(
    ("facade", "module"),
    [
        ("from .. import other as Context\n", "app.other"),
        ("import app.other as Context\ndef local():\n    import app as Context\n", "app.other"),
        ("import importlib as lib\nContext = lib.import_module('.other', 'app')\n", "app.other"),
        ("Context = __import__('app.other')\n", "app"),
    ],
)
def test_a_module_argument_and_union_keep_the_escape_site(
    release_core: Path, tmp_path: Path, facade: str, module: str
) -> None:
    root = _run(
        tmp_path,
        facade,
        "from app.facade import Context\n"
        "class Record:\n    def __ror__(self, value): return value\n"
        "seen = []\nseen.append(Context)\nseen.append(Context | Record())\n",
        f"assert [v.__name__ for v in c.seen] == ['{module}', '{module}']\n"
        "from pathlib import Path\nPath('counter').write_text(str(len(c.seen)))",
    )
    assert (root / "src/counter").read_text() == "2"
    frame = verdict(release_core, root)["frame"]
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL"
    sites = [
        (window["file"], window["line"])
        for window in frame["windows"]["WINDOWS-ACCEPTED"]
        if window["cause"].startswith("escaped_name:")
        and window["cause"].endswith(f"exposed: {module}")
    ]
    assert sorted(sites) == [("src/app/client/__init__.py", line) for line in (5, 6)]


def test_an_unproven_non_callable_keeps_the_binding_cause(
    release_core: Path, tmp_path: Path
) -> None:
    root = _run(
        tmp_path,
        "if True: Context = 7\n",
        "from app.facade import Context\nseen = [Context]\n",
        "assert c.seen == [7]",
    )
    frame = verdict(release_core, root)["frame"]
    assert frame["rules"]["INTERFACE"][1] == "UNKNOWN"
    assert any("app.facade:Context" in hold["reason"] for hold in frame["rule_holds"]["INTERFACE"])
