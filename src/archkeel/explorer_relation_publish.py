# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Publish the measured and declared relation rows of a snapshot."""

import hashlib
import json
import sqlite3
from collections.abc import Iterable, Iterator
from enum import Enum, StrEnum

from .cli.core_words import readable
from .explorer_call_paths import connector_calls
from .explorer_elements import _measure, _Reference
from .explorer_records import (
    _OPEN_MODULE,
    _endpoint,
    _import_resolution,
    _ImportResolution,
    _imports,
    _key,
    _module_endpoint,
    _object,
    _origin_locations,
    _records,
    _source_calls,
)
from .explorer_source import Row, _number, _text


class _Section(Enum):
    CALL = "call"
    SOURCE_CALL = "source_call"
    IMPORT_SITE = "import_site"
    INTERFACE = "interface"
    MODULE_IMPORT = "module_import"
    COMPONENT_IMPORT = "component_import"
    REQUIRES = "requires"


class _RelationKind(StrEnum):
    CALL = "call"
    SOURCE_CALL = "source_call"
    IMPORT_SITE = "import_site"
    INFERRED_RECEIVER = "inferred_receiver"
    INTERFACE = "interface"
    IMPORT = "import"
    REQUIRES = "requires"


def _read_relation_kind(kind: str) -> str:
    try:
        return _RelationKind(kind)
    except ValueError:
        return kind


class _Domain(Enum):
    MODULE = "module"
    PART = "part"
    COMPONENT = "component"


def _relations(
    connection: sqlite3.Connection,
    topology: Row,
    calls: list[Iterator[Row]],
    reference: _Reference,
) -> None:
    calls.append(connector_calls(topology))
    interfaces = _records(topology.get("interfaces"))
    locations = _object(topology.get("locations", {}))
    parts = topology.get("system_part_ids")
    if parts is None and (system_parts := list(_records(topology.get("system_parts")))):
        parts = [_text(part, "id") for part in system_parts]
    sections: tuple[tuple[_Section, _RelationKind, _Domain | None, Iterable[Row]], ...] = (
        (_Section.CALL, _RelationKind.CALL, None, (row for group in calls for row in group)),
        (_Section.SOURCE_CALL, _RelationKind.SOURCE_CALL, _Domain.MODULE, _source_calls(topology)),
        (_Section.IMPORT_SITE, _RelationKind.IMPORT_SITE, _Domain.MODULE, _imports(topology)),
        (_Section.INTERFACE, _RelationKind.INTERFACE, _Domain.PART, interfaces),
        (_Section.MODULE_IMPORT, _RelationKind.IMPORT, _Domain.MODULE, _records(topology["edges"])),
        (
            _Section.COMPONENT_IMPORT,
            _RelationKind.IMPORT,
            _Domain.COMPONENT,
            _records(topology.get("component_edges")),
        ),
        (
            _Section.REQUIRES,
            _RelationKind.REQUIRES,
            _Domain.COMPONENT,
            _records(topology.get("requires")),
        ),
    )
    declarations: dict[str, int] = {}
    targets: dict[str, set[str]] = {}
    partial: set[str] = set()
    complete = {
        row.get("part")
        for row in _records(topology.get("coverage"))
        if isinstance(states := row.get("states"), dict) and states.get("source") == "complete"
    }
    for section, kind, domain, rows in sections:
        for row in rows:
            relation_kind = kind
            if kind is _RelationKind.IMPORT_SITE and row.get("inferred_receiver"):
                relation_kind = _RelationKind.INFERRED_RECEIVER
            source, target = row["source"], row["target"]
            source_name, target_name = source, target
            part = row.get("part")
            resolution = (
                _import_resolution(row.get("resolution"))
                if kind in {_RelationKind.IMPORT, _RelationKind.IMPORT_SITE}
                else None
            )
            if domain is not None:
                source = (
                    _module_endpoint(connection, source, part, row.get("source_file"))
                    if domain is _Domain.MODULE
                    else _endpoint(domain.value, source)
                )
                if resolution in {
                    _ImportResolution.EXTERNAL,
                    _ImportResolution.BUILTIN,
                    _ImportResolution.UNRESOLVED,
                }:
                    target = _endpoint(_OPEN_MODULE, target)
                elif kind is _RelationKind.IMPORT_SITE and resolution is _ImportResolution.UNKNOWN:
                    target = None
                elif domain is _Domain.MODULE:
                    target = _module_endpoint(connection, target, part, row.get("target_file"))
                else:
                    target = _endpoint(domain.value, target)
            # Reuse the checked, part-qualified endpoints before any aggregation or paging.
            if relation_kind is _RelationKind.IMPORT_SITE:
                if not isinstance(source, str):
                    complete.discard(part)
                elif isinstance(target, str) and resolution in {
                    _ImportResolution.LOCAL,
                    _ImportResolution.BUILTIN,
                    _ImportResolution.EXTERNAL,
                }:
                    targets.setdefault(source, set()).add(target)
                else:
                    partial.add(source)
            identity = row.get("id") or json.dumps([source, target])
            if section is _Section.REQUIRES:
                content = json.dumps(row, sort_keys=True, separators=(",", ":")).encode()
                digest = hashlib.sha256(content).hexdigest()
                occurrence = declarations.get(digest, 0)
                declarations[digest] = occurrence + 1
                identity = json.dumps([digest, occurrence], separators=(",", ":"))
            if part is not None and section in {
                _Section.MODULE_IMPORT,
                _Section.COMPONENT_IMPORT,
                _Section.IMPORT_SITE,
                _Section.CALL,
            }:
                if not isinstance(part, str):
                    raise ValueError("invalid relation part")
                identity = json.dumps([part, identity], separators=(",", ":"))
            key = _key("relation:" + section.value, str(identity))
            refs = [
                dict(
                    loc, reference=reference(_text(loc, "path"), _number(loc, "line", 1, 2**31 - 1))
                )
                for loc in _records(row.get("evidence"))
            ]
            if part is not None:
                for ref in refs:
                    ref.setdefault("part", part)
            refs, incomplete = _origin_locations(row, refs, locations, parts, reference)
            body = dict(
                row,
                id=key,
                kind=relation_kind.value,
                source=source,
                target=target,
                evidence=refs,
                resolution=row.get("resolution", "declared"),
            )
            if incomplete:
                body["origin_evidence_incomplete"] = True
            if section in {_Section.MODULE_IMPORT, _Section.COMPONENT_IMPORT}:
                body["edge_id"] = row["id"]
            if domain is not None:
                body.update(source_name=source_name, target_name=target_name)
                if isinstance(source_name, str):
                    body["source_display_name"] = readable(source_name)
                if isinstance(target_name, str):
                    body["target_display_name"] = readable(target_name)
            if kind is _RelationKind.CALL:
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
                (key, source, target, relation_kind.value, json.dumps(body)),
            )

    for inventory in _records(topology.get("explorer")):
        if inventory.get("imports") is None:
            continue
        scope = inventory.get("part")
        for file in _records(inventory.get("files")):
            key = _key("module", _text(file, "module"), scope)
            hint = _measure(
                len(targets.get(key, ())),
                warning=15,
                critical=30,
                lower_bound=scope not in complete or key in partial,
            )
            connection.execute(
                "UPDATE element SET body=json_set(body,'$.import_targets',json(?)) "
                "WHERE id=? AND json_extract(body,'$.path')=?",
                (json.dumps(hint), key, _text(file, "path")),
            )
