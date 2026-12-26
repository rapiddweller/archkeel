# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Read the folder layout of one language area of a repository (AD-638, AD-660); `init_draft`
finds the areas.

An area is one scan: a Python project, a Cargo workspace, a TypeScript project (or workspace) or
a Dart package. A repository with one area is drafted as one configuration (`init_draft`); a
repository with several is drafted as a system, one part for each area. Only the layout is read:
folders, `__init__.py`, `Cargo.toml`, `package.json` of workspace members and manifests. No source
file is read and no import is followed, so a layout gives no fact about the code. A layout that
this module cannot name soundly raises `NothingToDraft`.
"""

from __future__ import annotations

import os
import re
from collections.abc import Mapping
from dataclasses import dataclass, replace
from pathlib import Path, PurePosixPath
from typing import Final

from ..exchange.core_binding import python_requirement
from ..explorer.draft.plan import NothingToDraft as NothingToDraft
from ..explorer.draft.plan import python_target
from ..explorer.records.source_paths import matches_test_path as _is_test
from .init_binding import (
    _IGNORED as _IGNORED,
)
from .init_binding import (
    _ExistingScanConfig,
    _python_import_roots,
    _python_import_settings,
    _python_packages,
    _PythonManifestSettings,
    _resolve_local_roots,
    _scan_config,
    _table,
    _toml_document,
    _value,
)
from .init_binding import (
    _name as _name,
)

DOCUMENT: Final = "https://github.com/rapiddweller/archkeel/blob/main/docs/onboarding.md"


@dataclass(frozen=True)
class Part:
    """One drafted component: the label, module selectors, and repository-relative directory."""

    label: str
    packages: tuple[str, ...] = ()
    modules: tuple[str, ...] = ()
    directory: str = ""


@dataclass(frozen=True)
class Layout:
    """The scan that a layout names: language, namespace, roots, components and an extra line.

    `project` is the folder of the `pyproject.toml` of a Python scan; `crates` are the folders of
    the crates of a Rust scan (AD-784 reads their manifests for a binding); `root_name` names the
    root node when `namespace` is empty (multi-package Python).
    """

    language: str
    namespace: str
    roots: tuple[str, ...]
    parts: tuple[Part, ...]
    extra: str = ""
    note: str = ""
    project: str = ""
    crates: tuple[str, ...] = ()
    root_name: str = ""


def _refuse(why: str) -> NothingToDraft:
    return NothingToDraft(f"{why}. Write archkeel.toml by hand: {DOCUMENT}")


class UnsupportedRootCargo(NothingToDraft):
    """A root Cargo workspace that cannot be drafted without omitting its root package."""

    def __init__(self, message: str, members: list[Path]) -> None:
        super().__init__(message)
        self.members = members


def _members(root: Path, patterns: list[str], marker: str) -> list[Path]:
    """The workspace members: each folder that a pattern names (one `*` level) and that holds
    the marker file."""
    found: set[Path] = set()
    for pattern in patterns:
        # `.` names the folder itself (tokio: `fuzz` is its own workspace); `glob` refuses it.
        relative = PurePosixPath(pattern)
        if relative.is_absolute() or ".." in relative.parts:
            continue
        for path in root.glob(relative.as_posix()) if relative.parts else [root]:
            if path.is_dir() and (path / marker).is_file() and path.name not in _IGNORED:
                found.add(path)
    return sorted(found)


def _root_packages_and_modules(
    root: Path, folder: Path, bases: tuple[Path, ...], settings: _PythonManifestSettings
) -> tuple[list[Path], set[str]]:
    pkg_paths = [
        pkg
        for base in bases
        for pkg in _python_packages(
            base,
            root,
            settings,
            allow_namespace=(
                base != folder or settings.namespaces_opted_in or settings.include is not None
            ),
        )
    ]
    pkg_names = {p.name for p in pkg_paths}
    modules = {
        path.stem
        for base in bases
        for path in base.glob("*.py")
        if path.stem not in pkg_names and not _is_test(path.relative_to(root))
    }
    return pkg_paths, modules


def _multi_package_layout(
    root: Path,
    bases: tuple[Path, ...],
    pkg_paths: list[Path],
    modules: set[str],
    note: str,
    root_name: str,
    *,
    roots: tuple[str, ...] | None = None,
    exclude_tests: bool = False,
    ambiguous: bool = False,
) -> Layout:
    parts = [Part(p.name, (p.name,), directory=p.relative_to(root).as_posix()) for p in pkg_paths]
    if modules:
        parts.append(
            Part(_loose_modules_label({p.name for p in pkg_paths}), modules=tuple(sorted(modules)))
        )
    scan_roots = roots or tuple(base.relative_to(root).as_posix() or "." for base in bases)
    extra = (_TESTS if exclude_tests else "") + (
        "import_roots_ambiguous = true\n" if ambiguous else ""
    )
    return Layout("python", "", scan_roots, tuple(parts), extra, note=note, root_name=root_name)


def _layout_from_scan(
    root: Path,
    folder: Path,
    scan: _ExistingScanConfig,
    settings: _PythonManifestSettings,
    note: str,
) -> Layout:
    try:
        bases = _resolve_local_roots(folder, scan.roots, base=root, label="Python scan root")
    except ValueError as error:
        raise _refuse(str(error)) from error
    root_name = _name(settings.project_name or folder.name or root.name)
    if scan.namespace:
        ns_parts = tuple(scan.namespace.split("."))
        pkg_dir = next(
            (
                b
                for b in bases
                if b.parts[-len(ns_parts) :] == ns_parts
                or (len(ns_parts) == 1 and b.name == ns_parts[0])
            ),
            None,
        ) or next((b / Path(*ns_parts) for b in bases if (b / Path(*ns_parts)).is_dir()), None)
        if pkg_dir is None:
            raise _refuse(
                f"Python scan namespace {scan.namespace!r} has no directory under {scan.roots}"
            )
        return _python_single(
            root,
            pkg_dir,
            note,
            settings=settings,
            roots=scan.roots,
            namespace=scan.namespace,
            exclude_tests=scan.exclude_test_sources,
        )
    pkg_paths, modules = _root_packages_and_modules(root, folder, bases, settings)
    if not pkg_paths and not modules:
        raise _refuse("no top-level Python package or module in the configured scan roots")
    return _multi_package_layout(
        root,
        bases,
        pkg_paths,
        modules,
        note,
        root_name,
        roots=scan.roots,
        exclude_tests=scan.exclude_test_sources,
        ambiguous=scan.import_roots_ambiguous,
    )


def _python_layouts(root: Path, folder: Path | None = None) -> list[Layout]:
    """A Python project has an import-root scan or one scan per top-level package."""
    folder = folder or root
    try:
        settings = _python_import_settings(folder / "pyproject.toml")
        scan = _scan_config(folder / "archkeel.toml")
    except (ValueError, OSError) as error:
        raise _refuse(str(error)) from error
    required = python_requirement(folder)
    note = _python_note(required)
    if scan is not None:
        if scan.language != "python":
            return []
        project = folder.relative_to(root).as_posix() or "."
        return [replace(_layout_from_scan(root, folder, scan, settings, note), project=project)]
    try:
        bases, ambiguous = _python_import_roots(folder, settings)
    except (ValueError, OSError) as error:
        raise _refuse(str(error)) from error
    root_name = _name(settings.project_name or folder.name or root.name)
    if bases:
        pkg_paths, modules = _root_packages_and_modules(root, folder, bases, settings)
        if not ambiguous and len(bases) == 1 and len(pkg_paths) == 1 and modules <= {"__init__"}:
            layouts = [_python_single(root, pkg_paths[0], note, settings=settings)]
        elif pkg_paths or modules:
            layouts = [
                _multi_package_layout(
                    root, bases, pkg_paths, modules, note, root_name, ambiguous=ambiguous
                )
            ]
        else:
            raise _refuse("no top-level Python package or module in the import roots")
    else:
        found = _python_packages(folder, root, settings, allow_namespace=False)
        if not found:
            where = folder.relative_to(root).as_posix()
            raise _refuse(f"no top-level Python package (a folder with __init__.py) in {where}")
        layouts = [_python_single(root, package, note, settings=settings) for package in found]
    project = folder.relative_to(root).as_posix() or "."
    target = python_target(required)
    return [replace(layout, project=project, extra=layout.extra + target) for layout in layouts]


def _loose_modules_label(packages: set[str]) -> str:
    labels = {re.sub(r"_+", "_", _name(name)) for name in packages}
    if "root" not in labels:
        return "root"
    index = 1
    label = "modules"
    while label in labels:
        index += 1
        label = f"modules_{index}"
    return label


def _python_single(
    root: Path,
    package: Path,
    note: str,
    *,
    settings: _PythonManifestSettings | None = None,
    roots: tuple[str, ...] | None = None,
    namespace: str | None = None,
    exclude_tests: bool = False,
) -> Layout:
    """The scan of one package: a component for each subpackage directory that holds Python."""
    ns = namespace or package.name
    active = settings or _PythonManifestSettings()
    subpkgs = _python_packages(package, root, active, prefix=ns, allow_namespace=True)
    parts = [
        Part(p.name, (f"{ns}.{p.name}",), directory=p.relative_to(root).as_posix()) for p in subpkgs
    ]
    labels = {part.label for part in parts}
    loose_modules = _beside(ns, package, labels, True, exclude_tests)
    parts.append(Part(_loose_modules_label(labels), modules=loose_modules))
    scan = roots or (package.relative_to(root).as_posix() or ".",)
    extra = _TESTS if exclude_tests else ""
    return Layout("python", ns, scan, tuple(parts), extra, note=note, root_name=ns)


def _beside(
    namespace: str, folder: Path, taken: set[str], itself: bool, exclude_tests: bool = False
) -> tuple[str, ...]:
    """The modules directly in `folder`: the package itself and each `.py` file beside the parts."""
    return tuple(
        ([namespace] if itself and (folder / "__init__.py").is_file() else [])
        + [
            f"{namespace}.{path.stem}"
            for path in sorted(folder.glob("*.py"))
            if path.stem != "__init__"
            and path.stem not in taken
            and (not exclude_tests or not _is_test(Path(path.name)))
        ]
    )


def _python_note(required: str) -> str:
    if required:
        return ""
    return (
        "pyproject.toml has no [project].requires-python: the core cannot prove the scan scope "
        "(UNKNOWN: scope_proof) until it does."
    )


def _rust_layout(repo: Path, root: Path) -> Layout | None:
    """One component for each crate of the Cargo workspace in `root` (a folder of the repository
    `repo`), or the layout of the one crate there (`_rust_crate`); `None` for neither."""
    manifest = root / "Cargo.toml"
    if not manifest.is_file():
        return None
    document = _toml_document(manifest)
    if document is None:
        raise _refuse(f"{manifest.relative_to(repo).as_posix()} is not valid TOML")
    workspace = _table(document, "workspace")
    if workspace is None:
        return _rust_crate(repo, root, document)
    raw_members = workspace.get("members")
    patterns = (
        [item for item in raw_members if isinstance(item, str)]
        if isinstance(raw_members, list)
        else []
    )
    parts: list[Part] = []
    crates: list[str] = []
    # The scan reads every crate below the root, also one that `members` does not name (a fuzz
    # workspace, an excluded test crate): each needs an owner, after the members.
    named = _members(root, patterns, "Cargo.toml")
    for crate in [*named, *(path for path in _crates_below(root) if path not in named)]:
        crate_name = _value(_table(_toml_document(crate / "Cargo.toml"), "package"), "name")
        if crate_name:
            name = crate_name.replace("-", "_")
            crate_rel = crate.relative_to(repo).as_posix()
            if crate_rel == ".":
                source = (crate / "src").resolve()
                targets = [_table(document, "lib")]
                bins = document.get("bin")
                if isinstance(bins, list):
                    targets.extend(target for target in bins if isinstance(target, dict))
                for target in targets:
                    path = _value(target, "path")
                    if path and not (crate / path).resolve().is_relative_to(source):
                        raise UnsupportedRootCargo(
                            str(
                                _refuse(
                                    f"the root Cargo target {path!r} is outside src; "
                                    "write the contract by hand"
                                )
                            ),
                            [member for member in named if member != root],
                        )
                if not source.is_dir() or source != crate / "src":
                    raise UnsupportedRootCargo(
                        str(
                            _refuse(
                                "the root Cargo package has no regular src folder; "
                                "write the contract by hand"
                            )
                        ),
                        [member for member in named if member != root],
                    )
            parts.append(
                Part(
                    _name(crate_name),
                    (f"{_name(root.name or repo.name)}.{name}",),
                    directory="src" if crate_rel == "." else crate_rel,
                )
            )
            crates.append(crate_rel)
    if len(parts) < 2:
        raise _refuse("the Cargo workspace names fewer than two crates with a [package] name")
    scan = root.relative_to(repo).as_posix()
    # Test, bench and example code stays out of the scan, as for one crate (#1612) and TypeScript:
    # a dev-dependency back to a sibling crate is no edge of the production graph (#1680).
    namespace = _name(root.name or repo.name)
    return Layout("rust", namespace, (scan,), tuple(parts), _RUST_TESTS, crates=tuple(crates))


def _crates_below(root: Path) -> list[Path]:
    """Each folder at or below `root` with a `Cargo.toml`, without hidden or generated folders."""
    found = []
    for folder, names, files in os.walk(root):
        names[:] = sorted(n for n in names if n not in _IGNORED and not n.startswith("."))
        if "Cargo.toml" in files:
            found.append(Path(folder))
    return found


def _in_workspace(repo: Path, folder: Path) -> bool:
    """Whether a `Cargo.toml` with `[workspace]` lies in a folder above `folder`, in `repo`."""
    for above in folder.parents:
        if not above.is_relative_to(repo):
            return False
        manifest = above / "Cargo.toml"
        if manifest.is_file() and _table(_toml_document(manifest), "workspace") is not None:
            return True
    return False


def _rust_crate(repo: Path, root: Path, document: Mapping[str, object]) -> Layout | None:
    """The scan of one crate that no workspace holds (#1612): a component for each top module
    beside the crate root file (a `.rs` file or a folder that holds Rust), and `root` for the crate
    root and its build script. The collector names the crate `<namespace>.<package>` with `_` for
    `-`. Test, bench and example targets stay out of the scan, as for a TypeScript draft."""
    package = _table(document, "package")
    name = _value(package, "name")
    if not name or _in_workspace(repo, root):
        return None
    stated = _value(_table(document, "lib"), "path")
    files = [stated] if stated else ["src/lib.rs", "src/main.rs"]
    top = next((root / file for file in files if (root / file).is_file()), None)
    if top is None:
        raise _refuse(f"the crate {name} has no src/lib.rs or src/main.rs")
    namespace = _name(root.name or repo.name)
    module = f"{namespace}.{name.replace('-', '_')}"
    names = sorted(
        {p.stem for p in top.parent.glob("*.rs") if p != top and p.name != "main.rs"}
        | {
            p.name
            for p in top.parent.iterdir()
            if p.is_dir() and p.name != "bin" and any(p.rglob("*.rs"))
        }
    )
    parts = [Part(_name(n), (f"{module}.{n}",)) for n in names if re.fullmatch(r"[A-Za-z_]\w*", n)]
    # Cargo builds `build.rs` unless `build = false`, and a stated `build = "path"` instead.
    raw_build = package.get("build") if package is not None else None
    off = raw_build is False
    build = (isinstance(raw_build, str) and bool(raw_build)) or (
        not off and (root / "build.rs").is_file()
    )
    script = (f"{module}.build_script",) if build else ()
    # The collector reads the manifest as a module `cargo_toml`, with `_` until the name is free.
    manifest = "cargo_toml"
    while manifest in names:
        manifest += "_"
    parts.append(Part("root", modules=(module, *script, f"{module}.{manifest}")))
    scan = root.relative_to(repo).as_posix()
    return Layout("rust", namespace, (scan,), tuple(parts), _RUST_TESTS, crates=(scan,))


_DEPTH: Final = 3
# The tsconfig of a project leaves its test files out; the scan then reports each as a gap that
# leaves the whole scope unknown. A draft leaves them out of the scan too (the result says so).
_TESTS: Final = "exclude_test_sources = true\n"
_RUST_TESTS: Final = "# Rust examples and tests are excluded from the scan.\n" + _TESTS


@dataclass(frozen=True)
class Area:
    """One language area: where it lies (a repository-relative folder) and what it drafts."""

    folder: str
    layout: Layout

    @property
    def label(self) -> str:
        """The part id before the names of several areas are made unique: the folder name, or for
        the root the name of the project (its namespace), not its language (#1709)."""
        return (
            _name(Path(self.folder).name)
            if self.folder != "."
            else self.layout.namespace or self.layout.language
        )


def _folders(repo: Path) -> list[Path]:
    """The folders of the repository down to `_DEPTH`, the root first, without hidden or
    generated folders."""
    found, level = [repo], [repo]
    for _ in range(_DEPTH):
        level = [
            child
            for folder in level
            for child in sorted(folder.iterdir())
            if child.is_dir() and child.name not in _IGNORED and not child.name.startswith(".")
        ]
        found += level
    return found


_PUBSPEC_NAME: Final = re.compile(
    r'^name:[ \t]*(?:(?P<plain>[A-Za-z0-9_]+)|"(?P<double>[A-Za-z0-9_]+)"|'
    r"'(?P<single>[A-Za-z0-9_]+)')(?:[ \t]+#[^\r\n]*)?[ \t]*\r?$",
    re.M,
)


def _dart_layout(repo: Path, folder: Path) -> Layout:
    """One component for each folder of `lib`; the files beside them are the component `root`.
    The namespace is the package name of pubspec.yaml; a module is the namespace and the path
    below `lib` without `.dart`."""
    text = (folder / "pubspec.yaml").read_text(encoding="utf-8-sig")
    found = _PUBSPEC_NAME.search(text)
    namespace = (found["plain"] or found["double"] or found["single"]) if found else None
    lib = folder / "lib"
    if not namespace or not lib.is_dir():
        raise _refuse(f"{folder.relative_to(repo).as_posix()} has no pubspec name or no lib folder")
    parts = [
        Part(_name(path.name), (f"{namespace}.{path.name}",))
        for path in sorted(lib.iterdir())
        if path.is_dir() and any(path.rglob("*.dart"))
    ]
    modules = tuple(f"{namespace}.{path.stem}" for path in sorted(lib.glob("*.dart")))
    if modules:
        parts.append(Part("root", modules=modules))
    if not parts:
        raise _refuse(f"no Dart code in {lib.relative_to(repo).as_posix()}")
    return Layout("dart", namespace, (lib.relative_to(repo).as_posix(),), tuple(parts))
