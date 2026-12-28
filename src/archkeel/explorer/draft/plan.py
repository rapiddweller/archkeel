# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Plan a first contract from the folders of the modules that a scan measured (AD-3422).

A folder is a proposal for a component. It is no decision: the draft holds no owner, no
responsibility and no grant. A person confirms the plan before the Writer creates a file.
"""

from __future__ import annotations

import json
import re
from collections import Counter
from collections.abc import Iterable, Sequence
from dataclasses import dataclass, field
from os.path import commonprefix
from pathlib import Path, PurePosixPath

from ...exchange.core_binding import SCAN_CONFIG, python_requirement
from ..records.locations import Row
from ..records.rows import MeasuredModule, read_measured_modules
from ..snapshot.store import open_snapshot
from .scope import LeftOut, left_out, verdict_modules

_SLUG = re.compile(r"[a-z0-9][a-z0-9_-]*")
_FIRST_PYTHON = (3, 11)
#: A folder with its own manifest is a package of a workspace, so it is one proposal.
_MANIFESTS = ("Cargo.toml", "package.json", "pubspec.yaml")

_JVM_BUILDS = ("build.gradle.kts", "build.gradle", "pom.xml")
_BUILDS = {"rust": ("Cargo.toml",), "java": _JVM_BUILDS, "kotlin": _JVM_BUILDS}
#: Test code stays out of the scan, so a dependency of a test is no edge of the product.
_WITHOUT_TESTS = "exclude_test_sources = true\n"


class NothingToDraft(ValueError):
    """The layout names no components that the draft can state soundly."""


@dataclass(frozen=True)
class Draft:
    """The files of a first contract: the scan configuration, the root and the components."""

    config: str
    root_id: str
    #: The repository-relative folder and the id of each component.
    components: list[tuple[str, str]]
    #: The number of measured modules for each folder. A draft from a manifest measures none.
    modules: dict[str, int] = field(default_factory=dict)
    #: The folders with source files that the verdict does not read: folder, files and reason.
    #: `None` for a draft from a manifest: nothing measured them.
    left_out: list[tuple[str, int, LeftOut]] | None = None

    def as_json(self) -> Row:
        """The plan as MCP and Studio show it before a file exists."""
        return {
            "root_id": self.root_id,
            "components": [
                {"id": name, "directory": folder, "modules": self.modules.get(folder)}
                for folder, name in self.components
            ],
            "left_out": None
            if self.left_out is None
            else [
                {"directory": folder, "files": files, "reason": reason}
                for folder, files, reason in self.left_out
            ],
            "scan_configuration": self.config or None,
        }


def slug_id(label: str) -> str:
    """The component id of a folder or package name; it can still be no valid id."""
    return label.strip("_").replace("_", "-").lower()


def valid_id(name: str) -> bool:
    """Tell whether the contract grammar accepts `name` as a component id."""
    return _SLUG.fullmatch(name) is not None


def _folder_id(label: str) -> str:
    """A component id for any folder name, or no text when the name holds no letter or digit."""
    return re.sub(r"[^a-z0-9_-]+", "-", slug_id(label)).strip("-_")


def unique_ids(root_id: str, components: list[tuple[str, str]]) -> list[tuple[str, str]]:
    """A component whose id the root or another component also has takes its path as id.

    The directory is unique, so `pkg/a/core` and `pkg/b/core` become `pkg-a-core` and `pkg-b-core`.
    A component with a free id keeps it, so the ids stay stable when a folder is added elsewhere.
    """
    taken = Counter([root_id, *(identifier for _, identifier in components)])
    result = []
    for directory, identifier in components:
        if taken[identifier] > 1:
            identifier = slug_id(directory.replace("/", "-"))
            if not valid_id(identifier):
                raise NothingToDraft(
                    f"the folder {directory!r} shares its id with another node and its path "
                    "is no component id; rename one of the folders"
                )
        result.append((directory, identifier))
    ids = [root_id, *(identifier for _, identifier in result)]
    clash = sorted(name for name, count in Counter(ids).items() if count > 1)
    if clash:
        raise NothingToDraft(f"two nodes share the id {clash[0]!r}; rename one of the folders")
    return result


def python_target(required: str) -> str:
    """Pin 3.11 when the range starts below it and holds it: the collector reads 3.11 to 3.14.

    Only plain `>=` and `<` clauses count, as in the collector. Any other range writes no pin.
    """
    clause = re.compile(r"(>=|<)\s*(\d+)(?:\.(\d+))?(?:\.\d+)?")
    found = [clause.fullmatch(part.strip()) for part in required.split(",")]
    bounds = [(m[1], (int(m[2]), int(m[3] or 0))) for m in found if m is not None]
    lower = [version for sign, version in bounds if sign == ">="]
    upper = [version for sign, version in bounds if sign == "<"]
    if len(bounds) != len(found) or not lower or max(lower) >= _FIRST_PYTHON:
        return ""
    if upper and min(upper) <= _FIRST_PYTHON:
        return ""
    return f'# {required} allows 3.11; ArchKeel supports 3.11 to 3.14.\npython = "3.11"\n'


def scan_config(language: str, namespace: str, roots: Sequence[str], extra: str = "") -> str:
    """The `[scan]` table of a draft."""
    listed = ", ".join(json.dumps(root, ensure_ascii=False) for root in roots)
    return (
        f'[scan]\nlanguage = "{language}"\nnamespace = "{namespace}"\nroots = [{listed}]\n{extra}'
    )


def component_folders(paths: Iterable[str], *, stop_at_files: bool = False) -> dict[str, int]:
    """The folders that divide the measured files, with the number of files below each.

    Follow the one folder that holds everything until the tree divides. Files above the division
    stay in the root node. A tree that never divides gives its deepest folder below other files,
    but never the only folder of the repository: that names the project, not a part of it.
    With `stop_at_files` the first folder that holds files ends the walk: a Python package.
    """
    files = [PurePosixPath(path).parts for path in paths]
    base: tuple[str, ...] = ()
    last: dict[str, int] = {}
    while True:
        inside = [parts for parts in files if parts[: len(base)] == base]
        depth = len(base) + 1
        children = Counter("/".join(parts[:depth]) for parts in inside if len(parts) > depth)
        if len(children) > 1:
            return dict(sorted(children.items()))
        if not children:
            return last
        if base and any(len(parts) == depth for parts in inside):
            last = dict(children)
            if stop_at_files:
                return last
        base = tuple(next(iter(children)).split("/"))


def _package_folders(root: Path, modules: Sequence[MeasuredModule]) -> dict[str, int]:
    """The workspace packages that hold measured files, or none for fewer than two."""
    owner: dict[PurePosixPath, str] = {}
    found: Counter[str] = Counter()
    for module in modules:
        folder = PurePosixPath(module.path).parent
        if folder not in owner:
            above = (item for item in (folder, *folder.parents) if item.name)
            owner[folder] = next(
                (str(f) for f in above if any((root / f / m).is_file() for m in _MANIFESTS)), ""
            )
        if owner[folder]:
            found[owner[folder]] += 1
    return dict(sorted(found.items())) if len(found) > 1 else {}


def _python_package(modules: Sequence[MeasuredModule]) -> tuple[str, str] | None:
    """The name and the folder of the only package of a Python project."""
    names = {module.name.partition(".")[0] for module in modules}
    if {module.language for module in modules} != {"python"} or len(names) != 1:
        return None
    [name] = names
    folders = set()
    for module in modules:
        parts = PurePosixPath(module.path).parent.parts
        if name not in parts:
            return None
        folders.add("/".join(parts[: parts.index(name) + 1]))
    return (name, folders.pop()) if len(folders) == 1 else None


def _python_config(
    package: tuple[str, str] | None, modules: Sequence[MeasuredModule], required: str
) -> str:
    """The scan with the version pin, or no text when the project needs none.

    The roots are the ones of the Discovery scan, so the pin renames no module.
    """
    if not (pin := python_target(required)):
        return ""
    if package:
        return scan_config("python", package[0], [package[1]], pin)
    roots = set()
    for module in modules:
        path = PurePosixPath(module.path).with_suffix("")
        parts = path.parent.parts if path.name == "__init__" else path.parts
        names = tuple(module.name.split("."))
        if parts[-len(names) :] != names:
            raise NothingToDraft(
                f"{module.path} does not lie at its import path, so the draft cannot state the "
                "scan roots; write archkeel.toml with language, namespace, roots and "
                'python = "3.11" in [scan]'
            )
        roots.add("/".join(parts[: -len(names)]) or ".")
    return scan_config("python", "", sorted(roots), pin)


def _build_config(
    root: Path, root_id: str, folders: Iterable[str], modules: Sequence[MeasuredModule]
) -> str:
    """One scan for a build of several modules, or no text when the project has one manifest.

    The Core reads a node beside a build manifest as a project of its own. Then the root is no
    single project and gets no verdict. The explicit scan keeps the components in one project.
    """
    languages = {module.language for module in modules}
    built = {
        language
        for language, names in _BUILDS.items()
        if any((root / folder / name).is_file() for folder in folders for name in names)
    }
    if len(languages) != 1 or not languages <= built:
        return ""
    [language] = languages
    if language == "rust":
        return scan_config(language, root_id.replace("-", "_"), ["."], _WITHOUT_TESTS)
    # The stem of a Kotlin file can hold a dot (`Util.jvm.kt`).
    packages = [
        module.name.removesuffix("." + PurePosixPath(module.path).stem).split(".")
        for module in modules
    ]
    package = commonprefix(packages)
    roots = set()
    for module, full in zip(modules, packages, strict=True):
        below = full[len(package) :]
        parts = PurePosixPath(module.path).parent.parts
        base = parts[: len(parts) - len(below)]
        # A file outside the folder of its package has no root that keeps its name.
        if not package or [*parts[len(base) :]] != below:
            return ""
        roots.add("/".join(base))
    return scan_config(language, ".".join(package), sorted(roots))


def measured_draft(snapshot: Path, root: Path) -> Draft:
    """Plan one component for each folder that divides the modules that the verdict reads."""
    with open_snapshot(snapshot) as db:
        measured = read_measured_modules(db)
    if measured and all(module.is_test is None for module in measured):
        raise NothingToDraft("the snapshot lacks file scope; scan again before drafting")
    modules = verdict_modules(measured)
    if not modules:
        raise NothingToDraft(
            "the scan measured no production module, so there is no folder to draft from"
        )
    package = _python_package(modules)
    folders = _package_folders(root, modules) or component_folders(
        (module.path for module in modules), stop_at_files=package is not None
    )
    components = []
    for folder in folders:
        if not (root / folder).is_dir():
            raise NothingToDraft(f"the folder {folder!r} is gone since the scan; scan again first")
        name = _folder_id(PurePosixPath(folder).name)
        if not name:
            raise NothingToDraft(f"the folder {folder!r} gives no component id")
        components.append((folder, name))
    root_id = _folder_id(package[0] if package else root.name) or "system"
    config = ""
    if (root / SCAN_CONFIG).exists():
        pass
    elif {module.language for module in modules} == {"python"}:
        config = _python_config(package, modules, python_requirement(root))
    else:
        config = _build_config(root, root_id, folders, modules)
    return Draft(
        config,
        root_id,
        unique_ids(root_id, components),
        folders,
        left_out(root, measured, modules),
    )
