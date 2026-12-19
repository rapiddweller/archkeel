# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Shared constants and result types for snapshot identity checks.

All tree hashing and freshness decisions live in `archkeel-core check-identity`
and are invoked by `shell-publish` (`publish/current_store.py`), never here.
"""

from __future__ import annotations

import os
from collections.abc import Callable, Mapping
from typing import Literal, TypeAlias, overload

from .store import SnapshotIdentity

CONNECTORS = ".archkeel.connectors.json"
_ALLOW_BUILD = "ARCHKEEL_ALLOW_BUILD"
CARGO_MANIFEST = "Cargo.toml"
CARGO_LOCK = "Cargo.lock"
_ENABLED = "1"

FingerprintResult: TypeAlias = (
    SnapshotIdentity
    | tuple[SnapshotIdentity, Mapping[str, str]]
    | tuple[SnapshotIdentity, Mapping[str, str], str | None]
    | tuple[SnapshotIdentity | None, str | None]
    | None
)


def build_allowed() -> bool:
    """Only the operator can permit Cargo to run build scripts (AD-1130)."""
    return os.environ.get(_ALLOW_BUILD) == _ENABLED


@overload
def unpack_fingerprint(
    fingerprint: Callable[[], FingerprintResult] | None,
) -> tuple[SnapshotIdentity | None, Mapping[str, str] | None]: ...


@overload
def unpack_fingerprint(
    fingerprint: Callable[[], FingerprintResult] | None,
    *,
    include_checked_at: Literal[True],
) -> tuple[SnapshotIdentity | None, Mapping[str, str] | None, str | None]: ...


def unpack_fingerprint(
    fingerprint: Callable[[], FingerprintResult] | None,
    *,
    include_checked_at: bool = False,
) -> (
    tuple[SnapshotIdentity | None, Mapping[str, str] | None]
    | tuple[SnapshotIdentity | None, Mapping[str, str] | None, str | None]
):
    """Normalize a freshness callback result to `(identity, digests[, checked_at])`."""
    if fingerprint is None:
        return (None, None, None) if include_checked_at else (None, None)
    value = fingerprint()
    if value is None:
        return (None, None, None) if include_checked_at else (None, None)
    if isinstance(value, SnapshotIdentity):
        return (value, None, None) if include_checked_at else (value, None)
    if len(value) == 3:
        ident, digests, checked_at = value
        return (ident, digests, checked_at) if include_checked_at else (ident, digests)
    first, second = value
    if isinstance(second, str) or second is None:
        return (first, None, second) if include_checked_at else (first, None)
    return (first, second, None) if include_checked_at else (first, second)
