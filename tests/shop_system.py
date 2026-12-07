# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The system run of `fixtures/F-architecture`: the shop part and the tests part, decided once.

The root contract holds every rule. A part is the directory with its own `archkeel.toml`, so any
part config names the whole system (`archkeel validate --system`). The tests read one frame.
"""

from __future__ import annotations

from pathlib import Path
from typing import Any

from test_cli_native_python_imports import verdict

SHOP_PART = "shop/archkeel.toml"
TESTS_PART = "tests/archkeel.toml"


def shop_verdict(
    binary: Path, root: Path, verb: str = "validate", *flags: str, part: str = SHOP_PART
) -> dict[str, Any]:
    """The `--system` envelope of the shop and its tests."""
    return verdict(binary, root, verb, "--system", "--config", part, *flags)
