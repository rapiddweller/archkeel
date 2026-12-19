# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Serve the proposals of `archkeel init` as PROPOSED, never as declared (AD-3422, AD-3424).

The sidecar `.archkeel.draft.json` sits at the project root. The Core never reads it, and no
proposal enters a `declared_*` table: this operation reads the file and answers from it, and it
writes nothing. The reply has one authority, `schema/studio-proposals.schema.json`.

A sidecar belongs to one measurement. It is served only when the `SnapshotIdentity` that it
records equals the identity of the snapshot that answers and the identity of the tree now. A
missing sidecar is an empty answer. Any other case is a named refusal, an unknown tree too.
"""

import json
import os
import sqlite3
import stat
from dataclasses import asdict
from pathlib import Path
from typing import Literal, NotRequired, TypedDict

from ..snapshot.store import SnapshotIdentity

SIDECAR = ".archkeel.draft.json"
# The real sidecar of ArchKeel `src/engine/` (47 grants, 103 operations, 879 gaps) is
# 213,057 bytes. The limit is about ten times that, and bounds the read, parse and reply.
_LIMIT = 2 << 20
_MARKER = "archkeel-draft-1"

Refusal = Literal["unreadable", "invalid", "identity_mismatch", "tree_changed", "tree_unknown"]


class ProposedGrant(TypedDict):
    """A dependency that the facts show and nobody decided."""

    status: Literal["proposed"]
    consumer: str
    provider: str
    evidence: list[str]


class ProposedOperation(TypedDict):
    """An operation that the snapshot proves and nobody decided."""

    status: Literal["proposed"]
    provider: str
    binding: str
    consumers: list[str]


class OpenGap(TypedDict):
    """What the facts leave open for one component and cause."""

    component: str
    cause: str
    subjects: list[str]


class ProposalsReply(TypedDict):
    """The reply of the operation `proposals`."""

    snapshot: str
    status: Literal["proposed", "none", "refused"]
    authority: Literal["proposed"]
    reason: Refusal | None
    detail: str | None
    recorded: dict[str, str] | None
    grants: list[ProposedGrant]
    operations: list[ProposedOperation]
    gaps: list[OpenGap]
    needs_human_decision: NotRequired[list[str]]


class _Invalid(ValueError):
    """The sidecar is not a sidecar of this format."""


def _text(value: object, where: str) -> str:
    if not isinstance(value, str):
        raise _Invalid(f"{where} is not text")
    return value


def _texts(value: object, where: str) -> list[str]:
    if not isinstance(value, list):
        raise _Invalid(f"{where} is not a list")
    return [_text(item, where) for item in value]


def _object(value: object, where: str) -> dict[str, object]:
    if not isinstance(value, dict):
        raise _Invalid(f"{where} is not an object")
    return value


def _records(value: object, where: str) -> list[dict[str, object]]:
    if not isinstance(value, list):
        raise _Invalid(f"{where} is not a list")
    return [_object(item, where) for item in value]


def _parse(document: dict[str, object]) -> tuple[SnapshotIdentity, ProposalsReply]:
    """The typed content of a sidecar, or `_Invalid`. Each proposal is read as `proposed`."""
    if document.get("schema") != _MARKER:
        raise _Invalid(f"the schema is not {_MARKER}")
    snapshot = _object(document.get("snapshot"), "snapshot")
    recorded = SnapshotIdentity(
        revision=_text(snapshot.get("revision"), "snapshot.revision"),
        contract=_text(snapshot.get("contract"), "snapshot.contract"),
        source=_text(snapshot.get("source"), "snapshot.source"),
    )
    grants = [
        ProposedGrant(
            status="proposed",
            consumer=_text(item.get("consumer"), "grant.consumer"),
            provider=_text(item.get("provider"), "grant.provider"),
            evidence=_texts(item.get("evidence"), "grant.evidence"),
        )
        for item in _records(document.get("proposed_grants"), "proposed_grants")
    ]
    operations = [
        ProposedOperation(
            status="proposed",
            provider=_text(item.get("provider"), "operation.provider"),
            binding=_text(item.get("binding"), "operation.binding"),
            consumers=_texts(item.get("consumers"), "operation.consumers"),
        )
        for item in _records(document.get("proposed_operations"), "proposed_operations")
    ]
    gaps = [
        OpenGap(component=component, cause=cause, subjects=_texts(subjects, "gap.subjects"))
        for component, causes in _object(document.get("gaps"), "gaps").items()
        for cause, subjects in _object(causes, "gaps." + component).items()
    ]
    reply = ProposalsReply(
        snapshot="",
        status="proposed",
        authority="proposed",
        reason=None,
        detail=None,
        recorded=asdict(recorded),
        grants=grants,
        operations=operations,
        gaps=gaps,
        needs_human_decision=_texts(
            document.get("needs_human_decision", []), "needs_human_decision"
        ),
    )
    return recorded, reply


def _empty(
    stem: str,
    status: Literal["none", "refused"],
    reason: Refusal | None = None,
    detail: str | None = None,
    recorded: SnapshotIdentity | None = None,
) -> ProposalsReply:
    return ProposalsReply(
        snapshot=stem,
        status=status,
        authority="proposed",
        reason=reason,
        detail=detail,
        recorded=None if recorded is None else asdict(recorded),
        grants=[],
        operations=[],
        gaps=[],
    )


def _read(path: Path) -> str:
    """The text of the sidecar: at most `_LIMIT` bytes from a regular file that is no link.

    The checks and the read use one descriptor, so a writer cannot change the file between them.
    """
    flags = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK | os.O_NOCTTY
    descriptor = os.open(path, flags)
    with os.fdopen(descriptor, "rb") as stream:
        if not stat.S_ISREG(os.fstat(stream.fileno()).st_mode):
            raise OSError("the sidecar is not a regular file")
        data = stream.read(_LIMIT + 1)
    if len(data) > _LIMIT:
        raise OSError("the sidecar is larger than the limit")
    try:
        return data.decode("utf-8")
    except UnicodeDecodeError as error:
        raise ValueError("the sidecar is not UTF-8 text") from error


def proposals(
    db: sqlite3.Connection, root: Path, stem: str, current: SnapshotIdentity | None
) -> ProposalsReply:
    """The proposals of the project as PROPOSED, or the named reason that none is shown."""
    try:
        text = _read(root / SIDECAR)
    except FileNotFoundError:
        return _empty(stem, "none")
    except OSError as error:
        return _empty(stem, "refused", "unreadable", str(error))
    except ValueError as error:
        return _empty(stem, "refused", "invalid", str(error))
    try:
        recorded, reply = _parse(_object(json.loads(text), "sidecar"))
    except ValueError as error:
        return _empty(stem, "refused", "invalid", str(error))
    except (RecursionError, MemoryError):
        return _empty(
            stem, "refused", "invalid", "the sidecar is nested or large beyond the reader"
        )
    if db.execute(
        "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='snapshot_meta'"
    ).fetchone():
        row = db.execute(
            "SELECT built_at_head, contract_revision, decision_key, evidence_key "
            "FROM snapshot_meta WHERE complete=1"
        ).fetchone()
        served = (
            SnapshotIdentity(str(row[0] or ""), str(row[1] or row[2]), str(row[3])) if row else None
        )
    else:
        row = db.execute("SELECT revision,contract,source FROM snapshot").fetchone()
        served = SnapshotIdentity(row["revision"], row["contract"], row["source"]) if row else None
    if served != recorded:
        detail = "the sidecar was measured on another identity than this snapshot"
        return _empty(stem, "refused", "identity_mismatch", detail, recorded)
    if current is None:
        detail = (
            "the identity of the tree cannot be computed, so the sidecar cannot be shown as current"
        )
        return _empty(stem, "refused", "tree_unknown", detail, recorded)
    if current != served:
        detail = "the tree changed since this snapshot"
        return _empty(stem, "refused", "tree_changed", detail, recorded)
    reply["snapshot"] = stem
    if len(json.dumps(reply)) > _LIMIT:
        return _empty(
            stem, "refused", "invalid", "the reply would be larger than the limit", recorded
        )
    return reply
