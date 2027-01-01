# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Bind a caller request of the page to the code index and to the snapshot of the page."""

from collections.abc import Callable
from pathlib import Path

from ...exchange.core_json import CoreError

#: The element, the snapshot of the page, the cursor, retry and optional page size.
ReadCallers = Callable[[str, Path, str, bool, int | None], dict[str, object]]

_FIELDS = frozenset({"element", "cursor", "retry", "limit"})


def callers_response(
    read: ReadCallers | None,
    confirm: Callable[[], None] | None,
    page: Path,
    arguments: dict[str, object],
) -> dict[str, object]:
    """Answer for one element ID. `page_change` says why the list is newer than the page."""
    element, cursor = str(arguments.get("element", "")), str(arguments.get("cursor", ""))
    if not element or arguments.keys() - _FIELDS:
        raise ValueError("expected an element")
    if read is None:
        raise ValueError("this Studio has no code index")
    limit = arguments.get("limit")
    if isinstance(limit, str) and limit.isascii() and limit.isdecimal() and len(limit) <= 3:
        limit = int(limit)
    if limit is not None and (type(limit) is not int or not 1 <= limit <= 250):
        raise ValueError("invalid limit: expected 1..250")
    try:
        answer = read(element, page, cursor, arguments.get("retry") == "1", limit)
    except CoreError as error:
        raise ValueError(str(error)) from error
    change = None
    # Check the page after the index: an edit between both can only add this notice.
    if confirm is not None:
        try:
            confirm()
        except CoreError as error:
            change = str(error)
    return answer | {"snapshot": page.stem, "page_change": change}
