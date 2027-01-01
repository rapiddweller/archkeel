# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Bind a caller request of the page to the code index and to the snapshot of the page."""

from collections.abc import Callable
from pathlib import Path
from typing import Protocol

from ...exchange.core_json import CoreError


class ReadCallers(Protocol):
    """The element, snapshot of the page, cursor, retry flag, optional direction and limit."""

    def __call__(
        self,
        symbol: str,
        page: Path,
        cursor: str,
        retry: bool,
        direction: str = "in",
        limit: int | None = None,
    ) -> dict[str, object]:
        """Read incoming or outgoing call sites for `symbol`."""
        ...


_FIELDS = frozenset({"element", "cursor", "retry", "direction", "limit"})
_DIRECTIONS = frozenset({"in", "out"})


def callers_response(
    read: ReadCallers | None,
    confirm: Callable[[], None] | None,
    page: Path,
    arguments: dict[str, object],
) -> dict[str, object]:
    """Answer for one element ID. `page_change` says why the list is newer than the page."""
    element, cursor = str(arguments.get("element", "")), str(arguments.get("cursor", ""))
    direction = str(arguments.get("direction", "in"))
    if not element or arguments.keys() - _FIELDS:
        raise ValueError("expected an element")
    if direction not in _DIRECTIONS:
        raise ValueError("invalid direction")
    if read is None:
        if direction == "out":
            return {"index_state": "unavailable", "snapshot": page.stem, "page_change": None}
        raise ValueError("this Studio has no code index")
    limit = arguments.get("limit")
    if isinstance(limit, str) and limit.isascii() and limit.isdecimal() and len(limit) <= 3:
        limit = int(limit)
    if limit is not None and (type(limit) is not int or not 1 <= limit <= 250):
        raise ValueError("invalid limit: expected 1..250")
    retry = arguments.get("retry") == "1"
    try:
        if direction == "in" and limit is None:
            answer = read(element, page, cursor, retry)
        elif limit is None:
            answer = read(element, page, cursor, retry, direction)
        elif direction == "in":
            answer = read(element, page, cursor, retry, limit=limit)
        else:
            answer = read(element, page, cursor, retry, direction, limit)
    except CoreError as error:
        raise ValueError(str(error)) from error
    checked_page = "page_change" in answer
    change = answer.pop("page_change") if checked_page else None
    if confirm is None:
        change = None
    elif not checked_page:
        # Check the page after the index: an edit between both can only add this notice.
        try:
            confirm()
        except CoreError as error:
            change = str(error)
    return answer | {"snapshot": page.stem, "page_change": change}
