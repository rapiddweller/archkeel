# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The system run of `fixtures/F-architecture`: the shop part and the tests part, decided once.

The root contract holds every rule. A part is the directory with its own `archkeel.toml`, so any
part config names the whole system (`archkeel validate --system`). The tests read one frame.
"""

from __future__ import annotations

import json
import shutil
from pathlib import Path
from typing import Any

from corpus_support import commit_tree
from test_cli_native_python_imports import verdict

SHOP_PART = "shop/archkeel.toml"
TESTS_PART = "tests/archkeel.toml"


def shop_verdict(
    binary: Path, root: Path, verb: str = "validate", *flags: str, part: str = SHOP_PART
) -> dict[str, Any]:
    """The `--system` envelope of the shop and its tests."""
    return verdict(binary, root, verb, "--system", "--config", part, *flags)


def shop_alone(root: Path) -> Path:
    """The shop as one project: `tests/` and its rules are removed, then the tree is committed.

    A part run names the whole tree, so a contract that names `tests.*` makes every rule of a shop
    run UNKNOWN (the name lies outside the namespace). `explore` has no `--system`, and the
    construct rules have no receipt in a system run, so these tests scan the shop alone.
    """
    shutil.rmtree(root / "tests")
    contract = root / ".archkeel.json"
    data = json.loads(contract.read_text())
    data["rules"] = [rule for rule in data["rules"] if not rule["id"].startswith("TESTS-")]
    contract.write_text(json.dumps(data))
    commit_tree(root)
    return root


def shop_alone_verdict(binary: Path, root: Path, verb: str = "validate") -> dict[str, Any]:
    """The part run of `shop/archkeel.toml` on the shop alone."""
    return verdict(binary, shop_alone(root), verb, "--config", SHOP_PART)
