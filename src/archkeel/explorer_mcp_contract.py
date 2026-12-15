# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Register contract reads and edits for the active MCP session."""

from __future__ import annotations

from collections.abc import Callable
from pathlib import Path
from typing import TYPE_CHECKING, Annotated

from .cli.core_edit_schema import EditInput, contract_edit_schema
from .cli.core_help import contract_operations
from .explorer_mcp_session import (
    _contract_edit_call,
    _contract_read_call,
    _contract_revision_call,
    _freshness_reason,
    _Mode,
)
from .explorer_queries import Row

if TYPE_CHECKING:
    from fastmcp import FastMCP


def _contract_tools(
    server: FastMCP,
    root: Path,
    *,
    mode: _Mode,
    on_applied: Callable[[str, str, Row], None] | None = None,
) -> None:
    from .cli.core_contract import APPLIED, AUTHORIZATION, INITIAL_REVISION, OUTCOME_TABLE

    def contract_revision() -> Row:
        """Read the revision of the marker-6 contract that the next edit must carry."""
        return _contract_revision_call(root)

    def contract_read(component: str = "", include_documents: bool = True) -> Row:
        """Read the marker-6 contract tree and its current revision through the Core reader."""
        return _contract_read_call(root, component, include_documents)

    server.tool(contract_revision)
    server.tool(contract_read)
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
        answer = _contract_edit_call(root, expected_revision, edit, hint=hint)
        after = answer.get("revision")
        if on_applied and answer["outcome"] == APPLIED.value and isinstance(after, str):
            on_applied(expected_revision, after, edit)
        return answer

    contract_edit.__doc__ = (
        (contract_edit.__doc__ or "")
        + f"\n{hint}\n({AUTHORIZATION}.) {OUTCOME_TABLE}.\n\n"
        + contract_operations(INITIAL_REVISION)
    )
    server.tool(contract_edit_schema)
    server.tool(contract_edit)
