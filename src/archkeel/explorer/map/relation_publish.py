# Archkeel
# Copyright (c) 2026 Rapiddweller Asia Co., Ltd.
# SPDX-License-Identifier: MIT
"""Publish the measured and declared relation rows of a snapshot."""

import hashlib
import json
import sqlite3
from collections.abc import Iterable, Iterator
from enum import Enum, StrEnum

from ...delivery.words import readable
from ..records.filters import number_arg, text_arg
from ..records.locations import Row
from ..records.origin import origin_locations
from ..records.rows import (
    OPEN_MODULE,
    ImportResolution,
    endpoint,
    import_records,
    import_resolution,
    module_endpoint,
    record_key,
    record_object,
    row_iter,
    source_call_records,
)
from ..source.call_paths import connector_calls
from .elements import LocationReference, metric_hint


class _Section(Enum):
    CALL = "call"
    SOURCE_CALL = "source_call"
    IMPORT_SITE = "import_site"
    INTERFACE = "interface"
    MODULE_IMPORT = "module_import"
    COMPONENT_IMPORT = "component_import"
    REQUIRES = "requires"


class RelationKind(StrEnum):
    """The relation kinds published in a snapshot."""

    CALL = "call"
    SOURCE_CALL = "source_call"
    IMPORT_SITE = "import_site"
    INFERRED_RECEIVER = "inferred_receiver"
    INTERFACE = "interface"
    IMPORT = "import"
    REQUIRES = "requires"


def read_relation_kind(kind: str) -> str:
    """Read a known relation kind or keep the published value."""
    try:
        return RelationKind(kind)
    except ValueError:
        return kind


class _Domain(Enum):
    MODULE = "module"
    PART = "part"
    COMPONENT = "component"


def store_relations(
    connection: sqlite3.Connection,
    topology: Row,
    calls: list[Iterator[Row]],
    reference: LocationReference,
) -> None:
    """Store the relations projected from the topology."""
    calls.append(connector_calls(topology))
    interfaces = row_iter(topology.get("interfaces"))
    locations = record_object(topology.get("locations", {}))
    parts = topology.get("system_part_ids")
    if parts is None and (system_parts := list(row_iter(topology.get("system_parts")))):
        parts = [text_arg(part, "id") for part in system_parts]
    sections: tuple[tuple[_Section, RelationKind, _Domain | None, Iterable[Row]], ...] = (
        (_Section.CALL, RelationKind.CALL, None, (row for group in calls for row in group)),
        (
            _Section.SOURCE_CALL,
            RelationKind.SOURCE_CALL,
            _Domain.MODULE,
            source_call_records(topology),
        ),
        (_Section.IMPORT_SITE, RelationKind.IMPORT_SITE, _Domain.MODULE, import_records(topology)),
        (_Section.INTERFACE, RelationKind.INTERFACE, _Domain.PART, interfaces),
        (_Section.MODULE_IMPORT, RelationKind.IMPORT, _Domain.MODULE, row_iter(topology["edges"])),
        (
            _Section.COMPONENT_IMPORT,
            RelationKind.IMPORT,
            _Domain.COMPONENT,
            row_iter(topology.get("component_edges")),
        ),
        (
            _Section.REQUIRES,
            RelationKind.REQUIRES,
            _Domain.COMPONENT,
            row_iter(topology.get("requires")),
        ),
    )
    declarations: dict[str, int] = {}
    targets: dict[str, set[str]] = {}
    partial: set[str] = set()
    complete = {
        row.get("part")
        for row in row_iter(topology.get("coverage"))
        if isinstance(states := row.get("states"), dict) and states.get("source") == "complete"
    }
    for section, kind, domain, rows in sections:
        for row in rows:
            relation_kind = kind
            if kind is RelationKind.IMPORT_SITE and row.get("inferred_receiver"):
                relation_kind = RelationKind.INFERRED_RECEIVER
            source, target = row["source"], row["target"]
            source_name, target_name = source, target
            part = row.get("part")
            resolution = (
                import_resolution(row.get("resolution"))
                if kind in {RelationKind.IMPORT, RelationKind.IMPORT_SITE}
                else None
            )
            if domain is not None:
                source = (
                    module_endpoint(connection, source, part, row.get("source_file"))
                    if domain is _Domain.MODULE
                    else endpoint(domain.value, source)
                )
                if resolution in {
                    ImportResolution.EXTERNAL,
                    ImportResolution.BUILTIN,
                    ImportResolution.UNRESOLVED,
                }:
                    target = endpoint(OPEN_MODULE, target)
                elif kind is RelationKind.IMPORT_SITE and resolution is ImportResolution.UNKNOWN:
                    target = None
                elif domain is _Domain.MODULE:
                    target = module_endpoint(connection, target, part, row.get("target_file"))
                else:
                    target = endpoint(domain.value, target)
            # Reuse the checked, part-qualified endpoints before any aggregation or paging.
            if relation_kind is RelationKind.IMPORT_SITE:
                if not isinstance(source, str):
                    complete.discard(part)
                elif isinstance(target, str) and resolution in {
                    ImportResolution.LOCAL,
                    ImportResolution.BUILTIN,
                    ImportResolution.EXTERNAL,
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
            key = record_key("relation:" + section.value, str(identity))
            refs = [
                dict(
                    loc,
                    reference=reference(
                        text_arg(loc, "path"), number_arg(loc, "line", 1, 2**31 - 1)
                    ),
                )
                for loc in row_iter(row.get("evidence"))
            ]
            if part is not None:
                for ref in refs:
                    ref.setdefault("part", part)
            refs, incomplete = origin_locations(row, refs, locations, parts, reference)
            body = dict(
                row,
                id=key,
                kind=relation_kind.value,
                source=source,
                target=target,
                evidence=refs,
                resolution=row.get("resolution", "declared"),
            )
            if section is _Section.REQUIRES and "effective_uses" in row:
                body["uses"] = [
                    {
                        "type": entry["type_name"],
                        "members": entry["members"],
                        **({"projection": True} if entry.get("projection") is True else {}),
                    }
                    for entry in row_iter(body.pop("effective_uses"))
                ]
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
            if kind is RelationKind.CALL:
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

    for inventory in row_iter(topology.get("explorer")):
        if inventory.get("imports") is None:
            continue
        scope = inventory.get("part")
        for file in row_iter(inventory.get("files")):
            key = record_key("module", text_arg(file, "module"), scope)
            hint = metric_hint(
                len(targets.get(key, ())),
                warning=15,
                critical=30,
                lower_bound=scope not in complete or key in partial,
            )
            connection.execute(
                "UPDATE element SET body=json_set(body,'$.import_targets',json(?)) "
                "WHERE id=? AND json_extract(body,'$.path')=?",
                (json.dumps(hint), key, text_arg(file, "path")),
            )
