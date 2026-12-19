# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Bind a relationship review to its snapshot and matching contract documents."""

from __future__ import annotations

import sqlite3
from collections.abc import Mapping
from pathlib import Path
from typing import NamedTuple

from ..records.locations import Row
from ..records.rows import ArtifactKind, declared_docs, has_table
from ..snapshot.store import SnapshotIdentity
from ..verification.finding import is_sha256_text
from ..verification.verdict import Freshness, snapshot_freshness

_MISSING: dict[str, str] = {
    ArtifactKind.TARGET: (
        "Target snapshot holds declared contract intent without a source scan or verification "
        "verdict; no observed accesses or rule verdicts exist."
    ),
    ArtifactKind.DISCOVERY: (
        "Discovery snapshot holds observed source facts without a contract verdict; "
        "rule verdicts and contract compliance are unavailable."
    ),
}
_INTEGRITY_NOTE = (
    "Snapshot completed schema and identity checks on open; "
    "stored SQLite contents are not cryptographically signed."
)


def _live_contract(root: Path) -> tuple[str | None, dict[str, Row]]:
    try:
        from ...exchange.core_binary import locate_core
        from ...exchange.core_contract import read_tree
        from ...exchange.core_json import CoreError

        tree = read_tree(root, locate_core())
    except (CoreError, OSError, ValueError):
        return None, {}
    rev = tree.get("architecture_revision")
    if tree.get("issues") != [] or not is_sha256_text(rev):
        return None, {}
    raw_docs = tree.get("documents")
    if not isinstance(raw_docs, dict) or not raw_docs:
        return None, {}
    docs: dict[str, Row] = {}
    for doc in raw_docs.values():
        if not isinstance(doc, dict) or not isinstance(cid := doc.get("id"), str) or not cid:
            return None, {}
        if cid in docs:
            return None, {}
        docs[cid] = doc
    assert isinstance(rev, str)
    return rev, docs


class ReviewRevision(NamedTuple):
    """Immutable fields from one stored frame. Freshness belongs to the request."""

    contract: str | None
    head: str | None
    mode: str | None

    @classmethod
    def read(cls, db: sqlite3.Connection) -> ReviewRevision:
        """Keep missing fields unknown without loading the findings."""
        if has_table(db, "snapshot_meta"):
            meta = db.execute(
                "SELECT contract_revision, built_at_head FROM snapshot_meta WHERE complete=1"
            ).fetchone()
            mode_row = (
                db.execute("SELECT mode FROM verification_summary LIMIT 1").fetchone()
                if has_table(db, "verification_summary")
                else None
            )
            return cls(
                meta[0] if meta and isinstance(meta[0], str) else None,
                meta[1] if meta and isinstance(meta[1], str) else None,
                mode_row[0] if mode_row and isinstance(mode_row[0], str) else None,
            )
        if has_table(db, "frame") and (
            row := db.execute(
                "SELECT json_extract(document,'$.verification.revision.contract_revision'),"
                "json_extract(document,'$.verification.revision.git_head'),"
                "json_extract(document,'$.verification.mode') FROM frame"
            ).fetchone()
        ):
            return cls(*(v if isinstance(v, str) else None for v in row))
        return cls(None, None, None)


def review_identity(
    db: sqlite3.Connection,
    root: Path,
    snap: str,
    kind: str,
    current: SnapshotIdentity | None,
    digests: Mapping[str, str] | None,
    *,
    selected: bool,
    revision: ReviewRevision | None = None,
) -> tuple[Row, dict[str, Row]]:
    """Use only the contract saved in the snapshot or its exact verified revision."""
    freshness = snapshot_freshness(db, root, current, digests)
    snap_row = (
        db.execute(
            "SELECT built_at_head, contract_revision, evidence_key "
            "FROM snapshot_meta WHERE complete=1"
        ).fetchone()
        if has_table(db, "snapshot_meta")
        else db.execute("SELECT revision,contract,source FROM snapshot WHERE complete=1").fetchone()
    )
    frame_rev, frame_head, frame_mode = revision or ReviewRevision.read(db)
    verified = kind == ArtifactKind.VERIFICATION
    evaluated_rev = frame_rev if verified else None
    live_rev: str | None = None
    live_docs: dict[str, Row] | None = None
    if verified and freshness["freshness"] == Freshness.FRESH:
        live_rev = evaluated_rev
    elif kind == ArtifactKind.TARGET or (verified and freshness["freshness"] == Freshness.STALE):
        # Checking only previously stored paths misses newly created child documents.
        live_rev, live_docs = _live_contract(root)
    raw_src = snap_row[2] if snap_row else None
    identity: Row = {
        "snapshot": snap,
        "snapshot_id": snap,
        "verification_mode": kind if not verified else (frame_mode or ArtifactKind.VERIFICATION),
        "verification_evidence_present": verified,
        "missing_verification_evidence": _MISSING.get(kind),
        "live_contract_revision": live_rev,
        "evaluated_contract_revision": evaluated_rev,
        "source_commit": None
        if kind == ArtifactKind.TARGET
        else (frame_head or (snap_row[0] if snap_row else None)),
        "source_digest": raw_src
        if kind != ArtifactKind.TARGET and is_sha256_text(raw_src)
        else None,
        "input_freshness": freshness["freshness"],
        "stored_integrity": "not_verified",
        "stored_integrity_reason": _INTEGRITY_NOTE,
    }
    docs = declared_docs(db)
    if not docs and verified and (eval_rev := identity.get("evaluated_contract_revision")):
        if live_docs is not None and identity.get("live_contract_revision") == eval_rev:
            docs = live_docs
        elif (
            selected
            or db.execute("SELECT 1 FROM relation WHERE kind='requires' LIMIT 1").fetchone()
        ) and (
            identity.get("live_contract_revision") == eval_rev
            or (
                freshness["freshness"] == Freshness.UNKNOWN
                and ((root / "archkeel.toml").is_file() or (root / ".archkeel.json").is_file())
            )
        ):
            live_rev, fetched = _live_contract(root)
            if live_rev == eval_rev:
                docs = fetched
    return identity | freshness, docs
