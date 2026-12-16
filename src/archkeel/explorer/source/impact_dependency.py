# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Prepare a pinned and a simulated Python dependency in the same import layout."""

from __future__ import annotations

import re
import shutil
import stat
import tempfile
from collections.abc import Iterator, Mapping
from contextlib import contextmanager
from dataclasses import dataclass
from pathlib import Path

from ...exchange.core_binding import parse_scan_toml
from ...exchange.core_json import CoreError
from ...exchange.native_scan import prepare_disposable_git, tracked_and_unignored
from .impact_git import (
    ImpactGitError,
    ImpactSnapshot,
    _file_identity,
    _revision,
    _safe_path,
    compare_staged_package,
    open_regular,
    require_git_root,
    restore_pinned_tree,
)

_SRC = "src"
_VERSION = "version"
_PYTHON = ".py"
_PACKAGE_ROOTS = (".", _SRC)
_TEST_DIRS = ("test", "tests")
_TEST_ROOTS = (*_TEST_DIRS, "test.py", "tests.py")
_CONFIG = "archkeel.toml"
_SCAN = '[scan]\nlanguage = "python"\nroots = ["."]\nnamespace = ""\nexclude_test_sources = false\n'
_NAME = re.compile(r"[A-Za-z0-9](?:[A-Za-z0-9_.-]*[A-Za-z0-9])?")
_REQUIREMENT_NAME = re.compile(r"[A-Za-z0-9_.-]+")
_EXACT = re.compile(
    r"\s*==\s*((?:[0-9]+!)?[0-9]+(?:\.[0-9]+)*(?:(?:a|b|rc)[0-9]+)?"
    r"(?:\.post[0-9]+)?(?:\.dev[0-9]+)?(?:\+[a-z0-9]+(?:\.[a-z0-9]+)*)?)\s*"
)
_METADATA_LIMIT = 16 << 20


@dataclass(frozen=True)
class SourcePath:
    """The repository and its original relative path before staging."""

    repository: Path
    path: str


@dataclass(frozen=True)
class DependencyImpact(ImpactSnapshot):
    """Dependency simulation inputs and the origin of each staged source."""

    before_provenance: dict[str, SourcePath]
    after_provenance: dict[str, SourcePath]
    consumer_id: str
    distribution: str
    version: str
    config: str = _CONFIG


def _document(root: Path, name: str) -> Mapping[str, object]:
    file = root / name
    try:
        info = file.lstat()
        if not stat.S_ISREG(info.st_mode):
            raise ImpactGitError(f"dependency metadata is not a regular file: {file}")
        if info.st_size > _METADATA_LIMIT:
            raise ImpactGitError(f"dependency metadata exceeds the byte limit: {file}")
        with open_regular(file, info) as stream:
            return parse_scan_toml(stream.read(_METADATA_LIMIT + 1))
    except (OSError, ValueError) as error:
        raise ImpactGitError(f"cannot read dependency metadata at {file}: {error}") from error


def _table(parent: Mapping[str, object], key: str) -> Mapping[str, object]:
    result = parent.get(key, {})
    if not isinstance(result, dict):
        raise ImpactGitError(f"dependency metadata {key} must be a table")
    return result


def _normalize(name: str) -> str:
    return re.sub(r"[-_.]+", "-", name).lower()


def _distribution(root: Path) -> str:
    name = _table(_document(root, "pyproject.toml"), "project").get("name")
    if not isinstance(name, str) or not _NAME.fullmatch(name):
        raise ImpactGitError(f"missing Python distribution name in {root}")
    return _normalize(name)


def _consumer_pin(consumer: Path, document: Mapping[str, object], name: str) -> tuple[str, str]:
    project = _table(document, "project")
    requirements = [
        project.get("dependencies", []),
        *_table(project, "optional-dependencies").values(),
    ]
    versions: set[str] = set()
    for group in requirements:
        if not isinstance(group, list) or not all(isinstance(item, str) for item in group):
            raise ImpactGitError("consumer project dependencies must be lists of strings")
        for requirement in group:
            match = _REQUIREMENT_NAME.match(requirement.lstrip())
            if not match or _normalize(match[0]) != name:
                continue
            pin = _EXACT.fullmatch(requirement.lstrip()[match.end() :])
            if not pin:
                raise ImpactGitError(f"consumer dependency {name} has no unconditional exact pin")
            versions.add(pin[1])
    if len(versions) != 1:
        raise ImpactGitError(f"consumer dependency {name} needs one exact version")
    version = next(iter(versions))

    tool = _table(document, "tool")
    contract = _table(tool, f"{name}-contract")
    commit = contract.get("producer-commit")
    if not isinstance(commit, str) or not re.fullmatch(r"[a-fA-F0-9]{7,64}", commit):
        raise ImpactGitError(f"consumer dependency {name} has no pinned producer commit")

    uv = _table(tool, "uv")
    sources = _table(uv, "sources")
    for package, source in sources.items():
        if _normalize(package) == name and (
            not isinstance(source, dict)
            or set(source) != {"index"}
            or not isinstance(source.get("index"), str)
            or not source["index"]
        ):
            raise ImpactGitError(f"consumer dependency {name} has an unsupported source override")
    for key in ("override-dependencies", "constraint-dependencies"):
        if uv.get(key):
            raise ImpactGitError(f"consumer has unsupported uv {key}")
    _verify_lock(consumer, name, version)
    return commit, version


def _verify_lock(consumer: Path, name: str, version: str) -> None:
    for unsupported in ("poetry.lock", "pdm.lock", "Pipfile.lock", "pylock.toml"):
        if (consumer / unsupported).exists() or (consumer / unsupported).is_symlink():
            raise ImpactGitError(f"cannot verify the consumer lock {unsupported}")
    lock = consumer / "uv.lock"
    if not lock.exists() and not lock.is_symlink():
        return
    packages = _document(consumer, lock.name).get("package")
    if not isinstance(packages, list):
        raise ImpactGitError("uv.lock has no package entries")
    candidates = [
        entry
        for entry in packages
        if isinstance(entry, dict)
        and isinstance(entry.get("name"), str)
        and _normalize(entry["name"]) == name
    ]
    if len(candidates) != 1 or candidates[0].get(_VERSION) != version:
        raise ImpactGitError(f"uv.lock does not confirm one release of {name}=={version}")
    source = _table(candidates[0], "source")
    if set(source) != {"registry"} or not isinstance(source["registry"], str):
        raise ImpactGitError(f"uv.lock does not confirm a registry source for {name}")


def _regular_sources(root: Path, roots: tuple[Path, ...]) -> set[Path]:
    sources = tracked_and_unignored(root, pathspec=("--", *(name.as_posix() for name in roots)))
    result: set[Path] = set()
    for name in sorted(sources):
        if name.suffix != _PYTHON:
            continue
        file = root / _safe_path(name)
        try:
            info = file.lstat()
        except FileNotFoundError:
            continue
        if file.parent.resolve() != file.parent or not stat.S_ISREG(info.st_mode):
            raise ImpactGitError(f"Python source is linked or unsupported: {file}")
        result.add(name)
    return result


def _copy_sources(stage: Path, root: Path, paths: dict[Path, Path]) -> dict[str, SourcePath]:
    provenance: dict[str, SourcePath] = {}
    for original, staged in sorted(paths.items()):
        source = root / original
        dest = stage / staged
        info = source.lstat()
        if source.parent.resolve() != source.parent or not stat.S_ISREG(info.st_mode):
            raise ImpactGitError(f"Python source changed before staging: {source}")
        dest.parent.mkdir(parents=True, exist_ok=True)
        with open_regular(source, info) as opened, dest.open("xb") as writer:
            shutil.copyfileobj(opened, writer)
        provenance[staged.as_posix()] = SourcePath(root, original.as_posix())
    return provenance


def _package_sources(root: Path, package: str) -> dict[Path, Path]:
    tool = _table(_document(root, "pyproject.toml"), "tool")
    maturin = _table(tool, "maturin")
    setuptools = _table(tool, "setuptools")
    declared = maturin.get("python-packages")
    prefix = maturin.get("python-source", ".")
    if declared is None:
        declared = setuptools.get("packages")
        prefix = _table(setuptools, "package-dir").get("", ".")
    if (
        not isinstance(declared, list)
        or package not in declared
        or not isinstance(prefix, str)
        or prefix not in _PACKAGE_ROOTS
    ):
        raise ImpactGitError(f"no explicit packaging declaration for {package} in {root}")
    flat = Path(package)
    src = Path(_SRC) / package
    sources = _regular_sources(root, (flat, src))
    layouts = [
        prefix for prefix in (flat, src) if any(name.is_relative_to(prefix) for name in sources)
    ]
    if layouts != [Path(prefix) / package] or layouts[0] / "__init__.py" not in sources:
        raise ImpactGitError(f"cannot identify one regular Python package {package} in {root}")
    layout = layouts[0]
    return {original: flat / original.relative_to(layout) for original in sources}


def _copy_package(
    stage: Path,
    source_root: Path,
    dependency: Path,
    paths: dict[Path, Path],
) -> dict[str, SourcePath]:
    (stage / _CONFIG).write_text(_SCAN, encoding="utf-8")
    provenance = _copy_sources(stage, source_root, paths)
    prepare_disposable_git(stage)
    return {staged: SourcePath(dependency, origin.path) for staged, origin in provenance.items()}


def _consumer_sources(
    consumer: Path, document: Mapping[str, object], package: str
) -> dict[Path, Path]:
    tool = _table(document, "tool")
    pytest = _table(_table(tool, "pytest"), "ini_options")
    setuptools = _table(tool, "setuptools")
    if pytest.get("pythonpath") != [_SRC] and _table(setuptools, "package-dir").get("") != _SRC:
        raise ImpactGitError("consumer must declare src as its Python import root")
    src = Path(_SRC)
    sources = _regular_sources(consumer, (src, *(Path(name) for name in _TEST_DIRS)))
    if not any(path.is_relative_to(src) for path in sources):
        raise ImpactGitError("consumer has no Python sources under src")
    paths = {path: path.relative_to(src) if path.is_relative_to(src) else path for path in sources}
    if any(path.parts[0].casefold() in (package, package + _PYTHON) for path in paths.values()):
        raise ImpactGitError(f"consumer sources shadow dependency package {package}")
    originals = [path for path in paths if path.is_relative_to(src)]
    if any(paths[path].parts[0] in _TEST_ROOTS for path in originals):
        raise ImpactGitError("consumer src shadows its tests import root")
    return paths


def _working_package(
    root: Path, package: str
) -> tuple[str, dict[Path, Path], dict[Path, tuple[int, int, int, int, int, int]]]:
    manifest = Path("pyproject.toml")
    before = _file_identity((root / manifest).lstat())
    head = _revision(root, "HEAD")
    paths = _package_sources(root, package)
    state = {path: _file_identity((root / path).lstat()) for path in (*paths, manifest)}
    if before != state[manifest]:
        raise ImpactGitError("dependency metadata changed during analysis")
    return head, paths, state


def _verify_pinned_producer(root: Path, distribution: str, version: str) -> None:
    project = _table(_document(root, "pyproject.toml"), "project")
    name = project.get("name")
    if not isinstance(name, str) or _normalize(name) != distribution:
        raise ImpactGitError("pinned producer has a different Python distribution name")
    pinned = project.get(_VERSION)
    dynamic = project.get("dynamic")
    if isinstance(dynamic, list) and _VERSION in dynamic:
        raise ImpactGitError("pinned producer has a dynamic version without release proof")
    if not isinstance(pinned, str):
        raise ImpactGitError("pinned producer has no verifiable static release version")
    if pinned != version:
        raise ImpactGitError(
            f"pinned producer version {pinned!r} does not match consumer pin {version!r}"
        )


@contextmanager
def dependency_impact(consumer: Path, dependency: Path) -> Iterator[DependencyImpact]:
    """Bind the same consumer to the published and local dependency sources."""
    try:
        consumer, dependency = require_git_root(consumer), require_git_root(dependency)
        if consumer.is_relative_to(dependency) or dependency.is_relative_to(consumer):
            raise ImpactGitError("dependency impact needs two separate Git worktree roots")
        consumer_id = f"{_revision(consumer, 'HEAD')}:working-tree"
        distribution = _distribution(dependency)
        package = distribution.replace("-", "_")
        if not package.isidentifier():
            raise ImpactGitError("distribution name cannot identify a Python package")
        document = _document(consumer, "pyproject.toml")
        commit, version = _consumer_pin(consumer, document, distribution)
        with tempfile.TemporaryDirectory(prefix="archkeel-dependency-") as directory:
            parent = Path(directory).resolve()
            pinned = parent / "pinned"
            before_id = restore_pinned_tree(dependency, commit, pinned)
            _verify_pinned_producer(pinned, distribution, version)
            before, after = parent / "before", parent / "after"
            before.mkdir()
            shared = _copy_sources(before, consumer, _consumer_sources(consumer, document, package))
            shutil.copytree(before, after)
            old = _copy_package(before, pinned, dependency, _package_sources(pinned, package))
            working = _working_package(dependency, package)
            new = _copy_package(after, dependency, dependency, working[1])
            changes = compare_staged_package(parent / "diff", before, after, package)
            if working != _working_package(dependency, package):
                raise ImpactGitError("dependency worktree changed during staging")
            yield DependencyImpact(
                before,
                after,
                before_id,
                "working-tree",
                changes,
                shared | old,
                shared | new,
                consumer_id,
                distribution,
                version,
            )
            if working != _working_package(dependency, package):
                raise ImpactGitError("dependency worktree changed during analysis")
    except (OSError, CoreError) as error:
        raise ImpactGitError(str(error)) from error
