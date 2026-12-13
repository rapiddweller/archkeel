# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
from enum import StrEnum
from typing import Protocol


class _BackendName(StrEnum):
    MEMORY = "memory"
    FILE = "file"
    CLOUD = "cloud"


class Backend(Protocol):
    def write(self, sku: str, quantity: int, total_cents: int) -> None: ...


def load_backend(name: str) -> Backend:
    # The cloud backend needs the optional `cloud` extra, so imports stay in the branches.
    if name == _BackendName.MEMORY:
        from .memory import BACKEND
    elif name == _BackendName.FILE:
        from .file import BACKEND
    elif name == _BackendName.CLOUD:
        from .cloud import BACKEND
    else:
        raise ValueError(
            f"unknown ORDERS_BACKEND {name!r}; expected one of {sorted(k.value for k in _BackendName)}"
        )
    return BACKEND


__all__ = ["Backend", "load_backend"]
