# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Source suffixes and the shared Python initialization patterns."""

from fnmatch import fnmatchcase
from functools import cache
from pathlib import PurePath, PurePosixPath

from ...exchange.core_schema import schema_file


@cache
def _test_patterns() -> tuple[frozenset[str], tuple[str, ...]]:
    rows = schema_file("../data/archkeel-python-tests.txt").read_text(encoding="utf-8").splitlines()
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


@cache
def _source_suffixes() -> tuple[str, ...]:
    rows = schema_file("../data/archkeel-source-suffixes.txt").read_text(encoding="utf-8")
    return tuple(row.split()[1] for row in rows.splitlines())


def is_source(path: PurePosixPath) -> bool:
    """Whether the name of the file belongs to a language that ArchKeel reads."""
    return path.suffix in _source_suffixes()
