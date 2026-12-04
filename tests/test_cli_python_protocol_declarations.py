# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The protocol reader admits only live class inventory and proven type bindings."""

import subprocess
import sys
from pathlib import Path

import pytest
from core_support import ROOT
from test_cli_native_python_imports import verdict

from tools.fixture_tree import fixture_tree

SHOP = ROOT / "fixtures/F-architecture"
RULE = "STORE-READER-DECLARATION"


def without_receiver_write(text: str) -> str:
    return text.replace("self._root = root", "pass")


@pytest.mark.parametrize("escaped", [False, True], ids=["closed-inventory", "escaped-inventory"])
def test_protocol_class_can_disable_canonical_identity(release_core: Path, escaped: bool) -> None:
    with fixture_tree(SHOP) as root:
        source = root / "shop/store/repository.py"
        text = source.read_text(encoding="utf-8")
        if not escaped:
            text = without_receiver_write(text)
        source.write_text(
            text.replace(
                "class RepositoryReader(Protocol):",
                "class RepositoryReader(Protocol):\n    _is_protocol = False",
            ).replace("    reader: RepositoryReader", "    reader: object"),
            encoding="utf-8",
        )
        frame = verdict(release_core, root, "report")["frame"]
    assert frame["rules"][RULE] == ["protocol_declarations", "UNKNOWN"]


def test_live_initialization_can_make_object_name_the_protocol(release_core: Path) -> None:
    with fixture_tree(SHOP) as root:
        source = root / "shop/store/repository.py"
        text = source.read_text(encoding="utf-8")
        source.write_text(
            text.replace("    reader: RepositoryReader", "    reader: object")
            + "\n\nfrom unittest.mock import patch\n"
            + 'patch.object(OrderRepository, "object", RepositoryReader, create=True).start()\n',
            encoding="utf-8",
        )
        subprocess.run(
            [
                sys.executable,
                "-B",
                "-c",
                "from typing import get_type_hints; "
                "from shop.store.repository import OrderRepository, RepositoryReader; "
                "assert get_type_hints(OrderRepository)['reader'] is RepositoryReader",
            ],
            cwd=root,
            check=True,
        )
        frame = verdict(release_core, root, "report")["frame"]
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL"
    assert any(
        window["file"] == "shop/store/repository.py"
        and "patch" in window["cause"]
        for window in frame["windows"]["WINDOWS-ACCEPTED"]
    )


def test_protocol_member_holds_when_any_binding_can_change(release_core: Path) -> None:
    with fixture_tree(SHOP) as root:
        source = root / "shop/store/repository.py"
        text = source.read_text(encoding="utf-8")
        source.write_text(
            text.replace(
                "from typing import Protocol", "import typing\nfrom typing import Protocol"
            ).replace(
                "    reader: RepositoryReader",
                "    reader: typing.Any",
            )
            + "\n\ntyping.Any = RepositoryReader\n",
            encoding="utf-8",
        )
        frame = verdict(release_core, root, "report")["frame"]
    assert frame["rules"]["WINDOWS-ACCEPTED"][1] == "FAIL"
    assert any(
        window["file"] == "shop/store/repository.py"
        and window["cause"] == "escaped_write: module namespace can change"
        for window in frame["windows"]["WINDOWS-ACCEPTED"]
    )
