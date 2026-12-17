# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Atomically write command output and immutable companion files (AD-440)."""

import hashlib
import os
import stat
from pathlib import Path

from ..delivery.files import write_new_at, write_temporary


def _parent(path: Path) -> int:
    # Resolve ancestor links once; the handle pins the directory used for the atomic replacement.
    if os.name != "posix":
        raise OSError("atomic report output needs directory handles on this platform")
    flags = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW
    try:
        parent = path.parent.resolve(strict=True)
        return os.open(parent, flags)
    except (OSError, RuntimeError) as error:
        raise OSError(f"cannot open report parent directory {path.parent}: {error}") from error


def _target(directory: int, name: str) -> None:
    try:
        mode = os.stat(name, dir_fd=directory, follow_symlinks=False).st_mode
    except FileNotFoundError:
        return
    if not stat.S_ISREG(mode):
        raise OSError("the report target must be a regular file, not a directory or link")


def write_output(
    path: Path, payload: bytes, *, companion: tuple[Path, bytes] | None = None
) -> None:
    """Atomically replace the report after writing its optional immutable companion."""
    directory = _parent(path)
    try:
        _target(directory, path.name)
        if companion is not None:
            companion_path, content = companion
            try:
                write_new(companion_path, content)
            except FileExistsError:
                descriptor = os.open(companion_path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
                with os.fdopen(descriptor, "rb") as existing:
                    if not stat.S_ISREG(os.fstat(existing.fileno()).st_mode):
                        raise OSError("the gap records file is not a regular file") from None
                    if (
                        hashlib.file_digest(existing, "sha256").digest()
                        != hashlib.sha256(content).digest()
                    ):
                        raise OSError(
                            "the existing gap records file has a different digest"
                        ) from None
        temporary = write_temporary(directory, payload)
        try:
            _target(directory, path.name)
            os.replace(temporary, path.name, src_dir_fd=directory, dst_dir_fd=directory)
        except BaseException:
            os.unlink(temporary, dir_fd=directory)
            raise
    finally:
        os.close(directory)


def write_new(path: Path, payload: bytes) -> None:
    """Create one regular file that does not exist, with all of its bytes, or fail.

    The bytes go to a temporary file in the directory of `path`; the file is then linked under its
    name, which fails when the name exists, also as a link, and when it appears during the write. It
    never replaces a file (`--timings`, #659)."""
    directory = _parent(path)
    try:
        write_new_at(directory, path.name, payload)
    finally:
        os.close(directory)
