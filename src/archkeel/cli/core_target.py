# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Publish the Core's declared contract result without collecting source."""

import json
import sqlite3
from dataclasses import dataclass
from enum import StrEnum
from pathlib import Path
from typing import TypedDict

from archkeel.explorer_queries import ContractRevision, Row, populate
from archkeel.explorer_store import SnapshotIdentity, publish_snapshot

from .core_binary import confirm
from .core_json import CoreError, as_object, as_text, as_text_list, as_texts
from .core_schema import check_contract
from .native_scan import SCAN_PROTOCOL, exchange


class IssueKind(StrEnum):
    """The contract issue kinds defined by the Core."""

    MISSING_ROOT = "missing_root"
    INVALID_NODE = "invalid_node"
    UNSAFE_PATH = "unsafe_path"
    UNREADABLE = "unreadable"
    TOO_MANY_FILES = "too_many_files"
    TOO_DEEP = "too_deep"
    DUPLICATE_ID = "duplicate_id"
    UNKNOWN_REFERENCE = "unknown_reference"


class Issue(TypedDict):
    """A contract issue reported by the Core."""

    kind: IssueKind
    path: str
    component_id: str | None
    message: str


class ScanSummary(TypedDict):
    """The measurement boundary declared by a component."""

    language: str
    roots: tuple[str, ...]
    namespace: str


class Component(TypedDict):
    """One component declared by the Core."""

    id: str
    path: str
    parent: str | None
    name: str
    responsibilities: tuple[str, ...]
    forbidden_responsibilities: tuple[str, ...]
    layer: str | None
    planned: bool
    public: tuple[str, ...]
    scan: ScanSummary | None


class Require(TypedDict):
    """One declared dependency."""

    source: str
    target: str
    rationale: str
    through: tuple[str, ...]


class LayerOrder(TypedDict):
    """One declared layer order."""

    rule: str
    layers: tuple[str, ...]


class TargetRefused(CoreError):
    """The Core refused the contract tree, without a verification verdict."""

    def __init__(self, issues: tuple[Issue, ...]) -> None:
        super().__init__("the Core refused the contract tree")
        self.issues = issues


@dataclass(frozen=True)
class ContractResult:
    """The completed Core result, ready for publication."""

    revision: ContractRevision
    components: tuple[Component, ...]
    requires: tuple[Require, ...]
    layers: tuple[LayerOrder, ...]
    git_head: str | None
    dirty: bool | None


def _rows(value: object, field: str) -> tuple[Row, ...]:
    if not isinstance(value, list):
        raise CoreError(f"the contract result field {field} is not a list")
    return tuple(as_object(row, field) for row in value)


def _optional_text(value: object, field: str) -> str | None:
    return None if value is None else as_text(value, field)


def _component(row: Row) -> Component:
    planned = row["planned"]
    if not isinstance(planned, bool):
        raise CoreError("the component planned field is not a boolean")
    scan: ScanSummary | None = None
    if row.get("scan") is not None:
        fields = as_object(row["scan"], "component.scan")
        scan = {
            "language": as_text(fields["language"], "scan.language"),
            "namespace": as_text(fields["namespace"], "scan.namespace"),
            "roots": as_text_list(fields["roots"], "scan.roots"),
        }
    return {
        "id": as_text(row["id"], "component.id"),
        "path": as_text(row["path"], "component.path"),
        "parent": _optional_text(row.get("parent"), "component.parent"),
        "name": as_text(row["name"], "component.name"),
        "responsibilities": as_text_list(row["responsibilities"], "component.responsibilities"),
        "forbidden_responsibilities": as_text_list(
            row["forbidden_responsibilities"], "component.forbidden_responsibilities"
        ),
        "layer": _optional_text(row.get("layer"), "component.layer"),
        "planned": planned,
        "public": as_text_list(row["public"], "component.public"),
        "scan": scan,
    }


def read_contract(root: Path, binary: Path) -> ContractResult:
    """Request the contract tree from the installed Core, without a collector."""
    request = {
        "protocol": SCAN_PROTOCOL,
        "mode": "contract",
        "root": str(root),
        "config": "archkeel.toml",
        "discover_root": False,
    }
    confirm(binary)
    raw, status = exchange(str(binary), "scan", json.dumps(request).encode())
    if status != 0:
        raise CoreError(f"the Core contract operation failed with exit {status}")
    try:
        value: object = json.loads(raw)
        check_contract(value)
        document = as_object(value, "contract")
        issues: tuple[Issue, ...] = tuple(
            {
                "kind": IssueKind(as_text(row["kind"], "issue.kind")),
                "path": as_text(row["path"], "issue.path"),
                "component_id": _optional_text(row.get("component_id"), "issue.component_id"),
                "message": as_text(row["message"], "issue.message"),
            }
            for row in _rows(document["issues"], "issues")
        )
        outcome = as_text(document["outcome"], "outcome")
        if outcome == "refused":
            if not issues:
                raise CoreError("the Core refused the contract without an issue")
            raise TargetRefused(issues)
        if outcome != "completed" or issues:
            raise CoreError("the Core gave an inconsistent contract outcome")
        revision = as_object(document["revision"], "revision")
        files = as_texts(revision["files"], "revision.files")
        digest = as_text(revision["digest"], "revision.digest")
        components = tuple(_component(row) for row in _rows(document["components"], "components"))
        requires: tuple[Require, ...] = tuple(
            {
                "source": as_text(row["source"], "requires.source"),
                "target": as_text(row["target"], "requires.target"),
                "rationale": as_text(row["rationale"], "requires.rationale"),
                "through": as_text_list(row["through"], "requires.through"),
            }
            for row in _rows(document["requires"], "requires")
        )
        layers: tuple[LayerOrder, ...] = tuple(
            {
                "rule": as_text(row["rule"], "layer.rule"),
                "layers": as_text_list(row["layers"], "layer.layers"),
            }
            for row in _rows(document["layers"], "layers")
        )
        git_head = _optional_text(document.get("git_head"), "git_head")
        dirty = document.get("dirty")
        if dirty is not None and not isinstance(dirty, bool):
            raise CoreError("the Core contract dirty field is not a boolean")
        return ContractResult(
            ContractRevision(digest, files), components, requires, layers, git_head, dirty
        )
    except (KeyError, ValueError, UnicodeDecodeError) as error:
        raise CoreError("the Core gave an invalid contract result") from error


def publish_target(
    path: Path, root: Path, identity: SnapshotIdentity, contract: ContractResult
) -> None:
    """Project the declared rows through the existing shared topology projection."""
    topology: Row = {
        "version": 1,
        "components": [dict(row, parent=row.get("parent")) for row in contract.components],
        "modules": [],
        "edges": [],
        "requires": [dict(row, origin="declared") for row in contract.requires],
    }

    def build(connection: sqlite3.Connection) -> None:
        populate(
            connection,
            topology,
            root,
            contract_revision=contract.revision,
            target_layers=tuple(dict(layer) for layer in contract.layers),
        )

    publish_snapshot(path, identity, build, "not collected")
