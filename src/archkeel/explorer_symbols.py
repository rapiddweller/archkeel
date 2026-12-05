# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Group collector definitions by the owner identified in the same scan."""

from collections.abc import Iterator

_Row = dict[str, object]


def _symbol_rows(records: list[_Row]) -> Iterator[_Row]:
    """Preserve definition IDs so calls, source evidence and class members agree."""
    for row in records:
        yield _entry(row)


def _entry(row: _Row) -> _Row:
    kind = row.get("kind")
    body = dict(row, fact_id=row["id"])
    name = row.get("qualified_name")
    if isinstance(name, str):
        body["display_name"] = name.rsplit(".", 1)[-1]
    parent = row.get("lexical_parent_id")
    return dict(
        row,
        kind=kind,
        parent=parent if parent else row.get("module"),
        parent_domain="definition" if parent else "module",
        body=body,
    )
