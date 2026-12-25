# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Create the files of a draft through the one Contract Writer. It replaces no file."""

from __future__ import annotations

import sqlite3
from pathlib import Path

from ...exchange.core_binding import CONTRACT_FILE, SCAN_CONFIG
from ...exchange.core_contract import INITIAL_REVISION, Cause, run_edit
from ...exchange.core_json import CoreError
from ..publish.current_store import check_store_identity
from ..records.locations import Row
from ..snapshot.store import open_snapshot, read_snapshot_context
from .plan import Draft, measured_draft

#: The Writer needs a responsibility. Only a person can state the real one.
OPEN = "TODO"


def _rollback_created(
    out: Path, created: dict[str, bytes | None], preexisting_dirs: set[Path]
) -> list[str]:
    """Remove the files that still hold what the draft wrote. Return the files that it kept.

    Another program can change a file while the draft runs. That work is not ours to delete.
    """
    root = out.resolve()
    kept: list[str] = []
    for rel, wrote in reversed(created.items()):
        target = (out / rel).resolve()
        if not target.is_relative_to(root):
            kept.append(rel)
            continue
        try:
            if target.read_bytes() != wrote:
                kept.append(rel)
                continue
            target.unlink()
        except FileNotFoundError:
            pass
        except OSError:
            kept.append(rel)
            continue
        parent = target.parent
        while parent != root and parent.is_relative_to(root) and parent not in preexisting_dirs:
            try:
                parent.rmdir()
            except OSError:
                break
            parent = parent.parent
    return sorted(kept)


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
    created: dict[str, bytes | None] = {}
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
            with (out / SCAN_CONFIG).open("xb") as handle:
                created[SCAN_CONFIG] = plan.config.encode()
                handle.write(plan.config.encode())
        revision = INITIAL_REVISION
        for edit in edits:
            result = run_edit(out, binary, revision, edit)
            if not result.applied or result.revision is None:
                # The content of these files is not known, so the rollback keeps them.
                created |= dict.fromkeys(result.files)
                raise CoreError(f"the writer refused {edit['op']}: {result.message}")
            created |= {name: (out / name).read_bytes() for name in result.files}
            revision = result.revision
    except (CoreError, OSError) as error:
        kept = _rollback_created(out, created, preexisting_dirs)
        end = (
            f"kept {', '.join(kept)}: not the content that the draft wrote; check before you retry"
            if kept
            else "rolled back partial files"
        )
        raise CoreError(f"{error}; {end}") from error
    except BaseException:
        _rollback_created(out, created, preexisting_dirs)
        raise
    return list(created), revision


def draft_contract(root: Path, binary: Path, snapshot: Path, confirmed: str) -> Row:
    """Answer MCP and Studio: show the plan, or write the plan that the user confirmed.

    `confirmed` is the snapshot of the plan that the user saw. Another snapshot can give another
    plan, so it writes nothing.
    """
    refused: Row = {"outcome": "refused", "cause": None, "authorized": False}
    if (root / CONTRACT_FILE).exists() or (root / CONTRACT_FILE).is_symlink():
        message = f"{CONTRACT_FILE} exists already; a draft replaces none"
        return refused | {"cause": Cause.EXISTS, "message": message}
    try:
        if confirmed and (change := _changed(snapshot, root, binary, confirmed)):
            return refused | {"cause": Cause.STALE, "message": change}
        plan = measured_draft(snapshot, root)
        answer = plan.as_json() | {"snapshot": snapshot.stem, "authorized": False}
        if not confirmed:
            return answer | {"outcome": "planned"}
        files, revision = write_draft(root, binary, plan)
        return answer | {"outcome": "written", "files": files, "revision": revision}
    except (CoreError, OSError, ValueError, sqlite3.Error) as error:
        return refused | {"message": str(error)}


def _changed(snapshot: Path, root: Path, binary: Path, confirmed: str) -> str | None:
    """Why the confirmed plan is no longer the plan of the project, or `None` when it still is."""
    if confirmed != snapshot.stem:
        return "the project was scanned again; read the new plan first"
    with open_snapshot(snapshot) as db:
        context = read_snapshot_context(db)
    current = check_store_identity(snapshot, root, binary)
    if context is None or current is None or current.identity() != context.identity:
        return "the project changed after the plan; scan again and read the new plan"
    return None
