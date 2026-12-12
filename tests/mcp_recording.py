# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Observe registration and the lifetime of a stdio run without the optional MCP package."""

import sys
from collections.abc import Callable
from types import SimpleNamespace
from typing import Any

import pytest


def record_server(
    patch: pytest.MonkeyPatch,
    *,
    during_run: Callable[[], None] | None = None,
    seen: dict[str, object] | None = None,
) -> dict[str, Callable[..., Any]]:
    tools: dict[str, Callable[..., Any]] = {}

    class Middleware:
        pass

    class Server:
        def __init__(self, name: str, *, version: str) -> None:
            if seen is not None:
                seen.update(name=name, version=version)
            self.middleware: list[Middleware] = []

        def tool(self, operation: Callable[..., Any]) -> None:
            assert operation.__name__ not in tools
            tools[operation.__name__] = operation

        def add_middleware(self, middleware: Middleware) -> None:
            self.middleware.append(middleware)

        def run(self, transport: str, *, show_banner: bool) -> None:
            assert transport == "stdio" and not show_banner
            assert any(callable(getattr(m, "on_message", None)) for m in self.middleware)
            if seen is not None:
                seen["transport"] = transport
            if during_run is not None:
                during_run()

    patch.setitem(sys.modules, "fastmcp", SimpleNamespace(FastMCP=Server))
    patch.setitem(
        sys.modules,
        "fastmcp.server.middleware",
        SimpleNamespace(CallNext=Callable, Middleware=Middleware, MiddlewareContext=object),
    )
    return tools
