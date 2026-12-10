# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Indexed views of the topology emitted by the core."""

import hashlib
import json
import sqlite3
from collections.abc import Iterable, Iterator, Mapping
from pathlib import Path

from .cli.core_words import readable
from .explorer_elements import _elements, _Reference, _symbols
from .explorer_finding import _cursor_scope, _is_sha256_text, _parse_cursor
from .explorer_hierarchy import _element_status
from .explorer_map import (
    _SYSTEM_SCOPE,
    MapScopePages,
    _aggregate_relations,
    _call_scope,
    _decorate_elements,
    _map_project,
    _map_search,
    _map_view,
)
from .explorer_map_relations import _component_boundary
from .explorer_proposals import proposals
from .explorer_records import (
    _OPEN_MODULE,
    _artifact,
    _containing_module,
    _coverage,
    _endpoint,
    _identity,
    _imports,
    _key,
    _module_endpoint,
    _object,
    _origin_locations,
    _records,
    _source_calls,
    _story_step,
    _target_metadata,
    _unmeasured_nodes,
)
from .explorer_records import (
    ContractRevision as ContractRevision,
)
from .explorer_review import _review_scope_data
from .explorer_source import (
    _number,
    _relation_evidence,
    _source,
    _source_path,
    _text,
)
from .explorer_store import SnapshotIdentity, open_snapshot, read_system_map
from .explorer_verdict import _ANSWERS, VerdictRows, _bounded, _store
from .explorer_verification import (
    VerificationProjectionCache,
    _findings_grouped,
    _shrink_to_budget,
    _verification,
    _windows,
)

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


def populate(
    connection: sqlite3.Connection,
    topology: Row,
    root: Path,
    verdict: VerdictRows | None = None,
    *,
    file_digests: Mapping[str, str] | None = None,
    contract_revision: ContractRevision | None = None,
    target_layers: tuple[Row, ...] = (),
    target_rules: tuple[Row, ...] = (),
    target_declarations: Row | None = None,
) -> None:
    """Project the same scan as the report and retain its coverage and truncation."""
    if topology.get("version") != 1:
        raise ValueError("unsupported topology version")
    for statement in _SCHEMA:
        connection.execute(statement)
    if contract_revision is None:
        _store(connection, verdict)
        _coverage(connection, topology, root)
    else:
        if verdict is not None:
            raise ValueError("a target artifact cannot contain a verdict")
        _target_metadata(connection, root, contract_revision, target_rules, target_declarations)
        connection.execute("CREATE TABLE declared_layers(body TEXT NOT NULL)")
        connection.executemany(
            "INSERT INTO declared_layers VALUES (?)", ((json.dumps(row),) for row in target_layers)
        )
    digests: dict[str, str | None] = {}

    def reference(name: str, line: int) -> str:
        if name not in digests:
            cached = file_digests.get(name) if file_digests is not None else None
            if _is_sha256_text(cached):
                # Reuse the SHA-256 already computed by `_fingerprint` instead of re-reading disk.
                digests[name] = cached
            else:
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
    declarations: dict[str, int] = {}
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
                    target = _endpoint(_OPEN_MODULE, target)
                elif kind == "import_site" and row.get("resolution") == "unknown":
                    target = None
                elif domain == "module":
                    target = _module_endpoint(connection, target, part, row.get("target_file"))
                else:
                    target = _endpoint(domain, target)
            identity = row.get("id") or json.dumps([source, target])
            if section == "requires":
                content = json.dumps(row, sort_keys=True, separators=(",", ":")).encode()
                digest = hashlib.sha256(content).hexdigest()
                occurrence = declarations.get(digest, 0)
                declarations[digest] = occurrence + 1
                identity = json.dumps([digest, occurrence], separators=(",", ":"))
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
            refs, incomplete = _origin_locations(row, refs, locations, parts, reference)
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
                if isinstance(source_name, str):
                    body["source_display_name"] = readable(source_name)
                if isinstance(target_name, str):
                    body["target_display_name"] = readable(target_name)
            if kind == "call":
                for end in ("source", "target"):
                    label = connection.execute(
                        "SELECT name,parent FROM element WHERE id=?", (body[end],)
                    ).fetchone()
                    if label:
                        body[end + "_name"], body[end + "_owner"] = label
                        if isinstance(label[0], str):
                            body[end + "_display_name"] = readable(label[0])
            connection.execute(
                "INSERT INTO relation VALUES (?,?,?,?,?)",
                (key, source, target, relation_kind, json.dumps(body)),
            )


def system_map_edges(db: sqlite3.Connection) -> Iterator[str]:
    """Encode the canonical system edges for the Store's publication transaction."""
    for edge in _map_project(db, *_SYSTEM_SCOPE).edges:
        yield json.dumps(edge)


def _bool_arg(args: Row, name: str) -> bool:
    raw = args.get(name, False)
    if isinstance(raw, bool):
        return raw
    if isinstance(raw, str) and raw.strip().lower() in {"true", "1", "yes"}:
        return True
    if isinstance(raw, str) and raw.strip().lower() in {"", "false", "0", "no"}:
        return False
    raise ValueError(f"invalid {name}: expected boolean")


def _relationship_review(
    db: sqlite3.Connection,
    root: Path,
    args: Row,
    snap: str,
    current: SnapshotIdentity | None,
    digests: Mapping[str, str] | None,
) -> Row:
    consumer, provider = _text(args, "consumer", ""), _text(args, "provider", "")
    component, direction = _text(args, "component", ""), _text(args, "direction", "")
    if direction not in {"", "both", "in", "out"}:
        raise ValueError("invalid direction: expected '', 'both', 'in', or 'out'")
    scope_only, cursor = _bool_arg(args, "scope_only"), _text(args, "cursor", "")
    limit, dir_label = _number(args, "limit", 50, 200), direction or ("both" if component else "")
    scope = _cursor_scope(snap, consumer, provider, component, dir_label, scope_only)
    base, classified, comp_ids_by_name = _review_scope_data(
        db,
        root,
        snap,
        current,
        digests,
        (consumer, provider, component, direction, dir_label, scope_only, limit),
    )
    has_scan = base["verification_mode"] != "target"
    grant_count = len(base["contract_grants"]) if isinstance(base["contract_grants"], list) else 0
    unres_count = len(base["unresolved_sites"]) if isinstance(base["unresolved_sites"], list) else 0
    total = len(classified)
    offset = _parse_cursor(cursor, scope, total, "review")
    scope_desc = (
        f"pair:{consumer}->{provider}"
        if consumer and provider
        else f"component:{component}:{dir_label}"
        if component
        else f"consumer:{consumer}"
        if consumer
        else f"provider:{provider}"
        if provider
        else "system"
    )

    def render(shown: int) -> Row:
        page_sites = classified[offset : offset + shown]
        cut, drawn = offset + shown < total, (len(page_sites) if has_scan else grant_count)
        boundary = _component_boundary(db, comp_ids_by_name, component, has_scan, drawn)
        counts = {
            "drawn_relationships": drawn,
            "underlying_sites": total if has_scan else None,
            "omitted_relationships": (total - len(page_sites)) if has_scan else 0,
            "unresolved_sites": unres_count if has_scan else None,
            "unit": "relationships_and_sites",
            "scope": scope_desc,
        }
        nxt = f"{scope}:{offset + shown}" if cut and shown else None
        return base | {
            "observed_accesses": page_sites,
            "component_boundary": boundary,
            "counts": counts,
            "truncated": cut,
            "next_cursor": nxt,
        }

    return _bounded(_shrink_to_budget(render, min(limit, max(0, total - offset))))


def query(
    path: Path,
    root: Path,
    operation: str,
    args: Row,
    *,
    current: SnapshotIdentity | None = None,
    digests: Mapping[str, str] | None = None,
    map_pages: MapScopePages | None = None,
    verification_cache: VerificationProjectionCache | None = None,
) -> Row:
    """Serve one bounded operation against an immutable published database.

    A Target has null coverage and null measured counts because it has no source collection.
    """
    with open_snapshot(path) as db:
        saved_root, coverage = db.execute("SELECT root,coverage FROM analysis").fetchone()
        if Path(saved_root) != root.resolve():
            raise ValueError("snapshot belongs to another repository")
        artifact = _artifact(db)
        if operation == "relationship_review":
            return _relationship_review(db, root, args, path.stem, current, digests)
        if artifact["kind"] == "target" and operation in {*_ANSWERS, "windows", "verification"}:
            return {"snapshot": path.stem, "status": "not_available", "reason": "no verification"}
        if operation == "findings" and _text(args, "group_by", ""):
            return _findings_grouped(db, root, args, path.stem, current, digests)
        if operation == "verification":
            return _verification(
                db, root, args, path.stem, current, digests, path=path, cache=verification_cache
            )
        if operation in _ANSWERS:
            return _ANSWERS[operation](db, root, args, path.stem, current, digests)
        if operation == "proposals":
            return dict(proposals(db, root, path.stem, current))
        result = {"snapshot": path.stem, "coverage": json.loads(coverage) if coverage else None}
        if operation == "overview":
            result["artifact"] = artifact
            result["identity"] = _identity(db, artifact)
            if artifact["kind"] == "target":
                result["layers"] = [
                    json.loads(row[0]) for row in db.execute("SELECT body FROM declared_layers")
                ]
                rules, declarations = db.execute(
                    "SELECT rules,declarations FROM contract_revision"
                ).fetchone()
                result.update(
                    declared_rules=json.loads(rules), declarations=json.loads(declarations)
                )
                if db.execute(
                    "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='declared_document'"
                ).fetchone():
                    document = db.execute(
                        "SELECT declared_document.path,declared_document.body "
                        "FROM element JOIN declared_document ON declared_document.path="
                        "json_extract(element.body,'$.contract_path') WHERE element.id=?",
                        (_text(args, "parent", "system"),),
                    ).fetchone()
                    if document is not None:
                        result.update(
                            contract_path=document[0],
                            contract_document=json.loads(document[1]),
                        )
        if operation == "containing_module":
            return result | {"module": _containing_module(db, _text(args, "parent"))}
        if operation == "windows":
            return _windows(db, root, args, result, current, digests)
        if operation == "map":
            parent = _text(args, "parent", "system")
            view = _text(args, "view", "components")
            focus = _text(args, "focus", "")
            stored = None
            if (parent, view, focus) == _SYSTEM_SCOPE:
                stored = read_system_map(db)
            scene = _map_view(
                db,
                path.stem,
                parent,
                view,
                _text(args, "cursor", ""),
                _number(args, "limit", 50, 200),
                focus,
                map_pages,
                stored,
                measured=artifact["kind"] != "target",
            )
            if (
                artifact["kind"] == "target"
                and db.execute(
                    "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='declared_uml'"
                ).fetchone()
            ):
                # AD-3419: `declared_uml` is omittable only, so a contract with no UML omits it.
                uml = json.loads(db.execute("SELECT body FROM declared_uml").fetchone()[0])
                if uml is not None:
                    scene["declared_uml"] = uml
            if (
                artifact["kind"] == "target"
                and db.execute(
                    "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='declared_hold'"
                ).fetchone()
            ):
                scene["declared_hold"] = [
                    json.loads(body) for (body,) in db.execute("SELECT body FROM declared_hold")
                ]
            return result | scene
        if operation == "source":
            return {**result, **_source(db, root, args)}
        if operation == "evidence":
            return result | _relation_evidence(db, args)
        if operation == "story":
            return result | _story_step(db, args)
        if operation == "relations" and "aggregate" in args:
            aggregate = _aggregate_relations(
                db,
                _text(args, "aggregate"),
                _text(args, "cursor", ""),
                _number(args, "limit", 50, 200),
            )
            if artifact["kind"] == "target":
                aggregate.update(total=None, count=None)
            return result | aggregate
        table = "element"
        if operation in {"overview", "children"}:
            where, params = "parent=?", [_text(args, "parent", "system")]
        elif operation == "search":
            if "id" in args:
                where, params = "id=?", [_text(args, "id")]
            else:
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
            _decorate_elements(db, items)
            if artifact["kind"] == "target":
                _unmeasured_nodes(items)
        elif table == "relation":
            for item in items:
                for key, display_key in (
                    ("source_name", "source_display_name"),
                    ("target_name", "target_display_name"),
                ):
                    if isinstance(text := item.get(key), str):
                        item[display_key] = readable(text)
        return result | {
            "items": items,
            "next_cursor": rows[limit - 1][0] if len(rows) > limit else None,
        }
