# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Bind contract operations to the active session and its edit policy."""

from __future__ import annotations

from collections.abc import Callable, Iterator
from pathlib import Path
from typing import Annotated

from ...exchange.core_contract import (
    AUTHORIZATION,
    INITIAL_REVISION,
    OUTCOME_TABLE,
    could_not_run,
    run_edit,
)
from ...exchange.core_edit_schema import EditInput, contract_edit_schema
from ...exchange.core_help import contract_operations
from ...exchange.core_json import CoreError
from ..records.locations import Row
from .session import (
    _contract_read_call,
    _contract_revision_call,
    _freshness_reason,
    _Mode,
)


def contract_handlers(
    root: Path,
    *,
    mode: _Mode,
    on_applied: Callable[[str, str, Row], None] | None = None,
) -> Iterator[Callable[..., Row]]:
    """Expose edits only for sessions that can write the live contract."""

    def contract_revision() -> Row:
        """Read the revision of the marker-6 contract that the next edit must carry."""
        return _contract_revision_call(root)

    def contract_read(component: str = "", include_documents: bool = True) -> Row:
        """Read the marker-6 contract tree and its current revision through the Core reader."""
        return _contract_read_call(root, component, include_documents)

    yield contract_revision
    yield contract_read
    if mode == _Mode.PINNED_SNAPSHOT:
        return
    hint = _freshness_reason(mode)[1]

    def contract_edit(expected_revision: str, edit: Annotated[Row, EditInput]) -> Row:
        """Send one typed edit to the one Contract Writer; the answer is always returned.

        An edit by an agent always returns authorized=false. A refusal names the cause
        (stale, invalid, unsafe, store or exists).
        Call contract_edit_schema(op) for nested fields.
        The active snapshot is not refreshed by an edit.
        """
        from ...exchange.core_binary import locate_core

        try:
            binary = locate_core()
        except (CoreError, OSError) as error:
            result = could_not_run(str(error))
        else:
            result = run_edit(root, binary, expected_revision, dict(edit))
        answer = result.as_json() | {"pinned_snapshot_refreshed": False}
        if result.applied:
            answer["hint"] = hint
            if on_applied and result.revision is not None:
                on_applied(expected_revision, result.revision, edit)
        return answer

    contract_edit.__doc__ = (
        (contract_edit.__doc__ or "")
        + f"\n{hint}\n({AUTHORIZATION}.) {OUTCOME_TABLE}.\n\n"
        + contract_operations(INITIAL_REVISION)
    )
    yield contract_edit_schema
    yield contract_edit
