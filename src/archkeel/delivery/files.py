# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Publish complete files inside a directory pinned by the caller."""

import os
import secrets
from pathlib import Path


def write_temporary(directory: int, payload: bytes) -> str:
    """Return a flushed temporary file name. The caller must rename or unlink it."""
    temporary = f".archkeel-{secrets.token_hex(16)}"
    descriptor = os.open(
        temporary,
        os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW,
        0o600,
        dir_fd=directory,
    )
    try:
        with os.fdopen(descriptor, "wb") as stream:
            stream.write(payload)
            stream.flush()
            os.fsync(stream.fileno())
        return temporary
    except BaseException:
        os.unlink(temporary, dir_fd=directory)
        raise


def write_new_at(directory: int, name: str, payload: bytes) -> None:
    """Publish a new file within the caller's open directory."""
    if Path(name).name != name or name in ("", ".", ".."):
        raise ValueError("expected a single file name")
    temporary = write_temporary(directory, payload)
    try:
        os.link(temporary, name, src_dir_fd=directory, dst_dir_fd=directory)
    finally:
        os.unlink(temporary, dir_fd=directory)
