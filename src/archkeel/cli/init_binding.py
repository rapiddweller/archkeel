# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""TOML manifest readers for project onboarding drafts.

`init_binding` is the single TOML reader for `init` (`SHELL-ONLY-BINDING-READS-CONFIGURATION`).
"""

from __future__ import annotations

import os
import re
import tomllib
from collections.abc import Mapping
from dataclasses import dataclass
from fnmatch import fnmatchcase
from functools import cache
from pathlib import Path, PurePosixPath
from typing import Final

from .core_schema import schema_file

_IGNORED: Final = frozenset({".git", ".venv", "venv", "node_modules", "target", "build", "dist"})


def _name(text: str) -> str:
    """A label or namespace: letters, digits and underscore only."""
    return re.sub(r"\W+", "_", text).strip("_").lower() or "app"


@cache
def _test_patterns() -> tuple[frozenset[str], tuple[str, ...]]:
    rows = schema_file("archkeel-python-tests.txt").read_text(encoding="utf-8").splitlines()
    return (
        frozenset(row[:-1] for row in rows if row.endswith("/")),
        tuple(row for row in rows if not row.endswith("/")),
    )


def _is_test(relative: Path) -> bool:
    folders, patterns = _test_patterns()
    return not folders.isdisjoint(relative.parts[:-1]) or any(
        fnmatchcase(relative.name, pattern) for pattern in patterns
    )


def _has_python(folder: Path, repo: Path) -> bool:
    for here, names, files in os.walk(folder):
        names[:] = [name for name in names if name not in _IGNORED]
        if any(f.endswith(".py") and not _is_test(Path(here, f).relative_to(repo)) for f in files):
            return True
    return False


@dataclass(frozen=True, slots=True)
class _PythonManifestSettings:
    """Packaging and import-root metadata read from `pyproject.toml`."""

    roots: tuple[str, ...] | None = None
    package_data_roots: frozenset[str] = frozenset()
    include: tuple[str, ...] | None = None
    exclude: tuple[str, ...] = ()
    namespaces: bool = True
    namespaces_opted_in: bool = False
    explicit_packages: tuple[str, ...] | None = None
    ambiguous: bool = False
    requires_python: bool = False
    project_name: str | None = None


@dataclass(frozen=True, slots=True)
class _ExistingScanConfig:
    """Existing `[scan]` settings read from `archkeel.toml` when present."""

    language: str
    roots: tuple[str, ...]
    namespace: str
    exclude_test_sources: bool = True
    import_roots_ambiguous: bool = False


def _expect_table(parent: Mapping[str, object], key: str) -> Mapping[str, object]:
    item = parent.get(key, {})
    if not isinstance(item, Mapping):
        raise ValueError(f"{key} must be a table")
    return item


def _string_list(
    table: Mapping[str, object], key: str, *, allow_empty: bool, message: str
) -> tuple[str, ...] | None:
    raw = table.get(key)
    if raw is None:
        return None
    if (
        not isinstance(raw, list)
        or (not allow_empty and not raw)
        or any(not isinstance(item, str) or not item for item in raw)
    ):
        raise ValueError(message)
    return tuple(raw)


def _python_import_settings(file: Path) -> _PythonManifestSettings:
    """Read packaging, package-find filters, and import roots from `pyproject.toml`."""
    try:
        text = file.read_text(encoding="utf-8-sig")
    except FileNotFoundError:
        return _PythonManifestSettings()
    document = tomllib.loads(text)
    project = _expect_table(document, "project")
    raw_name = _value(project, "name")
    project_name = raw_name.strip() if raw_name and raw_name.strip() else None
    raw_req = _value(project, "requires-python")
    requires_python = bool(raw_req and raw_req.strip())

    settings = _expect_table(_expect_table(document, "tool"), "setuptools")
    package_dir = _expect_table(settings, "package-dir")
    if package_dir.keys() - {""}:
        raise ValueError("named setuptools package-dir mappings need a manual scan")
    mapped = package_dir.get("")
    if mapped is not None and not isinstance(mapped, str):
        raise ValueError("setuptools package-dir must name a directory")

    packages = settings.get("packages")
    include: tuple[str, ...] | None = None
    exclude: tuple[str, ...] = ()
    namespaces = True
    namespaces_opted_in = False
    explicit_packages: tuple[str, ...] | None = None
    roots: tuple[str, ...] | None = None

    if isinstance(packages, Mapping):
        find = _expect_table(packages, "find")
        where = _string_list(
            find,
            "where",
            allow_empty=False,
            message="setuptools find.where must name local directories",
        )
        include = _string_list(
            find,
            "include",
            allow_empty=False,
            message="setuptools find.include must name package patterns",
        )
        exclude = (
            _string_list(
                find,
                "exclude",
                allow_empty=True,
                message="setuptools find.exclude must list package patterns",
            )
            or ()
        )
        raw_ns = find.get("namespaces")
        if raw_ns is not None and not isinstance(raw_ns, bool):
            raise ValueError("setuptools find.namespaces must be a boolean")
        if raw_ns is not None:
            namespaces = raw_ns
            namespaces_opted_in = raw_ns
        if where is not None:
            roots = tuple(PurePosixPath(path).as_posix() for path in where)
    elif isinstance(packages, list):
        explicit_packages = _string_list(
            settings,
            "packages",
            allow_empty=False,
            message="setuptools packages must name packages",
        )
    elif packages is not None:
        raise ValueError("setuptools packages must be a list or table")

    # py-modules without an import root leaves module roots ambiguous across root vs src.
    ambiguous = "py-modules" in settings and roots is None and mapped is None
    if mapped is not None:
        stated = PurePosixPath(mapped).as_posix()
        ambiguous = ambiguous or (roots is not None and set(roots) != {stated})
        roots = tuple(sorted({stated, *(roots or ())}))
    package_data = _expect_table(settings, "package-data")
    package_data_roots = frozenset(package.split(".")[0] for package in package_data)
    return _PythonManifestSettings(
        roots=roots,
        package_data_roots=package_data_roots,
        include=include,
        exclude=exclude,
        namespaces=namespaces,
        namespaces_opted_in=namespaces_opted_in,
        explicit_packages=explicit_packages,
        ambiguous=ambiguous,
        requires_python=requires_python,
        project_name=project_name,
    )


def _scan_config(file: Path) -> _ExistingScanConfig | None:
    """Read `[scan]` from an existing `archkeel.toml`; return `None` if absent."""
    try:
        text = file.read_text(encoding="utf-8-sig")
    except FileNotFoundError:
        return None
    document = tomllib.loads(text)
    scan = _expect_table(document, "scan")
    if not scan:
        raise ValueError(f"{file.name} has no [scan] table")
    raw_language = scan.get("language")
    if raw_language is not None and (not isinstance(raw_language, str) or not raw_language):
        raise ValueError(f"{file.name} [scan].language must be a non-empty string")
    language = raw_language or "python"
    raw_roots = scan.get("roots")
    namespace = scan.get("namespace")
    if (
        not isinstance(raw_roots, list)
        or not raw_roots
        or any(not isinstance(item, str) or not item for item in raw_roots)
        or not isinstance(namespace, str)
    ):
        raise ValueError(f"{file.name} [scan] must name roots and namespace")
    raw_exclude = scan.get("exclude_test_sources")
    exclude_tests = raw_exclude if isinstance(raw_exclude, bool) else True
    raw_ambig = scan.get("import_roots_ambiguous")
    ambiguous = raw_ambig if isinstance(raw_ambig, bool) else False
    return _ExistingScanConfig(
        language=language,
        roots=tuple(PurePosixPath(item).as_posix() for item in raw_roots),
        namespace=namespace,
        exclude_test_sources=exclude_tests,
        import_roots_ambiguous=ambiguous,
    )


def _package_excluded(dotted: str, settings: _PythonManifestSettings) -> bool:
    """Whether `dotted` matches `[tool.setuptools.packages.find]` `exclude` patterns."""
    return any(fnmatchcase(dotted, pattern) for pattern in settings.exclude)


def _package_included_directly(dotted: str, settings: _PythonManifestSettings) -> bool:
    """Whether `dotted` matches explicit `packages` or `find.include` without descendant search."""
    if _package_excluded(dotted, settings):
        return False
    if settings.explicit_packages is not None:
        return any(
            pkg == dotted or pkg.startswith(f"{dotted}.") for pkg in settings.explicit_packages
        )
    return settings.include is None or any(fnmatchcase(dotted, pat) for pat in settings.include)


def _resolve_local_roots(
    folder: Path,
    paths: tuple[str, ...],
    *,
    base: Path | None = None,
    label: str = "Python import root",
) -> tuple[Path, ...]:
    """Resolve repository-relative directory paths and refuse escapes or missing directories."""
    anchor = base or folder
    resolved_anchor = anchor.resolve()
    found: list[Path] = []
    for raw in paths:
        relative = PurePosixPath(raw)
        if relative.is_absolute() or ".." in relative.parts:
            raise ValueError(f"{label} {raw} leaves the project")
        candidate = anchor / relative
        if not candidate.is_dir() and base is not None:
            candidate = folder / relative
        if not candidate.is_dir():
            raise ValueError(f"{label} {raw} is not a local directory")
        if not candidate.resolve().is_relative_to(resolved_anchor):
            raise ValueError(f"{label} {raw} leaves the project")
        found.append(candidate)
    return tuple(found)


def _regular_packages(folder: Path) -> tuple[Path, ...]:
    return tuple(
        path
        for path in sorted(folder.iterdir())
        if path.name.isidentifier()
        and path.name not in _IGNORED
        and not _is_test(Path(path.name, "__init__.py"))
        and (path / "__init__.py").is_file()
    )


def _outer_import_roots(roots: set[Path], ambiguous: bool) -> tuple[tuple[Path, ...], bool]:
    outer = {path for path in roots if not any(parent in roots for parent in path.parents)}
    return tuple(sorted(outer)), ambiguous or outer != roots


def _is_package_dir(
    path: Path, root: Path, settings: _PythonManifestSettings, *, allow_namespace: bool
) -> bool:
    """Whether `path` is a regular package or an allowed namespace package with Python code."""
    if (path / "__init__.py").is_file():
        return True
    if not settings.namespaces or not _has_python(path, root):
        return False
    if allow_namespace:
        return True
    return bool(_regular_packages(path)) and _name(path.name) == _name(settings.project_name or "")


def _package_allowed(
    dotted: str, path: Path, root: Path, settings: _PythonManifestSettings, *, allow_namespace: bool
) -> bool:
    """Apply manifest `packages`, `include`, and `exclude` rules to one package directory."""
    if _package_excluded(dotted, settings):
        return False
    if _package_included_directly(dotted, settings):
        return True
    for child in sorted(path.iterdir()):
        if not child.is_dir() or not child.name.isidentifier() or child.name in _IGNORED:
            continue
        if _is_test(Path(child.name, "__init__.py")):
            continue
        if _is_package_dir(
            child, root, settings, allow_namespace=allow_namespace
        ) and _package_allowed(
            f"{dotted}.{child.name}", child, root, settings, allow_namespace=allow_namespace
        ):
            return True
    return False


def _python_packages(
    folder: Path,
    root: Path,
    settings: _PythonManifestSettings,
    *,
    prefix: str = "",
    allow_namespace: bool = True,
) -> list[Path]:
    """Filtered child packages of `folder` that match `settings` and hold non-test Python."""
    found: list[Path] = []
    for path in sorted(folder.iterdir()):
        if (
            not path.is_dir()
            or not path.name.isidentifier()
            or path.name in _IGNORED
            or _is_test(Path(path.name, "__init__.py"))
        ):
            continue
        dotted = f"{prefix}.{path.name}" if prefix else path.name
        if _is_package_dir(
            path, root, settings, allow_namespace=allow_namespace
        ) and _package_allowed(dotted, path, root, settings, allow_namespace=allow_namespace):
            found.append(path)
    return found


def _python_import_roots(
    folder: Path, settings: _PythonManifestSettings
) -> tuple[tuple[Path, ...], bool]:
    """Resolve Python import roots from `pyproject.toml` and directory layout."""
    if settings.roots is not None:
        roots = set(_resolve_local_roots(folder, settings.roots))
        return _outer_import_roots(roots, settings.ambiguous)
    src = folder / "src"
    if settings.ambiguous:
        return (src if src.is_dir() else folder,), True
    wrappers = tuple(
        child
        for child in sorted(folder.iterdir())
        if child.is_dir()
        and child.name not in _IGNORED
        and not child.name.startswith(".")
        and not _is_test(Path(child.name, "__init__.py"))
        and not any((child / name).is_file() for name in ("pyproject.toml", "setup.py"))
    )
    installed_at = {
        base
        for base in (folder, *wrappers)
        if any(
            name.isidentifier() and (base / name / "__init__.py").is_file()
            for name in settings.package_data_roots
        )
    }
    if installed_at:
        return _outer_import_roots(installed_at, len(installed_at) > 1)
    manifest = (folder / "pyproject.toml").is_file() or (folder / "setup.py").is_file()
    direct = _regular_packages(folder) if manifest else ()
    if src.is_dir() and not (src / "__init__.py").is_file() and _has_python(src, folder):
        return ((folder,), True) if direct else ((src,), False)
    if not manifest:
        return (), False
    if len(direct) > 1 or (
        direct
        and (
            settings.include is not None
            or settings.exclude
            or settings.explicit_packages is not None
        )
    ):
        return (folder,), False
    if direct:
        return (), False
    if (
        settings.namespaces_opted_in
        or settings.include is not None
        or settings.explicit_packages is not None
    ):
        return (folder,), False
    if settings.project_name and any(
        _name(w.name) == _name(settings.project_name) and _regular_packages(w) for w in wrappers
    ):
        return (folder,), False
    candidates = tuple(path for path in wrappers if len(_regular_packages(path)) > 1)
    return candidates, bool(candidates)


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
