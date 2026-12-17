# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""The MCP tool that lists what the producers could not state (AD-4421)."""

from collections.abc import Callable

from ..records.locations import Row


def limitations_tool(
    register: Callable[[Callable[..., Row]], object], page: Callable[..., Row]
) -> None:
    """Register the reading `limitations` with the tool decorator of the server."""

    def limitations(cause: str = "", cursor: str = "", limit: int = 25, snapshot: str = "") -> Row:
        """List what the producers could not state: cause, reason and place (limit 1..100,
        default 25). It is evidence of reach, never a verdict. Read truncated and total
        before you read an empty list as none; absence_proven says it. Pass the snapshot of
        the first page with a cursor: a cursor of another snapshot is refused."""
        return page(
            "limitations", cause=cause, cursor=cursor, limit=limit, expected=snapshot or None
        )

    register(limitations)
