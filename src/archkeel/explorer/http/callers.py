# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Bind a caller request of the page to the code index and to the snapshot of the page."""

from collections.abc import Callable
from pathlib import Path

from ...exchange.core_json import CoreError

#: The element, the snapshot of the page, the cursor and the retry of a failed build.
ReadCallers = Callable[[str, Path, str, bool], dict[str, object]]

_FIELDS = frozenset({"element", "cursor", "retry"})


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
    try:
        answer = read(element, page, cursor, arguments.get("retry") == "1")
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
