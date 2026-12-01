# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
from typing import Protocol


class Backend(Protocol):
    def write(self, sku: str, quantity: int, total_cents: int) -> None: ...


def load_backend(name: str) -> Backend:
    # The cloud backend needs the optional `cloud` extra, so imports stay in the branches.
    if name == "memory":
        from .memory import BACKEND
    elif name == "file":
        from .file import BACKEND
    elif name == "cloud":
        from .cloud import BACKEND
    else:
        raise ValueError(
            f"unknown ORDERS_BACKEND {name!r}; expected one of ['cloud', 'file', 'memory']"
        )
    return BACKEND


__all__ = ["Backend", "load_backend"]
