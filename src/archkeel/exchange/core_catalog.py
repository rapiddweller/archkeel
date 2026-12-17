# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Read the rule catalog from the installed core without opening a project."""

import json

from .core_binary import confirm, locate_core
from .core_json import CoreError, as_object
from .native_scan import exchange


def catalog_output(*, text: bool = False) -> str:
    """Return the core's JSON or text catalog."""
    binary = locate_core()
    confirm(binary)
    data, code = exchange(str(binary), "rules", b"", arguments=("--text",) if text else ())
    if code != 0:
        raise CoreError(f"the rule catalog failed (exit {code})")
    return data.decode("utf-8")


def rule_catalog() -> dict[str, object]:
    """List rule forms, language support, built-in rules and declarations."""
    return as_object(json.loads(catalog_output()), "rule catalog")
