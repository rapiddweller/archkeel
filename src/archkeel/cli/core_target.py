# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Publish the Core's declared contract result without collecting source."""

import json
import re
import sqlite3
from dataclasses import dataclass
from enum import StrEnum
from pathlib import Path
from typing import NotRequired, TypedDict

from archkeel.explorer.snapshot.store import SnapshotIdentity, publish_snapshot
from archkeel.explorer_queries import ContractRevision, Row, populate

from .core_binary import confirm
from .core_json import (
    CoreError,
    as_count,
    as_object,
    as_text,
    as_text_list,
    as_texts,
    unique_fields,
)
from .core_schema import check_contract
from .native_scan import SCAN_PROTOCOL, exchange

_CONTRACT_RESPONSE_BYTES = 64 << 20
_CONTRACT_TEXT_CHARS = _CONTRACT_RESPONSE_BYTES
_DIGEST = re.compile(r"[0-9a-f]{64}")


def _bounded_text(value: object) -> None:
    if isinstance(value, str):
        if len(value) > _CONTRACT_TEXT_CHARS:
            raise CoreError("the Core contract result contains text over the limit")
    elif isinstance(value, list):
        for item in value:
            _bounded_text(item)
    elif isinstance(value, dict):
        for key, item in value.items():
            _bounded_text(key)
            _bounded_text(item)


def _digest(value: object, field: str) -> str:
    text = as_text(value, field)
    if _DIGEST.fullmatch(text) is None:
        raise CoreError(f"the Core contract result has an invalid {field}")
    return text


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
    tsconfig: str | None


class Component(TypedDict):
    """One component declared by the Core."""

    id: str
    path: str
    parent: str | None
    name: str
    responsibilities: tuple[str, ...]
    forbidden_responsibilities: tuple[str, ...]
    layer: str | None
    is_planned: bool
    planned: tuple[str, ...] | None
    decided_by: str | None
    public: tuple[str, ...]
    scan: ScanSummary | None


class Require(TypedDict):
    """One declared dependency."""

    source: str
    target: str
    rationale: str
    through: tuple[str, ...]
    decided_by: str | None
    granted_operations: NotRequired[tuple[str, ...]]
    type_bindings: NotRequired[tuple[str, ...]]


class LayerOrder(TypedDict):
    """One declared layer order."""

    rule: str
    layers: tuple[str, ...]


class RuleSummary(TypedDict):
    """A declared rule header, not a rule result."""

    id: str
    kind: str
    rationale: str
    decided_by: str
    components: NotRequired[tuple[str, ...] | None]


class PremiseSummary(TypedDict):
    """A declared premise name."""

    id: str
    name: str


class DeclarationSummary(TypedDict):
    """Counts and names declared in the contract."""

    premises: tuple[PremiseSummary, ...]
    window_patterns: int


class TargetRefused(CoreError):
    """The Core refused the contract tree, without a verification verdict."""

    def __init__(self, issues: tuple[Issue, ...]) -> None:
        Exception.__init__(self, "the Core refused the contract tree", issues)

    @property
    def issues(self) -> tuple[Issue, ...]:
        """The issues reported by the Core when refusing the contract tree."""
        value = self.args[1] if len(self.args) > 1 else ()
        return value if isinstance(value, tuple) else ()


@dataclass(frozen=True)
class ContractResult:
    """The completed Core result, ready for publication."""

    contract_schema: str | None
    contract: Row | None
    revision: ContractRevision
    components: tuple[Component, ...]
    requires: tuple[Require, ...]
    layers: tuple[LayerOrder, ...]
    git_head: str | None
    dirty: bool | None
    rules: tuple[RuleSummary, ...]
    declarations: DeclarationSummary | None
    documents: Row | None = None
    holds: tuple[Row, ...] = ()


def _rows(value: object, field: str) -> tuple[Row, ...]:
    if not isinstance(value, list):
        raise CoreError(f"the contract result field {field} is not a list")
    return tuple(as_object(row, field) for row in value)


def _optional_text(value: object, field: str) -> str | None:
    return None if value is None else as_text(value, field)


def _component(row: Row, documents: Row | None = None) -> Component:
    is_planned = row["is_planned"]
    if not isinstance(is_planned, bool):
        raise CoreError("the component is_planned field is not a boolean")
    scan: ScanSummary | None = None
    if row.get("scan") is not None:
        fields = as_object(row["scan"], "component.scan")
        scan = {
            "language": as_text(fields["language"], "scan.language"),
            "namespace": as_text(fields["namespace"], "scan.namespace"),
            "roots": as_text_list(fields["roots"], "scan.roots"),
            "tsconfig": _optional_text(fields.get("tsconfig"), "scan.tsconfig"),
        }
    comp: Component = {
        "id": as_text(row["id"], "component.id"),
        "path": as_text(row["path"], "component.path"),
        "parent": _optional_text(row.get("parent"), "component.parent"),
        "name": as_text(row["name"], "component.name"),
        "responsibilities": as_text_list(row["responsibilities"], "component.responsibilities"),
        "forbidden_responsibilities": as_text_list(
            row["forbidden_responsibilities"], "component.forbidden_responsibilities"
        ),
        "layer": _optional_text(row.get("layer"), "component.layer"),
        "is_planned": is_planned,
        "planned": (
            as_text_list(row["planned"], "component.planned")
            if row.get("planned") is not None
            else None
        ),
        "decided_by": _optional_text(row.get("decided_by"), "component.decided_by"),
        "public": as_text_list(row["public"], "component.public"),
        "scan": scan,
    }
    if comp["path"] == "":
        comp["name"] = _contract_system_name(comp, documents)
    return comp


def _require(row: Row) -> Require:
    item: Require = {
        "source": as_text(row["source"], "requires.source"),
        "target": as_text(row["target"], "requires.target"),
        "rationale": as_text(row["rationale"], "requires.rationale"),
        "through": as_text_list(row["through"], "requires.through"),
        "decided_by": _optional_text(row.get("decided_by"), "requires.decided_by"),
    }
    if row.get("granted_operations") is not None:
        item["granted_operations"] = as_text_list(
            row["granted_operations"], "requires.granted_operations"
        )
    if row.get("type_bindings") is not None:
        item["type_bindings"] = as_text_list(row["type_bindings"], "requires.type_bindings")
    return item


def _contract_system_name(component: Component, documents: Row | None) -> str:
    """Use the root contract's declared name or id instead of the checkout folder name."""
    if documents is not None and isinstance(root_doc := documents.get(".archkeel.json"), dict):
        declared = root_doc.get("name")
        if isinstance(declared, str) and declared.strip():
            return declared.strip()
        root_id = root_doc.get("id")
        if isinstance(root_id, str) and root_id.strip():
            return root_id.strip()
    return component["id"] or component["name"]


def _rule(row: Row) -> RuleSummary:
    result: RuleSummary = {
        "id": as_text(row["id"], "rule.id"),
        "kind": as_text(row["kind"], "rule.kind"),
        "rationale": as_text(row["rationale"], "rule.rationale"),
        "decided_by": as_text(row["decided_by"], "rule.decided_by"),
    }
    if "components" in row:
        result["components"] = (
            as_text_list(row["components"], "rule.components")
            if row["components"] is not None
            else None
        )
    return result


def _declarations(value: object) -> DeclarationSummary | None:
    if value is None:
        return None
    row = as_object(value, "declarations")
    return {
        "premises": tuple(
            {"id": as_text(item["id"], "premise.id"), "name": as_text(item["name"], "premise.name")}
            for item in _rows(row["premises"], "premises")
        ),
        "window_patterns": as_count(row["window_patterns"], "window_patterns"),
    }


def read_contract(root: Path, binary: Path) -> ContractResult:
    """Request the contract tree from the installed Core, without a collector."""
    request = {
        "protocol": SCAN_PROTOCOL,
        "mode": "contract_v2",
        "root": str(root),
        "config": "archkeel.toml",
        "discover_root": False,
    }
    confirm(binary)
    raw, status = exchange(
        str(binary), "scan", json.dumps(request).encode(), max_output_bytes=_CONTRACT_RESPONSE_BYTES
    )
    if status != 0:
        raise CoreError(f"the Core contract operation failed with exit {status}")
    try:
        value: object = json.loads(raw, object_pairs_hook=unique_fields)
        _bounded_text(value)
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
        files = {
            path: _digest(file_digest, "revision file digest")
            for path, file_digest in as_texts(revision["files"], "revision.files").items()
        }
        digest = _digest(revision["digest"], "revision digest")
        documents = (
            as_object(document["documents"], "documents")
            if document.get("documents") is not None
            else None
        )
        components = tuple(
            _component(row, documents) for row in _rows(document["components"], "components")
        )
        requires: tuple[Require, ...] = tuple(
            _require(row) for row in _rows(document["requires"], "requires")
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
            _optional_text(document["contract_schema"], "contract_schema"),
            as_object(document["contract"], "contract")
            if document["contract"] is not None
            else None,
            ContractRevision(digest, files),
            components,
            requires,
            layers,
            git_head,
            dirty,
            tuple(_rule(row) for row in _rows(document["rules"], "rules")),
            _declarations(document.get("declarations")),
            documents,
            _rows(document.get("holds", []), "holds"),
        )
    except (KeyError, ValueError, UnicodeDecodeError, RecursionError) as error:
        raise CoreError("the Core gave an invalid contract result") from error


def publish_target(
    path: Path, root: Path, identity: SnapshotIdentity, contract: ContractResult
) -> None:
    """Project the declared rows through the existing shared topology projection."""
    nodes = contract.documents or {}
    paths = {
        as_text(as_object(node, "node")["id"], "node.id"): name for name, node in nodes.items()
    }
    components: list[Row] = []
    for row in contract.components:
        component: Row = dict(row)
        if row["id"] in paths:
            component["contract_path"] = paths[row["id"]]
        components.append(component)
    topology: Row = {
        "version": 1,
        "components": components,
        "documents": nodes,
        "modules": [],
        "edges": [],
        "requires": [dict(row, origin="declared") for row in contract.requires],
    }
    uml = None
    if contract.documents is not None:
        root_document = as_object(contract.documents[".archkeel.json"], "root document")
        if root_document.get("declarations") is not None:
            uml = as_object(root_document["declarations"], "root declarations").get("uml")

    def build(connection: sqlite3.Connection) -> None:
        populate(
            connection,
            topology,
            root,
            contract_revision=contract.revision,
            target_layers=tuple(dict(layer) for layer in contract.layers),
            target_rules=tuple(dict(rule) for rule in contract.rules),
            target_declarations=(
                dict(contract.declarations) if contract.declarations is not None else None
            ),
        )
        connection.execute("CREATE TABLE declared_uml(body TEXT NOT NULL)")
        connection.execute("INSERT INTO declared_uml VALUES (?)", (json.dumps(uml),))
        if nodes:
            connection.execute(
                "CREATE TABLE declared_document(path TEXT PRIMARY KEY,body TEXT NOT NULL)"
            )
            connection.executemany(
                "INSERT INTO declared_document VALUES (?,?)",
                ((name, json.dumps(node)) for name, node in nodes.items()),
            )
        if contract.holds:
            connection.execute("CREATE TABLE declared_hold(body TEXT NOT NULL)")
            connection.executemany(
                "INSERT INTO declared_hold VALUES (?)",
                [(json.dumps(hold),) for hold in contract.holds],
            )

    publish_snapshot(path, identity, build, "not collected")


def enrich_topology_from_contract(topology: Row, root: Path, binary: Path) -> None:
    """Restore hierarchy, root contract identity, and typed grant fields from the Core contract."""
    try:
        contract = read_contract(root.resolve(), binary)
    except (CoreError, OSError):
        return
    if topology.get("contract_revision") == contract.revision.digest:
        topology["documents"] = contract.documents
    components = topology.get("components")
    if isinstance(components, list):
        by_id = {row["id"]: row for row in contract.components}
        part_by_id = {
            cid: row.get("part")
            for row in components
            if isinstance(row, dict) and isinstance(cid := row.get("id"), str)
        }
        has_parts = bool(topology.get("system_parts"))
        root_comp = next((c for c in contract.components if c["path"] == ""), None)
        if root_comp is not None:
            topology["system_identity"] = {"id": root_comp["id"], "name": root_comp["name"]}
        modules = topology.get("modules")
        owned = {
            m["component"]
            for m in (modules if isinstance(modules, list) else ())
            if isinstance(m, dict) and isinstance(m.get("component"), str)
        }
        # Open the first meaningful level of a single-child wrapper tree.
        unwrapped: set[str] = set()
        if not has_parts and root_comp is not None:
            cursor: str | None = root_comp["id"]
            while cursor is not None and cursor in part_by_id and cursor not in owned:
                children = [
                    c["id"]
                    for c in contract.components
                    if c["parent"] == cursor and c["id"] in part_by_id
                ]
                if not children:
                    break
                unwrapped.add(cursor)
                cursor = children[0] if len(children) == 1 else None
        kept: list[object] = []
        for row in components:
            if not isinstance(row, dict) or not isinstance(cid := row.get("id"), str):
                kept.append(row)
                continue
            if cid in unwrapped:
                continue
            if (declared := by_id.get(cid)) is not None:
                # Copy before enriching so the stored Core frame document stays schema-valid.
                row = dict(row)
                row.setdefault("path", declared["path"])
                if declared["path"] == "":
                    row["name"] = declared["name"]
                parent = declared["parent"]
                if row.get("parent") is None and parent in part_by_id and parent not in unwrapped:
                    if not has_parts or part_by_id.get(parent) == row.get("part"):
                        row["parent"] = parent
            kept.append(row)
        topology["components"] = kept
    requires = topology.get("requires")
    if isinstance(requires, list) and contract.requires:
        by_pair = {(req["source"], req["target"]): req for req in contract.requires}
        updated_requires: list[object] = []
        for row in requires:
            if isinstance(row, dict) and (
                req := by_pair.get((str(row.get("source")), str(row.get("target"))))
            ):
                row = dict(row)
                if "granted_operations" not in row and "granted_operations" in req:
                    row["granted_operations"] = list(req["granted_operations"])
                if "type_bindings" not in row and "type_bindings" in req:
                    row["type_bindings"] = list(req["type_bindings"])
            updated_requires.append(row)
        topology["requires"] = updated_requires
