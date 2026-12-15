# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Path conventions for display and Python initialization, not proof of test scope."""

from fnmatch import fnmatchcase
from functools import cache
from pathlib import PurePath

from .cli.core_schema import schema_file


@cache
def _test_patterns() -> tuple[frozenset[str], tuple[str, ...]]:
    rows = schema_file("archkeel-python-tests.txt").read_text(encoding="utf-8").splitlines()
    return (
        frozenset(row[:-1] for row in rows if row.endswith("/")),
        tuple(row for row in rows if not row.endswith("/")),
    )


def matches_test_path(relative: PurePath) -> bool:
    """Match the shared test directories and Python test file names."""
    folders, patterns = _test_patterns()
    return not folders.isdisjoint(relative.parts[:-1]) or any(
        fnmatchcase(relative.name, pattern) for pattern in patterns
    )
