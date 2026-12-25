# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Bind contract operations to the active session and its edit policy."""

from __future__ import annotations

from collections.abc import Callable, Iterator
from pathlib import Path
from typing import Annotated

from ...delivery.words import contract_operations
from ...exchange.core_contract import (
    AUTHORIZATION,
    INITIAL_REVISION,
    OUTCOME_TABLE,
    could_not_run,
    run_edit,
)
from ...exchange.core_edit_schema import EditInput, contract_edit_schema
from ...exchange.core_json import CoreError
from ..draft.write import draft_contract
from ..records.locations import Row
from .session import (
    _contract_read_call,
    _contract_revision_call,
    _freshness_reason,
    _Mode,
    _Session,
)


def contract_handlers(
    root: Path,
    *,
    mode: _Mode,
    active: _Session | None = None,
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
    if active is None:
        return
    session = active

    def contract_draft(confirm_snapshot: str = "") -> Row:
        """Draft a first contract with the measured folders as components.

        Call it without arguments to read the plan: nothing is written. Show the plan to the user.
        When the user agrees, pass the `snapshot` of that plan as confirm_snapshot to write it.
        It writes no grant and authorizes nothing. It replaces no file.
        Then call rescan to get the verdict.
        """
        from ...exchange.core_binary import locate_core

        try:
            binary = locate_core()
        except (CoreError, OSError) as error:
            return could_not_run(str(error)).as_json()
        answer = draft_contract(root, binary, session.current().path, confirm_snapshot)
        if on_applied and answer["outcome"] == "written":
            draft: Row = {"op": "init_contract", "id": answer["root_id"]}
            on_applied(INITIAL_REVISION, str(answer["revision"]), draft)
        return answer

    yield contract_draft
