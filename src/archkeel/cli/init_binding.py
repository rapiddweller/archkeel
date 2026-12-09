# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The setuptools import settings of a Python project, read from its manifest.

The draft reads each key in its plain form on the lines of its table. An unsupported form leaves the
import root unknown.
"""

from __future__ import annotations

import re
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


def _text(path: Path) -> str:
    try:
        return path.read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError):
        return ""


def _table(text: str, name: str) -> str | None:
    """The lines of the table `[name]`, up to the next table header; `None` without the header."""
    header = re.search(rf"^\[{re.escape(name)}\][ \t]*(#.*)?$", text, re.M)
    if header is None:
        return None
    end = re.compile(r"^\[", re.M).search(text, header.end())
    return text[header.end() : end.start() if end else len(text)]


def _value(table: str | None, key: str) -> str | None:
    """The text of `key = "text"` (or `'text'`) in the lines of a table."""
    found = re.search(rf"^{re.escape(key)}\s*=\s*([\"'])([^\"'\n]*)\1", table or "", re.M)
    return found[2] if found else None
