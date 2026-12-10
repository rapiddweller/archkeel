# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Project the rows that the core publishes for each part of an Explorer snapshot."""

import json
import sqlite3
from collections.abc import Callable, Iterator, Mapping
from dataclasses import dataclass
from pathlib import Path

from .explorer_source import Row, _text

_OPEN_MODULE = "open_module"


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


def _frame_revision(connection: sqlite3.Connection) -> tuple[str | None, str | None]:
    """Read `(contract_revision, git_head)` from the stored frame table, or `(None, None)`."""
    has_frame = connection.execute(
        "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='frame'"
    ).fetchone()
    if not has_frame:
        return None, None
    stored = connection.execute("SELECT document FROM frame").fetchone()
    if stored is None:
        return None, None
    document = json.loads(stored[0])
    return _extract_frame_revision(document) if isinstance(document, dict) else (None, None)


def _identity(connection: sqlite3.Connection, artifact: Row) -> Row:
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
    if artifact["kind"] == "target":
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


def _origin_locations(
    row: Row, refs: list[Row], locations: Row, parts: object, reference: Callable[[str, int], str]
) -> tuple[list[Row], bool]:
    if "origin_facts" not in row and "origin_facts_complete" not in row:
        return refs, False
    complete = row.get("origin_facts_complete") is True
    origin_rows = row.get("origin_facts")
    incomplete = not isinstance(row.get("origin_facts_complete"), bool)
    if not isinstance(origin_rows, list):
        incomplete = True
        origin_rows = []
    origins: dict[tuple[str | None, str], Row] = {}
    for origin in origin_rows:
        if not isinstance(origin, dict):
            incomplete = True
            continue
        part = origin.get("part")
        if (parts is None and part is not None) or (
            parts is not None and (not isinstance(parts, list) or part not in parts)
        ):
            incomplete = True
            continue
        if part != row.get("part") or (part is not None and not isinstance(part, str)):
            incomplete = True
            continue
        evidence_ids = origin.get("evidence_ids")
        if (
            not isinstance(evidence_ids, list)
            or not evidence_ids
            or not all(isinstance(value, str) for value in evidence_ids)
        ):
            incomplete = True
            continue
        for evidence_id in evidence_ids:
            place = locations.get(evidence_id)
            if not isinstance(place, dict):
                incomplete = True
                continue
            name, line = place.get("path"), place.get("line")
            if not isinstance(name, str) or type(line) is not int or line < 1:
                incomplete = True
                continue
            item = dict(place, evidence_id=evidence_id, reference=reference(name, line))
            if part is not None:
                item["part"] = part
            origins[part, evidence_id] = item
    found = {(item["evidence_id"], item["reference"]) for item in origins.values()}
    refs = [
        item for item in refs if (item.get("evidence_id"), item["reference"]) not in found
    ] + list(origins.values())
    refs.sort(key=lambda item: (item["path"], item["line"], item.get("part", "")))
    return refs, incomplete or not complete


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
    if isinstance(sys_ident := topology.get("system_identity"), dict):
        sid, sname = sys_ident.get("id"), sys_ident.get("name")
        if isinstance(sid, str) and isinstance(sname, str):
            connection.execute("CREATE TABLE system_identity(id TEXT NOT NULL,name TEXT NOT NULL)")
            connection.execute("INSERT INTO system_identity VALUES (?,?)", (sid, sname))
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


def _site_locations(raw: object) -> list[Row]:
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


def _declared_docs(db: sqlite3.Connection) -> dict[str, Row]:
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


def _component_catalog(
    db: sqlite3.Connection,
) -> tuple[dict[str, str], dict[str, list[str]], dict[str, Row]]:
    """Index snapshot component elements by element ID and component name."""
    by_id: dict[str, str] = {}
    by_name: dict[str, list[str]] = {}
    bodies: dict[str, Row] = {}
    for cid, name, raw in db.execute("SELECT id,name,body FROM element WHERE kind='component'"):
        body: Row = json.loads(raw)
        cid_s, name_s = str(cid), str(name)
        by_id[cid_s], bodies[cid_s] = name_s, body
        by_name.setdefault(name_s, []).append(cid_s)
        by_name.setdefault(cid_s, []).append(cid_s)
    return by_id, by_name, bodies


def _owned_elements(db: sqlite3.Connection, seeds: list[str]) -> set[str]:
    """Return `seeds` and all descendant element IDs owned under them."""
    if not seeds:
        return set()
    rows = db.execute(
        "WITH RECURSIVE owned(id) AS (SELECT value FROM json_each(?) UNION "
        "SELECT element.id FROM element JOIN owned ON element.parent=owned.id) "
        "SELECT id FROM owned",
        (json.dumps(seeds),),
    ).fetchall()
    return {str(r[0]) for r in rows}


def _element_owners(
    db: sqlite3.Connection, elem_ids: set[str], comp_names: Mapping[str, str]
) -> dict[str, str]:
    """Resolve owning component names for element IDs via parent chain."""
    if not elem_ids:
        return {}
    rows = db.execute(
        "WITH RECURSIVE climb(origin,id,parent,kind) AS ("
        "SELECT id,id,parent,kind FROM element WHERE id IN (SELECT value FROM json_each(?)) UNION "
        "SELECT climb.origin,element.id,element.parent,element.kind "
        "FROM climb JOIN element ON element.id=climb.parent WHERE climb.kind!='component'"
        ") SELECT origin,id FROM climb WHERE kind='component'",
        (json.dumps(sorted(elem_ids)),),
    ).fetchall()
    return {str(origin): comp_names[str(cid)] for origin, cid in rows if str(cid) in comp_names}
