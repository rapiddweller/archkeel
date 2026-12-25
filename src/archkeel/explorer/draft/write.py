# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Create the files of a draft through the one Contract Writer. It replaces no file."""

from __future__ import annotations

import sqlite3
from pathlib import Path

from ...exchange.core_binding import CONTRACT_FILE, SCAN_CONFIG
from ...exchange.core_contract import INITIAL_REVISION, run_edit
from ...exchange.core_json import CoreError
from ..records.locations import Row
from .plan import Draft, measured_draft

#: The Writer needs a responsibility. Only a person can state the real one.
OPEN = "TODO"


def _rollback_created(out: Path, created: list[str], preexisting_dirs: set[Path]) -> list[str]:
    """Remove files and newly created empty directories written before a failed init step."""
    root = out.resolve()
    remaining: list[str] = []
    for rel in reversed(created):
        target = (out / rel).resolve()
        if not target.is_relative_to(root):
            remaining.append(rel)
            continue
        try:
            target.unlink(missing_ok=True)
        except OSError:
            remaining.append(rel)
            continue
        parent = target.parent
        while parent != root and parent.is_relative_to(root) and parent not in preexisting_dirs:
            try:
                parent.rmdir()
            except OSError:
                break
            parent = parent.parent
    return list(reversed(remaining))


def write_draft(out: Path, binary: Path, plan: Draft) -> tuple[list[str], str]:
    """Create the optional `archkeel.toml` and the contract; return the files and the revision.

    Preflights all target paths (config, root node, and every child node) before writing anything,
    and rolls back created files if a mid-sequence writer edit fails.
    The writer writes draft intent and authorizes nothing: the review of the revision does.
    """
    nodes = [f"{directory}/{CONTRACT_FILE}" for directory, _ in plan.components]
    targets = [*([SCAN_CONFIG] if plan.config else []), CONTRACT_FILE, *nodes]
    taken = sorted(name for name in targets if (out / name).exists() or (out / name).is_symlink())
    if taken:
        raise FileExistsError(f"{out} holds {', '.join(taken)} already; a draft replaces none")
    root = out.resolve()
    preexisting_dirs: set[Path] = {root}
    for rel in targets:
        parent = (out / rel).parent.resolve()
        while parent != root and parent.is_relative_to(root):
            if parent.exists():
                preexisting_dirs.add(parent)
            parent = parent.parent
    files: list[str] = []
    edits: list[dict[str, object]] = [
        {"op": "init_contract", "id": plan.root_id, "responsibilities": [OPEN]},
    ]
    edits += [
        {
            "op": "add_component",
            "directory": directory,
            "id": identifier,
            "responsibilities": [OPEN],
        }
        for directory, identifier in plan.components
    ]
    try:
        out.mkdir(parents=True, exist_ok=True)
        if plan.config:
            with (out / SCAN_CONFIG).open("x", encoding="utf-8") as handle:
                files.append(SCAN_CONFIG)
                handle.write(plan.config)
        revision = INITIAL_REVISION
        for edit in edits:
            result = run_edit(out, binary, revision, edit)
            for written in result.files:
                if written not in files:
                    files.append(written)
            if not result.applied or result.revision is None:
                pending, files = files, []
                leftover = _rollback_created(out, pending, preexisting_dirs)
                hint = (
                    "; could not remove partial files: " + ", ".join(leftover)
                    if leftover
                    else "; rolled back partial files"
                )
                raise CoreError(f"the writer refused {edit['op']}: {result.message}{hint}")
            revision = result.revision
    except BaseException:
        if files:
            _rollback_created(out, files, preexisting_dirs)
        raise
    return files, revision


def draft_contract(root: Path, binary: Path, snapshot: Path, confirmed: str) -> Row:
    """Answer MCP and Studio: show the plan, or write the plan that the user confirmed.

    `confirmed` is the snapshot of the plan that the user saw. Another snapshot can give another
    plan, so it writes nothing.
    """
    try:
        if (root / CONTRACT_FILE).exists() or (root / CONTRACT_FILE).is_symlink():
            raise FileExistsError(f"{CONTRACT_FILE} exists already; a draft replaces none")
        plan = measured_draft(snapshot, root)
        answer = plan.as_json() | {"snapshot": snapshot.stem, "authorized": False}
        if not confirmed:
            return answer | {"outcome": "planned"}
        if confirmed != snapshot.stem:
            raise ValueError("the project was scanned again; read the new plan first")
        files, revision = write_draft(root, binary, plan)
        return answer | {"outcome": "written", "files": files, "revision": revision}
    except (CoreError, OSError, ValueError, sqlite3.Error) as error:
        return {"outcome": "refused", "message": str(error), "authorized": False}
