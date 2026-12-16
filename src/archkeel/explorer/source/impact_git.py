# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Git comparison inputs for Explorer code impact."""

from __future__ import annotations

import hashlib
import os
import re
import shutil
import stat
import sys
import tempfile
from collections import defaultdict
from collections.abc import Iterator, Sequence
from contextlib import contextmanager
from dataclasses import dataclass, replace
from enum import StrEnum
from io import BufferedReader
from pathlib import Path
from typing import Literal

from ...exchange.core_json import CoreError
from ...exchange.native_scan import (
    prepare_disposable_git,
    read_git,
    tracked_and_unignored,
)

_REGULAR = b"100644"
_EXECUTABLE = b"100755"
_GITLINK = b"160000"
_SYMLINK = b"120000"
_COMMIT = b"commit"
_BLOB = b"blob"
_MERGED = b"0"
_LF = b"\n"
_NUL = "\0"
_GIT_DIR = ".git"
_PARENT = ".."
_WIN32 = "win32"
_DRIVE_SEPARATOR = ":"
_FILES = (_REGULAR, _EXECUTABLE)
_PATCH = re.compile(rb"^diff --git (?:before|after)/([0-9]+) (?:before|after)/\1$")
_HUNK = re.compile(rb"^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@")
_OID = re.compile(rb"[0-9a-f]{40}(?:[0-9a-f]{24})?")
_Ranges = tuple[tuple[int, int], ...]


class ImpactMode(StrEnum):
    """The supported comparison bases."""

    LOCAL = "local"
    VERSION = "version"
    BRANCH = "branch"
    MR = "mr"
    DEPENDENCY = "dependency"


class ImpactGitError(ValueError):
    """The requested comparison cannot be prepared safely."""


@dataclass(frozen=True)
class EmptyHunk:
    """The gap after one line and the changed lines on the opposite side."""

    after_line: int
    opposite_start: int


@dataclass(frozen=True)
class FileChange:
    """Before and after repository paths and inclusive changed line ranges."""

    before_path: str | None
    after_path: str | None
    before_ranges: _Ranges
    after_ranges: _Ranges
    status: Literal["added", "deleted", "modified", "renamed"]
    before_empty: tuple[EmptyHunk, ...] = ()
    after_empty: tuple[EmptyHunk, ...] = ()


@dataclass(frozen=True)
class ImpactSnapshot:
    """The source roots, their comparison identities, and Git changes."""

    before_root: Path
    after_root: Path
    before_id: str
    after_id: str
    changes: tuple[FileChange, ...]


@dataclass(frozen=True)
class _Entry:
    mode: bytes
    digest: bytes


def _revision(root: Path, ref: str) -> str:
    if not ref.strip() or _NUL in ref:
        raise ImpactGitError("a Git commit or ref is required")
    result = read_git(root, ["rev-parse", "--verify", "--end-of-options", ref + "^{commit}"])
    return _oid(result.strip())


def _oid(value: bytes) -> str:
    if not _OID.fullmatch(value):
        raise ImpactGitError("Git did not identify one commit")
    return value.decode("ascii")


def _safe_path(name: Path) -> Path:
    if (
        not name.parts
        or name.anchor
        or _PARENT in name.parts
        or any(part.casefold() == _GIT_DIR for part in name.parts)
        or (sys.platform == _WIN32 and any(_DRIVE_SEPARATOR in part for part in name.parts))
    ):
        raise ImpactGitError(f"unsafe snapshot path: {name}")
    return name


def _commit_tree(repo: Path, revision: str, root: Path) -> dict[Path, _Entry]:
    root.mkdir()
    entries: dict[Path, _Entry] = {}
    blobs: list[tuple[Path, bytes, bytes]] = []
    for record in read_git(repo, ["ls-tree", "-r", "-z", revision]).split(b"\0"):
        if not record:
            continue
        header, name = record.split(b"\t", 1)
        mode, kind, oid = header.split(b" ")
        path = _safe_path(Path(os.fsdecode(name)))
        if kind == _BLOB:
            blobs.append((path, mode, oid))
        elif kind == _COMMIT and mode == _GITLINK:
            entries[path] = _Entry(mode, oid)
        else:
            raise ImpactGitError(f"unsupported Git tree entry: {path}")
    if blobs:
        _restore_blobs(repo, root, blobs, entries)
    prepare_disposable_git(root)
    return entries


def _restore_blobs(
    repo: Path,
    root: Path,
    blobs: list[tuple[Path, bytes, bytes]],
    entries: dict[Path, _Entry],
) -> None:
    with tempfile.TemporaryFile() as batch:
        read_git(
            repo,
            ["cat-file", "--batch"],
            input_bytes=_LF.join(oid for _, _, oid in blobs) + _LF,
            output=batch,
        )
        batch.seek(0)
        for path, mode, oid in blobs:
            header = batch.readline().split()
            if len(header) != 3 or header[:2] != [oid, _BLOB]:
                raise ImpactGitError(f"Git did not supply the pinned blob for {path}")
            size = int(header[2])
            digest = hashlib.sha256()
            if mode == _SYMLINK:
                digest.update(batch.read(size))
            elif mode in _FILES:
                file = root / path
                file.parent.mkdir(parents=True, exist_ok=True)
                with file.open("xb") as opened:
                    left = size
                    while left:
                        chunk = batch.read(min(left, 1 << 20))
                        if not chunk:
                            raise ImpactGitError(f"Git returned a truncated blob for {path}")
                        digest.update(chunk)
                        opened.write(chunk)
                        left -= len(chunk)
                if mode == _EXECUTABLE:
                    file.chmod(0o755)
            else:
                raise ImpactGitError(f"unsupported Git blob mode: {path}")
            if batch.read(1) != _LF:
                raise ImpactGitError(f"Git returned an invalid blob for {path}")
            entries[path] = _Entry(mode, digest.digest())


def _source_fd(file: str, flags: int) -> int:
    if sys.platform != _WIN32:
        flags |= os.O_NOFOLLOW | os.O_NONBLOCK
    if os.open not in os.supports_dir_fd:
        return os.open(file, flags)
    # A parent can be replaced after lstat. Open each directory without following links.
    directory_flags = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW
    parts = Path(file).parts
    directory = os.open(parts[0], directory_flags)
    try:
        for part in parts[1:-1]:
            child = os.open(part, directory_flags, dir_fd=directory)
            os.close(directory)
            directory = child
        return os.open(parts[-1], flags, dir_fd=directory)
    finally:
        os.close(directory)


@contextmanager
def open_regular(file: Path, expected: os.stat_result) -> Iterator[BufferedReader]:
    """Open the expected regular file without following a replacement."""
    with open(file, "rb", opener=_source_fd) as stream:
        identity = _file_identity(expected)
        if _file_identity(os.fstat(stream.fileno())) != identity:
            raise ImpactGitError(f"working tree file changed during analysis: {file}")
        yield stream
        if _file_identity(os.fstat(stream.fileno())) != identity:
            raise ImpactGitError(f"working tree file changed during analysis: {file}")


def _file_identity(info: os.stat_result) -> tuple[int, int, int, int, int, int]:
    return (
        info.st_dev,
        info.st_ino,
        info.st_mode,
        info.st_size,
        info.st_mtime_ns,
        info.st_ctime_ns,
    )


def _index_gitlinks(repo: Path, pathspec: Sequence[str]) -> dict[Path, _Entry]:
    entries: dict[Path, _Entry] = {}
    staged = read_git(repo, ["ls-files", "--stage", "-z", *pathspec])
    for record in staged.split(b"\0"):
        if not record.startswith(_GITLINK + b" "):
            continue
        header, name = record.split(b"\t", 1)
        mode, oid, stage = header.split(b" ")
        path = _safe_path(Path(os.fsdecode(name)))
        if stage != _MERGED:
            raise ImpactGitError(f"unmerged submodule index entry: {path}")
        entries[path] = _Entry(mode, oid)
    return entries


def _working_tree(repo: Path, *, pathspec: Sequence[str] = ()) -> dict[Path, _Entry]:
    gitlinks = _index_gitlinks(repo, pathspec)
    entries: dict[Path, _Entry] = {}
    for path in sorted(tracked_and_unignored(repo, pathspec=pathspec)):
        file = repo / _safe_path(path)
        if file.parent.resolve() != file.parent:
            raise ImpactGitError(f"a working tree path has a linked parent: {path}")
        try:
            info = file.lstat()
        except FileNotFoundError:
            if path in gitlinks:
                entries[path] = gitlinks[path]
            continue
        if stat.S_ISREG(info.st_mode):
            mode = _EXECUTABLE if info.st_mode & stat.S_IXUSR else _REGULAR
            with open_regular(file, info) as stream:
                entries[path] = _Entry(mode, hashlib.file_digest(stream, "sha256").digest())
        elif stat.S_ISLNK(info.st_mode):
            entries[path] = _Entry(
                _SYMLINK, hashlib.sha256(os.fsencode(os.readlink(file))).digest()
            )
        elif stat.S_ISDIR(info.st_mode):
            if (file / _GIT_DIR).exists():
                entries[path] = _Entry(_GITLINK, _revision(file, "HEAD").encode())
            elif path in gitlinks:
                entries[path] = gitlinks[path]
        else:
            raise ImpactGitError(f"unsupported working tree file: {path}")
    return entries


def _patch_input(source: Path, entry: _Entry | None, target: Path) -> None:
    if entry is None or entry.mode not in _FILES:
        return
    if source.parent.resolve() != source.parent:
        raise ImpactGitError(f"a diff input has a linked parent: {source}")
    info = source.lstat()
    with open_regular(source, info) as stream, target.open("wb") as copy:
        if not stat.S_ISREG(info.st_mode):
            raise ImpactGitError(f"a diff input is no longer a regular file: {source}")
        shutil.copyfileobj(stream, copy)
    with target.open("rb") as stream:
        if hashlib.file_digest(stream, "sha256").digest() != entry.digest:
            raise ImpactGitError(f"a diff input changed during analysis: {source}")


def _read_patches(scratch: Path, changes: list[FileChange], expected: set[int]) -> None:
    if not expected:
        return
    # Numeric file names keep arbitrary Git paths out of the patch grammar.
    # Git sorts these names lexically, so associate each hunk by its header.
    args = [
        "diff",
        "--no-index",
        "--no-prefix",
        "--no-renames",
        "--no-ext-diff",
        "--no-textconv",
        "--no-color",
        "--diff-algorithm=myers",
        "--no-indent-heuristic",
        "--unified=0",
        "--",
        "before",
        "after",
    ]
    ranges: dict[int, tuple[list[tuple[int, int]], list[tuple[int, int]]]] = {}
    empty: dict[int, tuple[list[EmptyHunk], list[EmptyHunk]]] = {}
    current = None
    with tempfile.TemporaryFile() as patch:
        read_git(scratch, args, diff=True, output=patch)
        patch.seek(0)
        for line in patch:
            if line.startswith(b"diff --git "):
                header = _PATCH.match(line)
                if not header or (index := int(header[1])) not in expected:
                    raise ImpactGitError("unexpected Git patch header")
                expected.remove(index)
                current = ranges[index] = ([], [])
                gaps = empty[index] = ([], [])
            elif match := _HUNK.match(line):
                if current is None:
                    raise ImpactGitError("Git hunk has no file header")
                a, ac, b, bc = match.groups()
                for start, count, opposite, spans, anchors in (
                    (a, ac, b, current[0], gaps[0]),
                    (b, bc, a, current[1], gaps[1]),
                ):
                    length = int(count) if count else 1
                    if length:
                        first = int(start)
                        spans.append((first, first + length - 1))
                    else:
                        anchors.append(EmptyHunk(int(start), int(opposite)))
    if expected:
        raise ImpactGitError("Git did not compare all changed files")
    for index, (old, new) in ranges.items():
        change = changes[index]
        before_empty, after_empty = empty[index]
        changes[index] = replace(
            change,
            before_ranges=tuple(old),
            after_ranges=tuple(new),
            before_empty=tuple(before_empty) if change.before_path is not None else (),
            after_empty=tuple(after_empty) if change.after_path is not None else (),
        )


def _renames(before: dict[Path, _Entry], after: dict[Path, _Entry]) -> dict[Path, Path]:
    removed: dict[_Entry, list[Path]] = defaultdict(list)
    added: dict[_Entry, list[Path]] = defaultdict(list)
    for path in before.keys() - after.keys():
        removed[before[path]].append(path)
    for path in after.keys() - before.keys():
        added[after[path]].append(path)
    return {
        paths[0]: added[entry][0]
        for entry, paths in removed.items()
        if len(paths) == len(added.get(entry, ())) == 1
    }


def _changes(
    scratch: Path,
    before_root: Path,
    after_root: Path,
    before: dict[Path, _Entry],
    after: dict[Path, _Entry],
) -> tuple[FileChange, ...]:
    left, right = scratch / "before", scratch / "after"
    left.mkdir(parents=True)
    right.mkdir()
    expected: set[int] = set()
    renamed = _renames(before, after)
    destinations = set(renamed.values())
    changes = []
    for path in sorted((before.keys() | after.keys()) - destinations):
        target = renamed.get(path, path)
        old, new = before.get(path), after.get(target)
        if path != target:
            changes.append(FileChange(path.as_posix(), target.as_posix(), (), (), "renamed"))
            continue
        if old == new:
            continue
        old_blob = old.digest if old and old.mode in _FILES else None
        new_blob = new.digest if new and new.mode in _FILES else None
        if old_blob != new_blob:
            index = len(changes)
            _patch_input(before_root / path, old, left / str(index))
            _patch_input(after_root / path, new, right / str(index))
            expected.add(index)
        changes.append(
            FileChange(
                path.as_posix() if old is not None else None,
                path.as_posix() if new is not None else None,
                (),
                (),
                "added" if old is None else "deleted" if new is None else "modified",
            )
        )
    _read_patches(scratch, changes, expected)
    return tuple(changes)


def require_git_root(repo: Path) -> Path:
    """Resolve and verify the root of a Git worktree."""
    repo = repo.resolve(strict=True)
    top = os.fsdecode(read_git(repo, ["rev-parse", "--show-toplevel"]).removesuffix(_LF))
    if Path(top).resolve() != repo:
        raise ImpactGitError("code impact requires the Git worktree root")
    return repo


def _pinned_commit(repo: Path, commit: str) -> str:
    if re.fullmatch(r"[a-fA-F0-9]{7,64}", commit) is None:
        raise ImpactGitError("version impact requires a pinned commit ID")
    revision = _revision(repo, commit.lower())
    if not revision.startswith(commit.lower()):
        raise ImpactGitError("version impact requires a pinned commit ID")
    return revision


def restore_pinned_tree(repo: Path, commit: str, root: Path) -> str:
    """Restore a verified pinned commit into a new disposable scan directory."""
    repo = require_git_root(repo)
    revision = _pinned_commit(repo, commit)
    _commit_tree(repo, revision, root)
    return revision


def compare_staged_package(
    scratch: Path, before_root: Path, after_root: Path, package: str
) -> tuple[FileChange, ...]:
    """Diff a Python package at the same relative path in two staged trees."""
    pathspec = ("--", package)
    before = _working_tree(before_root, pathspec=pathspec)
    after = _working_tree(after_root, pathspec=pathspec)
    return _changes(scratch, before_root, after_root, before, after)


@contextmanager
def prepare_impact(
    repo: Path,
    *,
    mode: str = ImpactMode.LOCAL,
    target: str | None = None,
    head: str | None = None,
    commit: str | None = None,
) -> Iterator[ImpactSnapshot]:
    """Bind the baseline and, for an MR, materialize its submitted commit."""
    try:
        repo = require_git_root(repo)
        after_id = "working-tree"
        if mode == ImpactMode.LOCAL and target is None and head is None and commit is None:
            before_id = _revision(repo, "HEAD")
        elif mode == ImpactMode.VERSION and commit is not None and target is None and head is None:
            before_id = _pinned_commit(repo, commit)
        elif mode == ImpactMode.BRANCH and target is not None and head is None and commit is None:
            before_id = _merge_base(repo, target, "HEAD")
        elif mode == ImpactMode.MR and target is not None and head is not None and commit is None:
            after_id = _revision(repo, head)
            before_id = _merge_base(repo, target, after_id)
        else:
            raise ImpactGitError("invalid Git baseline arguments for code impact")
        with tempfile.TemporaryDirectory(prefix="archkeel-impact-") as directory:
            scratch = Path(directory).resolve()
            before_root = scratch / "before"
            before = _commit_tree(repo, before_id, before_root)
            after_root = repo
            if mode == ImpactMode.MR:
                after_root = scratch / "after"
                after = _commit_tree(repo, after_id, after_root)
            else:
                after = _working_tree(repo)
            changes = _changes(scratch / "diff", before_root, after_root, before, after)
            yield ImpactSnapshot(before_root, after_root, before_id, after_id, changes)
    except (OSError, CoreError) as error:
        raise ImpactGitError(str(error)) from error


def _merge_base(repo: Path, target: str, head: str) -> str:
    base = read_git(repo, ["merge-base", "--all", _revision(repo, target), head])
    return _oid(base.strip())
