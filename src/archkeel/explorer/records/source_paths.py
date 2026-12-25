# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Path conventions for display and Python initialization, not proof of test scope."""

from fnmatch import fnmatchcase
from functools import cache
from pathlib import PurePath, PurePosixPath

from ...exchange.core_schema import schema_file

_DART_LIBRARY = "lib"
_TEST_NAMES = frozenset({"conftest.py", "tests.rs"})
# Cargo builds these folders as targets of their own. The Rust collector reads them as test code.
_RUST_TARGETS = frozenset({"benches", "examples"})
_JVM_LANGUAGES = frozenset({"java", "kotlin"})
# The shared suffix table has no rows for these languages.
_NATIVE_SUFFIXES = (".rs", ".java", ".kt")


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


def discovery_test_path(path: PurePosixPath) -> bool:
    """Apply display conventions without changing a language's scan scope."""
    # A Dart package can itself be named test. Only inspect its library subtree.
    if path.match("*.dart") and _DART_LIBRARY in path.parts:
        path = PurePosixPath(*path.parts[path.parts.index(_DART_LIBRARY) :])
    return (
        matches_test_path(path)
        or path.name.endswith(("_test.dart", "_test.rs", "_tests.rs"))
        or path.name in _TEST_NAMES
        or path.stem.endswith((".test", ".spec"))
    )


def is_test_source(path: PurePosixPath) -> bool:
    """Whether a verification scan leaves the file out as test code, by its path."""
    if path.suffix == ".rs" and not _RUST_TARGETS.isdisjoint(path.parts[:-1]):
        return True
    # A Kotlin or Java source set: `src/test/java/`, `src/jvmTest/kotlin/`.
    sets = zip(path.parts, path.parts[1:], path.parts[2:], strict=False)
    return discovery_test_path(path) or any(
        above == "src" and name.endswith("Test") and language in _JVM_LANGUAGES
        for above, name, language in sets
    )


@cache
def _source_suffixes() -> tuple[str, ...]:
    rows = schema_file("../data/archkeel-source-suffixes.txt").read_text(encoding="utf-8")
    return (*(row.split()[1] for row in rows.splitlines()), *_NATIVE_SUFFIXES)


def is_source(path: PurePosixPath) -> bool:
    """Whether the name of the file belongs to a language that ArchKeel reads."""
    return path.suffix in _source_suffixes()
