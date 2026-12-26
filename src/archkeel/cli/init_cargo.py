# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Identify Cargo areas for init."""

import os
import re
from collections.abc import Mapping
from pathlib import Path

from .init_areas import (
    _IGNORED,
    _TESTS,
    DOCUMENT,
    Layout,
    NothingToDraft,
    Part,
    _members,
    _name,
    _refuse,
)
from .init_binding import _table, _toml_document, _value


class UnsupportedRootCargo(NothingToDraft):
    """A root Cargo workspace that cannot be drafted without omitting its root package."""

    def __init__(self, reason: str, members: list[Path]) -> None:
        super().__init__(
            f"{reason}; write the contract by hand. Write archkeel.toml by hand: {DOCUMENT}"
        )
        self.members = members


def _root_cargo_problem(crate: Path, document: Mapping[str, object]) -> str | None:
    source = (crate / "src").resolve()
    targets = [_table(document, "lib")]
    bins = document.get("bin")
    if isinstance(bins, list):
        targets.extend(target for target in bins if isinstance(target, dict))
    for target in targets:
        path = _value(target, "path")
        if path and not (crate / path).resolve().is_relative_to(source):
            return f"the root Cargo target {path!r} is outside src"
    if not source.is_dir() or source != crate / "src":
        return "the root Cargo package has no regular src folder"
    return None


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
            if crate_rel == "." and (problem := _root_cargo_problem(crate, document)):
                raise UnsupportedRootCargo(problem, [member for member in named if member != root])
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


_RUST_TESTS = "# Rust examples and tests are excluded from the scan.\n" + _TESTS
