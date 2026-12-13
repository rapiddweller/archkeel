# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Project the rows that the core publishes for each part of an Explorer snapshot."""

import json
import sqlite3
from collections.abc import Iterator, Mapping
from dataclasses import dataclass
from enum import Enum, StrEnum
from pathlib import Path
from typing import NotRequired, TypedDict

from .explorer_origin import _origin_locations as _origin_locations
from .explorer_source import Row, _text

OPEN_MODULE = "open_module"
_RESOLVED = "resolved"
COMPLETE = "complete"


class ArtifactKind(StrEnum):
    """The snapshot projection, independent of how the session opened it."""

    VERIFICATION = "verification"
    DISCOVERY = "discovery"
    TARGET = "target"


class _Artifact(TypedDict):
    kind: ArtifactKind
    contract_revision: NotRequired[str]


class ImportResolution(Enum):
    """The resolution states published for imports."""

    EXTERNAL = "external"
    BUILTIN = "builtin"
    UNRESOLVED = "unresolved"
    UNKNOWN = "unknown"
    LOCAL = "local"


_IMPORT_RESOLUTIONS: Mapping[object, ImportResolution] = {
    item.value: item for item in ImportResolution
}


def import_resolution(value: object) -> ImportResolution | None:
    """Read an import resolution without inventing a target."""
    # Other resolution values remain in the row. They do not prove an import target.
    return _IMPORT_RESOLUTIONS.get(value)


@dataclass(frozen=True)
class ContractRevision:
    """The contract tree digest and the digest of each contract file."""

    digest: str
    files: Mapping[str, str]


def store_target_metadata(
    connection: sqlite3.Connection,
    root: Path,
    revision: ContractRevision,
    rules: tuple[Row, ...],
    declarations: Row | None,
) -> None:
    """Store the metadata of a target snapshot."""
    connection.execute(
        "CREATE TABLE contract_revision(digest TEXT NOT NULL,files TEXT NOT NULL,"
        "rules TEXT NOT NULL,declarations TEXT NOT NULL)"
    )
    connection.execute(
        "INSERT INTO contract_revision VALUES (?,?,?,?)",
        (revision.digest, json.dumps(revision.files), json.dumps(rules), json.dumps(declarations)),
    )
    connection.execute("INSERT INTO analysis VALUES (?,NULL)", (str(root.resolve()),))


def target_overview(db: sqlite3.Connection, args: Row, result: Row) -> None:
    """Add the target overview to a query result."""
    result["layers"] = [
        json.loads(row[0]) for row in db.execute("SELECT body FROM declared_layers")
    ]
    rules, declarations = db.execute("SELECT rules,declarations FROM contract_revision").fetchone()
    result.update(declared_rules=json.loads(rules), declarations=json.loads(declarations))
    if db.execute(
        "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='declared_document'"
    ).fetchone():
        document = db.execute(
            "SELECT declared_document.path, declared_document.body "
            "FROM element JOIN declared_document ON declared_document.path="
            "json_extract(element.body,'$.contract_path') WHERE element.id=?",
            (_text(args, "parent", "system"),),
        ).fetchone()
        if document is not None:
            result.update(contract_path=document[0], contract_document=json.loads(document[1]))


def read_artifact(connection: sqlite3.Connection) -> _Artifact:
    """Identify the kind of stored snapshot."""
    target = connection.execute(
        "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='contract_revision'"
    ).fetchone()
    if target:
        digest = connection.execute("SELECT digest FROM contract_revision").fetchone()[0]
        return {"kind": ArtifactKind.TARGET, "contract_revision": digest}
    has_verdict = connection.execute(
        "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='verdict'"
    ).fetchone()
    verified = has_verdict and connection.execute("SELECT 1 FROM verdict").fetchone()
    return {"kind": ArtifactKind.VERIFICATION if verified else ArtifactKind.DISCOVERY}


def _system_identity(connection: sqlite3.Connection) -> tuple[str | None, str | None]:
    """Read authoritative system id and name from the root contract, never the folder name."""
    row = connection.execute(
        "SELECT id,name,body FROM element WHERE parent='system' AND kind='component' "
        "AND json_extract(body,'$.path')='' ORDER BY id LIMIT 1"
    ).fetchone()
    if row is not None:
        body = json.loads(row[2])
        raw_id = body.get("id")
        contract_id = raw_id.removeprefix("component:") if isinstance(raw_id, str) else None
        name = row[1] if isinstance(row[1], str) and row[1] else contract_id
        return contract_id, name
    if connection.execute(
        "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='system_identity'"
    ).fetchone():
        found = connection.execute("SELECT id,name FROM system_identity LIMIT 1").fetchone()
        if found is not None:
            return str(found[0]), str(found[1])
    return None, None


def _extract_frame_revision(document: Mapping[str, object]) -> tuple[str | None, str | None]:
    """Read `(contract_revision, git_head)` from a frame document without inventing an identity."""
    verification = document.get("verification")
    if isinstance(verification, dict):
        revision = verification.get("revision")
        if not isinstance(revision, dict):
            return None, None
        raw_rev = revision.get("contract_revision")
        raw_head = revision.get("git_head")
        return (
            raw_rev if isinstance(raw_rev, str) else None,
            raw_head if isinstance(raw_head, str) else None,
        )
    coverage = document.get("coverage")
    heads = {
        snapshot.get("git_head")
        for entry in (coverage if isinstance(coverage, list) else ())
        if isinstance(entry, dict) and isinstance(snapshot := entry.get("snapshot"), dict)
    }
    git_head = sole if len(heads) == 1 and isinstance(sole := next(iter(heads)), str) else None
    return None, git_head


def frame_revision(connection: sqlite3.Connection) -> tuple[str | None, str | None]:
    """Read `(contract_revision, git_head)` from the stored frame table, or `(None, None)`."""
    has_frame = connection.execute(
        "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='frame'"
    ).fetchone()
    if not has_frame:
        return None, None
    # Keep the verification object even without a revision: only Discovery can use coverage.
    stored = connection.execute(
        """SELECT CASE WHEN json_type(document,'$.verification')='object'
               THEN json_object('verification',json_object(
                   'revision',json_extract(document,'$.verification.revision')))
               ELSE json_object('coverage',json_extract(document,'$.coverage'))
           END FROM frame"""
    ).fetchone()
    if stored is None:
        return None, None
    document = json.loads(stored[0])
    return _extract_frame_revision(document) if isinstance(document, dict) else (None, None)


def snapshot_identity(connection: sqlite3.Connection, artifact: _Artifact) -> Row:
    """Restate the identity that the core measured for this snapshot.

    It reads the stored frame. It computes no digest: the digest of the measured inputs, the Git
    revision and the dirty state are the values of the core, and the Contract revision is the
    digest of the contract tree. A value that the frame does not state stays null.
    """
    system_id, system_name = _system_identity(connection)
    system_fields: Row = {}
    if system_id is not None:
        system_fields["system_id"] = system_id
    if system_name is not None:
        system_fields["system_name"] = system_name
    if artifact["kind"] is ArtifactKind.TARGET:
        return {
            "git_head": None,
            "dirty": None,
            "parts": [],
            "contract_digest": None,
            "contract_revision": artifact["contract_revision"],
            **system_fields,
        }
    frame = connection.execute(
        "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='frame'"
    ).fetchone()
    document = (
        json.loads(connection.execute("SELECT document FROM frame").fetchone()[0]) if frame else {}
    )
    parts = []
    for entry in document.get("coverage") or []:
        snapshot = entry.get("snapshot") or {}
        parts.append(
            {
                "part": entry.get("part"),
                "git_head": snapshot.get("git_head"),
                "dirty": snapshot.get("dirty"),
                "source_digest": entry.get("source_digest"),
            }
        )
    heads = {part["git_head"] for part in parts}
    dirty = {part["dirty"] for part in parts}
    contract_revision, _ = _extract_frame_revision(document)
    return {
        "git_head": heads.pop() if len(heads) == 1 else None,
        "dirty": dirty.pop() if len(dirty) == 1 else None,
        "parts": parts,
        "contract_digest": document.get("contract_digest"),
        "contract_revision": contract_revision,
        **system_fields,
    }


def unmeasured_nodes(rows: list[Row]) -> None:
    """Mark node measurements as unavailable."""
    for row in rows:
        row.update(module_count=None, recorded_calls=None, unresolved_calls=None)


def story_step(db: sqlite3.Connection, args: Row) -> Row:
    """Read the recorded call for a story step."""
    row = db.execute(
        "SELECT body FROM relation WHERE id=? AND kind='call'", (_text(args, "id"),)
    ).fetchone()
    if not row:
        return {"status": "UNKNOWN", "reason": "No call evidence for this step", "items": []}
    hop = json.loads(row[0])
    return {"status": hop["resolution"], "items": [hop]}


def containing_module(db: sqlite3.Connection, parent: str) -> str | None:
    """Find the module that contains an element."""
    seen: set[str] = set()
    while parent and parent != "system" and parent not in seen:
        seen.add(parent)
        row = db.execute("SELECT name,kind,parent FROM element WHERE id=?", (parent,)).fetchone()
        if row is None:
            break
        if row[1] == "module":
            return str(row[0])
        parent = row[2]
    return None


def record_key(domain: str, value: str, part: object = None) -> str:
    """Build an element key for a domain and optional part."""
    if part is not None:
        if not isinstance(part, str) or not part:
            raise ValueError("invalid element or relation part")
        return f"{domain}@{json.dumps([part, value], separators=(',', ':'))}"
    return f"{domain}:{value}"


def endpoint(domain: str, value: object, part: object = None) -> str | None:
    """Read a named endpoint in its domain and part."""
    return record_key(domain, value, part) if isinstance(value, str) and value else None


def module_endpoint(db: sqlite3.Connection, name: object, part: object, file: object) -> str | None:
    """Read a module endpoint when its file evidence agrees."""
    key = endpoint("module", name, part)
    if key is None or file is None:
        return key
    # A path without a file fact is an asset citation, not a module endpoint.
    if isinstance(file, str):
        return None
    row = record_object(file)
    if row.get("kind") != "observed":
        return None
    if not db.execute(
        "SELECT 1 FROM element WHERE id=? AND json_extract(body,'$.fact_id')=?",
        (key, _text(row, "id")),
    ).fetchone():
        return None
    return key


def record_object(value: object) -> Row:
    """Read an Explorer record and keep its string keys."""
    if not isinstance(value, dict):
        raise ValueError("expected an Explorer record")
    return {key: item for key, item in value.items() if isinstance(key, str)}


def _records(value: object) -> Iterator[Row]:
    if value is None:
        return
    if not isinstance(value, list):
        raise ValueError("expected an Explorer record list")
    for row in value:
        yield record_object(row)


def strings(row: Row, field: str) -> list[str]:
    """Read a required list of strings from a record."""
    value = row[field]
    if not isinstance(value, list) or not all(isinstance(item, str) for item in value):
        raise ValueError(f"invalid {field}")
    return list(value)


def _fact_locations(record: Row, locations: Row) -> list[Row]:
    return [
        record_object(locations[key]) for key in strings(record, "evidence_ids") if key in locations
    ]


def _rows(topology: Row, section: str) -> Iterator[Row]:
    for part in _records(topology.get("explorer")):
        yield from _records(part.get(section))


def call_records(
    db: sqlite3.Connection,
    part: Row,
    locations: Row,
) -> Iterator[Row]:
    """Project call facts and their evidence into records."""
    scope = part.get("part")
    for data in _records(part.get("calls")):
        targets = strings(data, "targets")
        origin = endpoint("definition", data.get("source_definition_id"), scope)
        if origin is None:
            origin = module_endpoint(db, data["source_module"], scope, data.get("source_file"))
        target = endpoint("definition", data.get("target_definition_id"), scope)
        # A producer can resolve the written name without binding an Explorer endpoint.
        status = data["status"]
        resolution = "unresolved" if target is None and status == _RESOLVED else status
        evidence = _fact_locations(data, locations)
        yield {
            **data,
            "id": data["id"],
            "fact_id": data["id"],
            "part": scope,
            "source": origin,
            "target": target,
            "kind": "call",
            "expression": data["expression"],
            "reason": data.get("reason"),
            "candidates": targets,
            "resolution": resolution,
            "evidence": evidence,
        }


def source_call_records(topology: Row) -> Iterator[Row]:
    """Project candidate source calls and their evidence."""
    locations = record_object(topology.get("locations", {}))
    for part in _records(topology.get("explorer")):
        for row in _records(part.get("source_call_candidates")):
            site = _text(row, "call_evidence")
            declaration = _text(row, "declaration_evidence")
            yield {
                **row,
                "id": json.dumps(["source_call", part.get("part"), site, declaration]),
                "part": part.get("part"),
                "source": _text(row, "source_module"),
                "target": _text(row, "target_module"),
                "expression": _text(row, "expression"),
                "declaration": _text(row, "target"),
                "resolution": "candidate",
                "evidence": [
                    dict(record_object(locations.get(key)), role=role)
                    for key, role in ((site, "call_site"), (declaration, "declaration"))
                ],
            }


def import_records(topology: Row) -> Iterator[Row]:
    """Project import facts and their evidence."""
    locations = record_object(topology.get("locations", {}))
    for part in _records(topology.get("explorer")):
        for row in _records(part.get("imports")):
            yield dict(
                row,
                fact_id=row["id"],
                part=part.get("part"),
                source=row["source_module"],
                target=row.get("target_module"),
                evidence=_fact_locations(row, locations),
            )


def _part_coverage(part: Row) -> Row:
    files = [(_text(row, "module"), _text(row, "path")) for row in _records(part.get("files"))]
    facts: dict[str, int | None] = {}
    summary: Row = {
        "part": part.get("part"),
        "language": part.get("language"),
        "facts": facts,
        "files_indexed": None if part.get("files") is None else len({path for _, path in files}),
        "entry_points": part.get("entry_points"),
    }
    for kind, module_key in (("symbols", "module"), ("calls", "source_module"), ("imports", "")):
        rows = list(_records(part.get(kind)))
        facts[kind] = None if part.get(kind) is None else len(rows)
        if module_key:
            modules = {name for row in rows if isinstance(name := row.get(module_key), str)}
            summary["files_with_" + kind] = (
                None
                if facts[kind] is None or part.get("files") is None
                else len({path for module, path in files if module in modules})
            )
    return summary


def partial_scope(coverage: Mapping[str, object]) -> bool:
    """Require explicit evidence of complete, untruncated scope."""
    return coverage.get(COMPLETE) is not True or coverage.get("truncated") is not False


def store_coverage(connection: sqlite3.Connection, topology: Row, root: Path) -> None:
    """Store the coverage published by the topology."""
    fields = (COMPLETE, "truncated", "total", "gaps", "verdict", "observed_only")
    coverage = {k: topology.get(k) for k in fields}
    if isinstance(sys_ident := topology.get("system_identity"), dict):
        sid, sname = sys_ident.get("id"), sys_ident.get("name")
        if isinstance(sid, str) and isinstance(sname, str):
            connection.execute("CREATE TABLE system_identity(id TEXT NOT NULL,name TEXT NOT NULL)")
            connection.execute("INSERT INTO system_identity VALUES (?,?)", (sid, sname))
    coverage["parts"] = [_part_coverage(part) for part in _records(topology.get("explorer"))]
    if topology.get("code_index"):
        # Impact answers contain two sides. Reserve space for the paths on both.
        shown: list[Row] = []
        total = 0
        remaining = 2048
        for gap in _records(topology.get("collection_gaps")):
            total += 1
            if remaining <= 0:
                continue
            item = {key: gap.get(key) for key in ("id", "part", "kind", "reason", "evidence")}
            size = len(json.dumps(item)) + 2
            if size <= remaining:
                shown.append(item)
                remaining -= size
        if total:
            coverage["collection_gaps"] = shown
            coverage["collection_gaps_total"] = total
    if topology.get("observed_only") and any(
        not isinstance(states := row.get("states"), dict) or states.get("source_calls") != COMPLETE
        for row in _records(topology.get("coverage"))
    ):
        coverage["call_coverage_partial"] = True
    packages = {
        _text(row, "target_module")
        for row in _rows(topology, "imports")
        if (row.get("resolution"), row.get("evidence_class")) == ("external", "FACT")
        and not row.get("inferred_receiver")
        and row.get("target_module")
    }
    coverage["external_imports"] = {"packages": sorted(packages)[:12], "total": len(packages)}
    metadata = (str(root.resolve()), json.dumps(coverage))
    connection.execute("INSERT INTO analysis VALUES (?,?)", metadata)


def site_locations(raw: object) -> list[Row]:
    """Normalize persisted location dicts to `{path, line, column?, reference?}`."""
    if not isinstance(raw, list):
        return []
    return [
        {
            "path": loc["path"],
            "line": loc["line"],
            "column": loc.get("column"),
            **({"reference": loc["reference"]} if isinstance(loc.get("reference"), str) else {}),
        }
        for loc in raw
        if isinstance(loc, dict)
        and isinstance(loc.get("path"), str)
        and type(loc.get("line")) is int
    ]


def declared_docs(db: sqlite3.Connection) -> dict[str, Row]:
    """Load persisted Target contract documents keyed by component ID when present."""
    if not db.execute(
        "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='declared_document'"
    ).fetchone():
        return {}
    docs: dict[str, Row] = {}
    for _, raw in db.execute("SELECT path,body FROM declared_document"):
        doc = json.loads(raw)
        if isinstance(doc, dict) and isinstance(cid := doc.get("id"), str):
            docs[cid] = doc
    return docs
