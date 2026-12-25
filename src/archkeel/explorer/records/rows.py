# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Project the rows that the core publishes for each part of an Explorer snapshot."""

import json
import sqlite3
from collections.abc import Iterator, Mapping
from dataclasses import dataclass
from enum import Enum, StrEnum
from pathlib import PurePosixPath
from typing import NotRequired, TypedDict

from ...exchange.store_schema import RelationKind
from .filters import text_arg
from .locations import Row
from .source_paths import is_test_source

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


def partial_scope(coverage: Mapping[str, object]) -> bool:
    """Require explicit evidence of complete, untruncated scope."""
    return coverage.get(COMPLETE) is not True or coverage.get("truncated") is not False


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


def has_table(db: sqlite3.Connection, name: str) -> bool:
    """An index or view with the same name does not identify a stored table."""
    statement = "SELECT 1 FROM sqlite_schema WHERE type='table' AND name=?"
    return db.execute(statement, (name,)).fetchone() is not None


def target_overview(db: sqlite3.Connection, args: Row, result: Row) -> None:
    """Add the target overview to a query result."""
    result["layers"] = [
        json.loads(row[0]) for row in db.execute("SELECT body_json FROM declared_layers")
    ]
    rules, declarations = db.execute(
        "SELECT rules_json,declarations_json FROM contract_revision"
    ).fetchone()
    result.update(declared_rules=json.loads(rules), declarations=json.loads(declarations))
    if has_table(db, "declared_document"):
        document = db.execute(
            "SELECT declared_document.path, declared_document.body_json "
            "FROM element JOIN declared_document ON declared_document.path="
            "json_extract(element.body,'$.contract_path') WHERE element.id=?",
            (text_arg(args, "parent", "system"),),
        ).fetchone()
        if document is not None:
            result.update(contract_path=document[0], contract_document=json.loads(document[1]))


def read_artifact(connection: sqlite3.Connection) -> _Artifact:
    """Identify the kind of stored snapshot from `snapshot_meta`."""
    row = connection.execute(
        "SELECT artifact_kind, contract_revision FROM snapshot_meta WHERE complete=1"
    ).fetchone()
    if row is None:
        raise ValueError("incomplete Explorer snapshot")
    if row[0] == "target":
        return {"kind": ArtifactKind.TARGET, "contract_revision": str(row[1] or "")}
    return {
        "kind": ArtifactKind.VERIFICATION if row[0] == "verification" else ArtifactKind.DISCOVERY
    }


def frame_summary(connection: sqlite3.Connection) -> tuple[str | None, str | None, int | None]:
    """Read `(contract_revision, git_head, gaps_count)` from `snapshot_meta` and summary."""
    meta = connection.execute(
        "SELECT contract_revision, built_at_head FROM snapshot_meta WHERE complete=1"
    ).fetchone()
    if meta is None:
        return None, None, None
    summary = connection.execute("SELECT gaps_count FROM verification_summary LIMIT 1").fetchone()
    head = meta[1]
    if summary is None:
        heads = {
            r[0]
            for r in connection.execute("SELECT DISTINCT built_at_head FROM coverage_part")
            if isinstance(r[0], str)
        }
        head = next(iter(heads)) if len(heads) == 1 else head
    return (
        meta[0] if isinstance(meta[0], str) else None,
        head if isinstance(head, str) else None,
        summary[0] if summary is not None else None,
    )


def snapshot_identity(connection: sqlite3.Connection, artifact: _Artifact) -> Row:
    """Restate the identity stored in `snapshot_meta` and `coverage_part`."""
    meta = connection.execute(
        "SELECT system_id, system_name, contract_revision, contract_digest "
        "FROM snapshot_meta WHERE complete=1"
    ).fetchone()
    system_fields: Row = {}
    if meta and meta[0] is not None:
        system_fields["system_id"] = str(meta[0])
    if meta and meta[1] is not None:
        system_fields["system_name"] = str(meta[1])
    if artifact["kind"] is ArtifactKind.TARGET:
        return {
            "git_head": None,
            "dirty": None,
            "parts": [],
            "contract_digest": None,
            "contract_revision": artifact["contract_revision"],
            **system_fields,
        }
    parts = [
        {
            "part": p or None,
            "git_head": gh,
            "dirty": None if dirty is None else bool(dirty),
            "source_digest": sd,
        }
        for p, gh, dirty, sd in connection.execute(
            "SELECT part, built_at_head, built_dirty, source_digest "
            "FROM coverage_part ORDER BY part"
        )
    ]
    heads = {part["git_head"] for part in parts}
    dirty_vals = {part["dirty"] for part in parts}
    return {
        "git_head": heads.pop() if len(heads) == 1 else None,
        "dirty": dirty_vals.pop() if len(dirty_vals) == 1 else None,
        "parts": parts,
        "contract_digest": meta[3] if meta else None,
        "contract_revision": meta[2] if meta else None,
        **system_fields,
    }


def unmeasured_nodes(rows: list[Row]) -> None:
    """Mark node measurements as unavailable."""
    for row in rows:
        row.update(module_count=None, recorded_calls=None, unresolved_calls=None)


def story_step(db: sqlite3.Connection, args: Row) -> Row:
    """Read the recorded call for a story step from typed `relation` and `relation_evidence`."""
    row = db.execute(
        "SELECT id, source, target, kind, part, resolution, fact_id, edge_id, count, "
        "origin_incomplete, source_name, target_name, body "
        "FROM relation WHERE id=? AND kind='call'",
        (text_arg(args, "id"),),
    ).fetchone()
    if not row:
        return {"status": "UNKNOWN", "reason": "No call evidence for this step", "items": []}
    hop: Row = json.loads(row[12])
    hop.update(
        id=row[0],
        source=row[1],
        target=row[2],
        kind=row[3],
        part=row[4],
        resolution=row[5],
    )
    for col, key in (
        (row[6], "fact_id"),
        (row[7], "edge_id"),
        (row[10], "source_name"),
        (row[11], "target_name"),
    ):
        if col is not None:
            hop[key] = col
    if "connector" not in hop:
        hop.setdefault("target_definition_id", None)
        hop.setdefault("reason", None)
    if row[9]:
        hop["origin_evidence_incomplete"] = True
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
        "SELECT 1 FROM element WHERE id=? AND fact_id=?",
        (key, text_arg(row, "id")),
    ).fetchone():
        return None
    return key


def record_object(value: object) -> Row:
    """Read an Explorer record and keep its string keys."""
    if not isinstance(value, dict):
        raise ValueError("expected an Explorer record")
    return {key: item for key, item in value.items() if isinstance(key, str)}


def row_iter(value: object) -> Iterator[Row]:
    """Yield the object rows from a published list."""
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


def declared_docs(db: sqlite3.Connection) -> dict[str, Row]:
    """Load persisted Target contract documents keyed by component ID when present."""
    if not has_table(db, "declared_document"):
        return {}
    docs: dict[str, Row] = {}
    for cid, raw in db.execute("SELECT component_id, body_json FROM declared_document"):
        doc = json.loads(raw)
        if isinstance(doc, dict):
            key = cid if isinstance(cid, str) and cid else doc.get("id")
            if isinstance(key, str):
                docs[key] = doc
    return docs


@dataclass(frozen=True)
class ImportSite:
    """An observed import with its route and evidence."""

    source: str
    target: str | None
    resolution: ImportResolution | None
    specifier: str
    symbol: str | None
    route_complete: bool
    last_hop: str | None
    evidence: tuple[str, ...]


@dataclass(frozen=True)
class DiscoveryFacts:
    """The measured inputs for a proposed contract."""

    components: tuple[str, ...]
    modules: Mapping[str, str | None]
    functions: Mapping[str, Mapping[str, str]]
    imports: tuple[ImportSite, ...]
    missing_digest: str | None


@dataclass(frozen=True, slots=True)
class MeasuredModule:
    """A module of the scan with its file."""

    name: str
    path: str
    language: str
    #: The project of a Discovery scan with several projects, or `None` for the only one.
    part: str | None
    is_test: bool


def read_measured_modules(db: sqlite3.Connection) -> list[MeasuredModule]:
    """List the modules that the scan read from a file."""
    return [
        MeasuredModule(
            name, path, language or "", part, bool(is_test) or is_test_source(PurePosixPath(path))
        )
        for name, path, language, part, is_test in db.execute(
            "SELECT name,path,language,part,is_test FROM element "
            "WHERE kind='module' AND path IS NOT NULL ORDER BY path"
        )
    ]


def read_discovery_facts(db: sqlite3.Connection) -> DiscoveryFacts:
    """Read the measured ownership and public import routes for a draft."""
    names = dict(db.execute("SELECT id,name FROM element WHERE kind='component'"))
    modules = {
        module: names.get(parent)
        for module, parent in db.execute("SELECT name,parent FROM element WHERE kind='module'")
    }
    missing = db.execute(
        "SELECT e.path FROM element e LEFT JOIN source_file f ON f.path=e.path "
        "WHERE e.kind='module' AND f.digest IS NULL ORDER BY e.path LIMIT 1"
    ).fetchone()
    if missing and not missing[0]:
        raise ValueError("the snapshot has a module without a source path")
    functions: dict[str, dict[str, str]] = {}
    for name, module, display in db.execute(
        "SELECT name,json_extract(body,'$.module'),json_extract(body,'$.display_name') "
        "FROM element WHERE kind='function' AND json_extract(body,'$.visibility_detail.kind') "
        "='public' AND json_extract(body,'$.lexical_parent_id') IS NULL"
    ):
        owner = modules.get(module)
        if owner and display:
            functions.setdefault(owner, {})[name] = f"{module}:{display}"
    places: dict[str, list[str]] = {}
    for key, path, line in db.execute(
        "SELECT re.relation_id, sf.path, l.line FROM relation_evidence re "
        "JOIN relation r ON r.id=re.relation_id JOIN location l ON l.loc_id=re.loc_id "
        "JOIN source_file sf ON sf.file_id=l.file_id "
        "WHERE r.kind='import_site' ORDER BY re.relation_id, re.seq"
    ):
        places.setdefault(key, []).append(f"{path}:{line}")
    imports = tuple(
        ImportSite(
            source,
            target,
            import_resolution(resolution),
            specifier,
            symbol,
            complete == "true",
            last,
            tuple(places.get(key, ())),
        )
        for key, source, target, resolution, specifier, symbol, complete, last in db.execute(
            "SELECT id,json_extract(body,'$.source_module'),json_extract(body,'$.target_module'),"
            "resolution,json_extract(body,'$.specifier'),json_extract(body,'$.symbol'),"
            "json_type(body,'$.route_complete'),json_extract(body,'$.reexport_chain[#-1]') "
            "FROM relation WHERE kind='import_site'"
        )
    )
    return DiscoveryFacts(
        tuple(sorted(names.values())), modules, functions, imports, missing[0] if missing else None
    )


class ModuleImport(TypedDict):
    """Observed imports between two modules."""

    source: str
    target: str
    count: int


@dataclass(frozen=True, slots=True)
class ComponentImport:
    """Observed imports and the evidence limit for a component pair."""

    source: str
    target: str
    count: int | None
    incomplete: bool


def read_module_imports(db: sqlite3.Connection) -> list[ModuleImport]:
    """Count import records with two observed module endpoints."""
    return [
        ModuleImport(source=source, target=target, count=count)
        for source, target, count in db.execute(
            """SELECT r.source,r.target,count(*) FROM relation r
               JOIN element s ON s.id=r.source AND s.kind='module'
               JOIN element t ON t.id=r.target AND t.kind='module'
               WHERE r.kind=? AND r.resolution=?
               GROUP BY r.source,r.target ORDER BY r.source,r.target""",
            (RelationKind.IMPORT_SITE, ImportResolution.LOCAL.value),
        )
    ]


def read_component_imports(db: sqlite3.Connection) -> Iterator[ComponentImport]:
    """Keep unknown counts and report incomplete evidence separately."""
    for source, target, count, cut in db.execute(
        """SELECT r.source,r.target,sum(r.count),
                  max(r.count IS NULL
                   OR json_extract(r.body,'$.facts_truncated') IS 1
                   OR json_extract(r.body,'$.evidence_truncated') IS 1
                   OR json_extract(r.body,'$.origin_facts_complete') IS 0
                   OR r.origin_incomplete IS 1
                   OR json_extract(r.body,'$.evidence_total') > coalesce(r.evidence_count, 0))
           FROM relation r JOIN element s ON r.source=s.id JOIN element t ON r.target=t.id
           WHERE r.kind=? AND s.kind='component' AND t.kind='component'
           GROUP BY r.source,r.target ORDER BY r.source,r.target""",
        (RelationKind.IMPORT,),
    ):
        yield ComponentImport(source, target, count, bool(cut))


def read_component_grants(db: sqlite3.Connection) -> list[tuple[str, str]]:
    """Return each declared consumer and provider pair once."""
    return [
        (source, target)
        for source, target in db.execute(
            """SELECT DISTINCT r.source,r.target FROM relation r
            JOIN element s ON s.id=r.source JOIN element t ON t.id=r.target
            WHERE r.kind=? AND s.kind='component' AND t.kind='component'
            ORDER BY r.source,r.target""",
            (RelationKind.REQUIRES,),
        )
    ]
