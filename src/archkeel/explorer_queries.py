# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Indexed views of the topology emitted by the core."""

import hashlib
import json
import sqlite3
from collections.abc import Callable, Iterable, Iterator
from pathlib import Path

from .explorer_hierarchy import _element_status
from .explorer_map import (
    _SYSTEM_SCOPE,
    MapScopePages,
    _aggregate_relations,
    _call_scope,
    _map_project,
    _map_search,
    _map_view,
    _open_targets,
)
from .explorer_records import (
    _calls,
    _coverage,
    _endpoint,
    _fact_locations,
    _imports,
    _key,
    _module_endpoint,
    _object,
    _records,
    _source_calls,
    _strings,
)
from .explorer_source import (
    _number,
    _relation_evidence,
    _source,
    _source_path,
    _text,
)
from .explorer_store import SnapshotIdentity, open_snapshot, read_system_map
from .explorer_symbols import _symbol_rows
from .explorer_verdict import _ANSWERS, VerdictRows, _freshness, _store

_SCHEMA = (
    "CREATE TABLE element(id TEXT PRIMARY KEY,name TEXT,kind TEXT,parent TEXT,body TEXT)",
    "CREATE INDEX children_order ON element(parent,id)",
    "CREATE TABLE relation(id TEXT PRIMARY KEY,source TEXT,target TEXT,kind TEXT,body TEXT)",
    "CREATE INDEX outbound ON relation(source,id)",
    "CREATE INDEX inbound ON relation(target,id)",
    "CREATE TABLE location(id TEXT PRIMARY KEY,path TEXT,line INTEGER,digest TEXT)",
    "CREATE TABLE analysis(root TEXT,coverage TEXT)",
)


Row = dict[str, object]
_AddElement = Callable[[str, str, str, str, Row], None]
_Reference = Callable[[str, int], str]


def _elements(topology: Row, element: _AddElement, reference: _Reference) -> None:
    parts = list(_records(topology.get("system_parts")))
    part_ids = {_text(part, "id") for part in parts}
    modules = list(_records(topology["modules"]))
    component_parts: dict[str, set[str]] = {}
    component_languages: dict[str, set[str]] = {}
    unknown_languages: set[str] = set()
    unknown_parts: set[str] = set()
    for module in modules:
        owner, part, language = module.get("component"), module.get("part"), module.get("language")
        if not isinstance(owner, str):
            continue
        if isinstance(part, str):
            component_parts.setdefault(owner, set()).add(part)
        else:
            unknown_parts.add(owner)
        if isinstance(language, str) and language:
            component_languages.setdefault(owner, set()).add(language)
        else:
            unknown_languages.add(owner)
    for part in parts:
        key = _text(part, "id")
        files = [module for module in modules if module.get("part") == key]
        langs = sorted(
            {lang for module in files if isinstance(lang := module.get("language"), str)}
        )
        unknown = not files or any(not module.get("language") for module in files)
        element(
            _key("part", key),
            _text(part, "title"),
            "part",
            "system",
            dict(
                part,
                languages=langs,
                language_unknown=unknown,
                language=langs[0] if len(langs) == 1 and not unknown else None,
            ),
        )
    for row in _records(topology["components"]):
        key = _text(row, "id")
        owners = component_parts.get(key, set())
        part = row.get("part")
        if "part" not in row and len(owners) == 1 and key not in unknown_parts:
            part = next(iter(owners))
        parent = _endpoint("component", row["parent"])
        assigned_part = part if isinstance(part, str) and part in part_ids else None
        if parent is None and assigned_part is not None:
            parent = _key("part", assigned_part)
        langs = sorted(component_languages.get(key, set()))
        element(
            _key("component", key),
            _text(row, "name"),
            "component",
            parent or "system",
            dict(
                row,
                language=langs[0] if len(langs) == 1 and key not in unknown_languages else None,
                languages=langs,
                language_unknown=key in unknown_languages or not langs,
                part_ownership="assigned" if assigned_part else "unknown",
                part_candidates=sorted(owners),
            ),
        )
    module_keys: set[str] = set()
    for row in modules:
        owner = _endpoint("component", row["component"])
        key = _key("module", _text(row, "name"), row.get("part"))
        element(
            key,
            _text(row, "name"),
            "module",
            owner or "system",
            dict(row, component=owner, source=reference(_text(row, "path"), 1)),
        )
        module_keys.add(key)
    for part in _records(topology.get("explorer")):
        scope = part.get("part")
        if parts and scope not in part_ids:
            raise ValueError("invalid Explorer part")
        observed: set[str] = set()
        for file in _records(part.get("files")):
            module = _text(file, "module")
            if scope is not None and module in observed:
                raise ValueError(f"repeated module {module} in part {scope}")
            observed.add(module)
            key = _key("module", module, scope)
            if key not in module_keys:
                element(
                    key,
                    module,
                    "module",
                    "system",
                    {
                        "path": file["path"],
                        "source": reference(_text(file, "path"), 1),
                        "language": part.get("language"),
                        "ownership": "unknown",
                        "part": scope,
                        "fact_id": file.get("id"),
                        "evidence_id": file.get("evidence_id"),
                    },
                )
                module_keys.add(key)


def _symbols(
    db: sqlite3.Connection, topology: Row, element: _AddElement, reference: _Reference
) -> list[Iterator[Row]]:
    calls: list[Iterator[Row]] = []
    locations = _object(topology.get("locations", {}))
    for part in _records(topology.get("explorer")):
        scope = part.get("part")
        for row in _symbol_rows(list(_records(part.get("symbols")))):
            name = row.get("qualified_name")
            if not isinstance(name, str) or not row.get("module"):
                continue
            key = _key("definition", _text(row, "id"), scope)
            domain, parent = _text(row, "parent_domain"), _text(row, "parent")
            owner = (
                _module_endpoint(db, parent, scope, row.get("module_file"))
                if domain == "module"
                else _key(domain, parent, scope)
            )
            evidence = []
            for evidence_id in _strings(row, "evidence_ids"):
                if evidence_id in locations:
                    loc = _object(locations[evidence_id])
                    loc.update(
                        evidence_id=evidence_id,
                        reference=reference(_text(loc, "path"), _number(loc, "line", 1, 2**31 - 1)),
                    )
                    evidence.append(loc)
            anchor = evidence[0]["reference"] if evidence else None
            element(
                key,
                name,
                _text(row, "kind"),
                owner or "system",
                _object(row["body"])
                | {
                    "source": anchor,
                    "language": part.get("language"),
                    "part": scope,
                    "declaration_evidence": evidence,
                },
            )
        calls.append(_calls(db, part, locations))
    return calls


def populate(
    connection: sqlite3.Connection, topology: Row, root: Path, verdict: VerdictRows | None = None
) -> None:
    """Project the same scan as the report and retain its coverage and truncation."""
    if topology.get("version") != 1:
        raise ValueError("unsupported topology version")
    for statement in _SCHEMA:
        connection.execute(statement)
    _store(connection, verdict)
    _coverage(connection, topology, root)
    digests: dict[str, str | None] = {}

    def reference(name: str, line: int) -> str:
        if name not in digests:
            try:
                with _source_path(root, name).open("rb") as stream:
                    digests[name] = hashlib.file_digest(stream, "sha256").hexdigest()
            except (OSError, ValueError):
                digests[name] = None
        key = hashlib.sha256(json.dumps([name, line]).encode()).hexdigest()
        connection.execute(
            "INSERT OR IGNORE INTO location VALUES (?,?,?,?)", (key, name, line, digests[name])
        )
        return key

    def element(key: str, name: str, kind: str, parent: str, row: Row) -> None:
        body = dict(row, id=key, name=name, kind=kind, parent=parent)
        connection.execute(
            "INSERT INTO element VALUES (?,?,?,?,?)", (key, name, kind, parent, json.dumps(body))
        )

    _elements(topology, element, reference)
    _relations(connection, topology, _symbols(connection, topology, element, reference), reference)


def _relations(
    connection: sqlite3.Connection,
    topology: Row,
    calls: list[Iterator[Row]],
    reference: _Reference,
) -> None:
    interfaces = _records(topology.get("interfaces"))
    locations = _object(topology.get("locations", {}))
    parts = topology.get("system_part_ids")
    sections: tuple[tuple[str, str, str | None, Iterable[Row]], ...] = (
        ("call", "call", None, (row for group in calls for row in group)),
        ("source_call", "source_call", "module", _source_calls(topology)),
        ("import_site", "import_site", "module", _imports(topology)),
        ("interface", "interface", "part", interfaces),
        ("module_import", "import", "module", _records(topology["edges"])),
        ("component_import", "import", "component", _records(topology.get("component_edges"))),
        ("requires", "requires", "component", _records(topology.get("requires"))),
    )
    for section, kind, domain, rows in sections:
        for row in rows:
            relation_kind = kind
            if kind == "import_site" and row.get("inferred_receiver"):
                relation_kind = "inferred_receiver"
            source, target = row["source"], row["target"]
            source_name, target_name = source, target
            part = row.get("part")
            if domain is not None:
                source = (
                    _module_endpoint(connection, source, part, row.get("source_file"))
                    if domain == "module"
                    else _endpoint(domain, source)
                )
                if kind in {"import", "import_site"} and row.get("resolution") in {
                    "external",
                    "builtin",
                    "unresolved",
                }:
                    target = _endpoint("open_module", target)
                elif kind == "import_site" and row.get("resolution") == "unknown":
                    target = None
                elif domain == "module":
                    target = _module_endpoint(connection, target, part, row.get("target_file"))
                else:
                    target = _endpoint(domain, target)
            identity = row.get("id") or json.dumps([source, target])
            if part is not None and section in {
                "module_import",
                "component_import",
                "import_site",
                "call",
            }:
                if not isinstance(part, str):
                    raise ValueError("invalid relation part")
                identity = json.dumps([part, identity], separators=(",", ":"))
            key = _key("relation:" + section, str(identity))
            refs = [
                dict(
                    loc, reference=reference(_text(loc, "path"), _number(loc, "line", 1, 2**31 - 1))
                )
                for loc in _records(row.get("evidence"))
            ]
            if part is not None:
                for ref in refs:
                    ref["part"] = part
            incomplete = False
            if "origin_facts" in row or "origin_facts_complete" in row:
                complete = row.get("origin_facts_complete") is True
                origin_rows = row.get("origin_facts")
                if not isinstance(origin_rows, list):
                    incomplete = True
                    origin_rows = []
                if not isinstance(row.get("origin_facts_complete"), bool):
                    incomplete = True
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
                    if part != row.get("part"):
                        incomplete = True
                        continue
                    if part is not None and not isinstance(part, str):
                        incomplete = True
                        continue
                    evidence_ids = origin.get("evidence_ids")
                    if not isinstance(evidence_ids, list) or not all(
                        isinstance(value, str) for value in evidence_ids
                    ):
                        incomplete = True
                        continue
                    if not evidence_ids:
                        incomplete = True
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
                    item
                    for item in refs
                    if (item.get("evidence_id"), item["reference"]) not in found
                ] + list(origins.values())
                refs.sort(key=lambda item: (item["path"], item["line"], item.get("part", "")))
                incomplete |= not complete
            body = dict(
                row,
                id=key,
                kind=relation_kind,
                source=source,
                target=target,
                evidence=refs,
                resolution=row.get("resolution", "declared"),
            )
            if incomplete:
                body["origin_evidence_incomplete"] = True
            if section in {"module_import", "component_import"}:
                body["edge_id"] = row["id"]
            if domain is not None:
                body.update(source_name=source_name, target_name=target_name)
            if kind == "call":
                for end in ("source", "target"):
                    label = connection.execute(
                        "SELECT name,parent FROM element WHERE id=?", (body[end],)
                    ).fetchone()
                    if label:
                        body[end + "_name"], body[end + "_owner"] = label
            connection.execute(
                "INSERT INTO relation VALUES (?,?,?,?,?)",
                (key, source, target, relation_kind, json.dumps(body)),
            )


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


def system_map_edges(db: sqlite3.Connection) -> Iterator[str]:
    """Encode the canonical system edges for the Store's publication transaction."""
    for edge in _map_project(db, *_SYSTEM_SCOPE).edges:
        yield json.dumps(edge)


def query(
    path: Path,
    root: Path,
    operation: str,
    args: Row,
    *,
    current: SnapshotIdentity | None = None,
    map_pages: MapScopePages | None = None,
) -> Row:
    """Serve one bounded operation against an immutable published database."""
    with open_snapshot(path) as db:
        saved_root, coverage = db.execute("SELECT root,coverage FROM analysis").fetchone()
        if Path(saved_root) != root.resolve():
            raise ValueError("snapshot belongs to another repository")
        if operation in _ANSWERS:
            return _ANSWERS[operation](db, root, args, path.stem, current)
        coverage_row = _object(json.loads(coverage))
        result = {"snapshot": path.stem, "coverage": coverage_row}
        if operation == "containing_module":
            return result | {"module": _containing_module(db, _text(args, "parent"))}
        if operation == "windows":
            document = _object(json.loads(db.execute("SELECT document FROM frame").fetchone()[0]))
            component = _text(args, "component", "")
            cursor = _text(args, "cursor", "")
            limit = _number(args, "limit", 50, 200)
            matches = []
            for rule, windows in _object(document.get("windows", {})).items():
                for window in _records(windows):
                    assignment = _object(window["component"])
                    if not component or (
                        assignment.get("kind") == "assigned"
                        and assignment.get("component_id") == component
                    ):
                        key = json.dumps([rule, _text(window, "id")], separators=(",", ":"))
                        if key > cursor:
                            matches.append((key, {"rule": rule, "window": window}))
            matches.sort(key=lambda item: item[0])
            locations = _object(document["locations"])
            return (
                result
                | {
                    "items": [item for _, item in matches[:limit]],
                    "locations": locations,
                    "scoped_coverage": document["coverage"],
                    "collection_gaps": document["collection_gaps"],
                    "premises": document.get("premises"),
                    "rust_indirect_calls": document.get("rust_indirect_calls"),
                    "next_cursor": matches[limit - 1][0] if len(matches) > limit else None,
                }
                | _freshness(db, root, current)
            )
        if operation == "map":
            parent = _text(args, "parent", "system")
            view = _text(args, "view", "components")
            focus = _text(args, "focus", "")
            stored = None
            if (parent, view, focus) == _SYSTEM_SCOPE:
                stored = read_system_map(db)
            return result | _map_view(
                db,
                path.stem,
                parent,
                view,
                _text(args, "cursor", ""),
                _number(args, "limit", 50, 200),
                focus,
                map_pages,
                stored,
            )
        if operation == "source":
            return {**result, **_source(db, root, args)}
        if operation == "evidence":
            return result | _relation_evidence(db, args)
        if operation == "story":
            return result | _story_step(db, args)
        if operation == "relations" and "aggregate" in args:
            return result | _aggregate_relations(
                db,
                _text(args, "aggregate"),
                _text(args, "cursor", ""),
                _number(args, "limit", 50, 200),
            )
        table = "element"
        if operation in {"overview", "children"}:
            where, params = "parent=?", [_text(args, "parent", "system")]
        elif operation == "search":
            where, params = _map_search(db, _text(args, "text"), _text(args, "parent", ""))
        elif operation == "relations":
            table = "relation"
            direction = _text(args, "direction", "both")
            elem = _text(args, "element")
            result["element_status"] = _element_status(db, elem)
            if args.get("scope") == "unlinked_calls":
                where, params = (
                    _call_scope(db, elem) if result["element_status"] == "known" else ("0", [])
                )
                where = "kind='call' AND target IS NULL AND " + where
            elif direction == "both":
                where, params = "(source=? OR target=?)", [elem, elem]
            elif direction in {"in", "out"}:
                where, params = ("target=?" if direction == "in" else "source=?"), [elem]
            else:
                raise ValueError("invalid direction")
            if "kind" in args:
                where += " AND kind=?"
                params.append(_text(args, "kind"))
        else:
            raise ValueError("unknown operation")
        limit = _number(args, "limit", 50, 200)
        cursor = _text(args, "cursor", "")
        rows = db.execute(
            f"SELECT id,body FROM {table} WHERE {where} AND id>? ORDER BY id LIMIT ?",
            (*params, cursor, limit + 1),
        ).fetchall()
        items = [json.loads(r[1]) for r in rows[:limit]]
        if table == "element":
            _open_targets(db, items)
        return result | {
            "items": items,
            "next_cursor": rows[limit - 1][0] if len(rows) > limit else None,
        }
