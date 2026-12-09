# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""TOML manifest readers for project onboarding drafts.

`init_binding` is the single TOML reader for `init` (`SHELL-ONLY-BINDING-READS-CONFIGURATION`).
"""

from __future__ import annotations

import tomllib
from collections.abc import Mapping
from pathlib import Path, PurePosixPath


def _python_import_settings(file: Path) -> tuple[tuple[str, ...] | None, frozenset[str], bool]:
    """Read the import roots and package names stated by a setuptools manifest."""
    try:
        with file.open("rb") as stream:
            document = tomllib.load(stream)
    except FileNotFoundError:
        return None, frozenset(), False

    def table(parent: Mapping[str, object], key: str) -> Mapping[str, object]:
        item = parent.get(key, {})
        if not isinstance(item, dict):
            raise ValueError(f"{key} must be a table")
        return item

    settings = table(table(document, "tool"), "setuptools")
    package_dir = table(settings, "package-dir")
    if package_dir.keys() - {""}:
        raise ValueError("named setuptools package-dir mappings need a manual scan")
    mapped = package_dir.get("")
    if mapped is not None and not isinstance(mapped, str):
        raise ValueError("setuptools package-dir must name a directory")
    packages = settings.get("packages")
    find = table(packages, "find") if isinstance(packages, dict) else {}
    where = find.get("where")
    if where is not None and (
        not isinstance(where, list)
        or not where
        or any(not isinstance(path, str) or not path for path in where)
    ):
        raise ValueError("setuptools find.where must name local directories")
    roots = (
        tuple(PurePosixPath(path).as_posix() for path in where) if isinstance(where, list) else None
    )
    # A checkout can contain packages that the distribution omits. The collector
    # cannot use directory presence to prove a local import in that case.
    restricted = (
        isinstance(packages, list)
        or "py-modules" in settings
        or find.get("include", ["*"]) != ["*"]
        or bool(find.get("exclude"))
        or find.get("namespaces") is False
    )
    ambiguous = restricted
    if mapped is not None:
        stated = PurePosixPath(mapped).as_posix()
        ambiguous = restricted or (roots is not None and set(roots) != {stated})
        roots = tuple(sorted({stated, *(roots or ())}))
    package_data = table(settings, "package-data")
    return roots, frozenset(package.split(".")[0] for package in package_data), ambiguous


def _toml_document(path: Path) -> Mapping[str, object] | None:
    """Read and parse a TOML manifest with `tomllib`; return `None` when absent or invalid."""
    try:
        return tomllib.loads(path.read_text(encoding="utf-8-sig"))
    except (OSError, UnicodeError, tomllib.TOMLDecodeError):
        return None


def _table(document: Mapping[str, object] | None, name: str) -> Mapping[str, object] | None:
    """The `[name]` table of a parsed TOML document, or `None` when absent or not a table."""
    if document is None:
        return None
    item = document.get(name)
    return item if isinstance(item, Mapping) else None


def _value(table: Mapping[str, object] | None, key: str) -> str | None:
    """The string value of `key` in a parsed TOML table, or `None` when absent or not a string."""
    if table is None:
        return None
    item = table.get(key)
    return item if isinstance(item, str) else None
