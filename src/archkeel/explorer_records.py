# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Project the rows that the core publishes for each part of an Explorer snapshot."""

import json
import sqlite3
from collections.abc import Iterator, Mapping
from dataclasses import dataclass
from pathlib import Path

from .explorer_source import Row, _text


@dataclass(frozen=True)
class ContractRevision:
    """The contract tree digest and the digest of each contract file."""

    digest: str
    files: Mapping[str, str]


def _target_metadata(
    connection: sqlite3.Connection,
    root: Path,
    revision: ContractRevision,
    rules: tuple[Row, ...],
    declarations: Row | None,
) -> None:
    connection.execute(
        "CREATE TABLE contract_revision(digest TEXT NOT NULL,files TEXT NOT NULL,"
        "rules TEXT NOT NULL,declarations TEXT NOT NULL)"
    )
    connection.execute(
        "INSERT INTO contract_revision VALUES (?,?,?,?)",
        (revision.digest, json.dumps(revision.files), json.dumps(rules), json.dumps(declarations)),
    )
    connection.execute("INSERT INTO analysis VALUES (?,NULL)", (str(root.resolve()),))


def _artifact(connection: sqlite3.Connection) -> Row:
    target = connection.execute(
        "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='contract_revision'"
    ).fetchone()
    if target:
        digest = connection.execute("SELECT digest FROM contract_revision").fetchone()[0]
        return {"kind": "target", "contract_revision": digest}
    has_verdict = connection.execute(
        "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='verdict'"
    ).fetchone()
    verified = has_verdict and connection.execute("SELECT 1 FROM verdict").fetchone()
    return {"kind": "verification" if verified else "discovery"}


def _unmeasured_nodes(rows: list[Row]) -> None:
    for row in rows:
        row.update(module_count=None, recorded_calls=None, unresolved_calls=None)


def _story_step(db: sqlite3.Connection, args: Row) -> Row:
    row = db.execute(
        "SELECT body FROM relation WHERE id=? AND kind='call'", (_text(args, "id"),)
    ).fetchone()
    if not row:
        return {"status": "UNKNOWN", "reason": "No call evidence for this step", "items": []}
    hop = json.loads(row[0])
    return {"status": hop["resolution"], "items": [hop]}


def _containing_module(db: sqlite3.Connection, parent: str) -> str | None:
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


def _key(domain: str, value: str, part: object = None) -> str:
    if part is not None:
        if not isinstance(part, str) or not part:
            raise ValueError("invalid element or relation part")
        return f"{domain}@{json.dumps([part, value], separators=(',', ':'))}"
    return f"{domain}:{value}"


def _endpoint(domain: str, value: object, part: object = None) -> str | None:
    return _key(domain, value, part) if isinstance(value, str) and value else None


def _module_endpoint(
    db: sqlite3.Connection, name: object, part: object, file: object
) -> str | None:
    key = _endpoint("module", name, part)
    if key is None or file is None:
        return key
    # A path without a file fact is an asset citation, not a module endpoint.
    if isinstance(file, str):
        return None
    row = _object(file)
    if row.get("kind") != "observed":
        return None
    if not db.execute(
        "SELECT 1 FROM element WHERE id=? AND json_extract(body,'$.fact_id')=?",
        (key, _text(row, "id")),
    ).fetchone():
        return None
    return key


def _object(value: object) -> Row:
    if not isinstance(value, dict):
        raise ValueError("expected an Explorer record")
    return {key: item for key, item in value.items() if isinstance(key, str)}


def _records(value: object) -> Iterator[Row]:
    if value is None:
        return
    if not isinstance(value, list):
        raise ValueError("expected an Explorer record list")
    for row in value:
        yield _object(row)


def _strings(row: Row, field: str) -> list[str]:
    value = row[field]
    if not isinstance(value, list) or not all(isinstance(item, str) for item in value):
        raise ValueError(f"invalid {field}")
    return list(value)


def _fact_locations(record: Row, locations: Row) -> list[Row]:
    return [_object(locations[key]) for key in _strings(record, "evidence_ids") if key in locations]


def _rows(topology: Row, section: str) -> Iterator[Row]:
    for part in _records(topology.get("explorer")):
        yield from _records(part.get(section))


def _calls(
    db: sqlite3.Connection,
    part: Row,
    locations: Row,
) -> Iterator[Row]:
    scope = part.get("part")
    for data in _records(part.get("calls")):
        targets = _strings(data, "targets")
        origin = _endpoint("definition", data.get("source_definition_id"), scope)
        if origin is None:
            origin = _module_endpoint(db, data["source_module"], scope, data.get("source_file"))
        target = _endpoint("definition", data.get("target_definition_id"), scope)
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
            "resolution": data["status"],
            "evidence": evidence,
        }


def _source_calls(topology: Row) -> Iterator[Row]:
    locations = _object(topology.get("locations", {}))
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
                    dict(_object(locations.get(key)), role=role)
                    for key, role in ((site, "call_site"), (declaration, "declaration"))
                ],
            }


def _imports(topology: Row) -> Iterator[Row]:
    locations = _object(topology.get("locations", {}))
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


def _coverage(connection: sqlite3.Connection, topology: Row, root: Path) -> None:
    coverage = {
        k: topology.get(k)
        for k in ("complete", "truncated", "total", "gaps", "verdict", "observed_only")
    }
    coverage["parts"] = [_part_coverage(part) for part in _records(topology.get("explorer"))]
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
